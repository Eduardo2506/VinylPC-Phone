package com.mochyy.mochymusic.link.send

import java.io.Closeable
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.math.BigInteger
import java.net.InetSocketAddress
import java.net.Socket
import java.net.SocketException
import java.net.SocketTimeoutException
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.interfaces.RSAPrivateKey
import java.security.spec.PKCS8EncodedKeySpec
import java.util.Base64
import javax.crypto.Cipher

enum class TvTrouble { Away, NotAllowed, NeedsCode, Stopped, NoSpace, WrongChip, OldAndroid, OtherCopy, NewerThere, NoDownload, Refused }

class TvException(val trouble: TvTrouble, message: String = trouble.name) : IOException(message)

internal class TvKey private constructor(private val key: RSAPrivateKey) {
    fun sign(token: ByteArray): ByteArray = Cipher.getInstance("RSA/ECB/PKCS1Padding").run {
        init(Cipher.ENCRYPT_MODE, key)
        doFinal(Sha1Prefix + token)
    }

    fun shown(): ByteArray {
        val n = key.modulus
        val word = BigInteger.ONE.shiftLeft(32)
        val packed = ByteBuffer.allocate(12 + Size * 2).order(ByteOrder.LITTLE_ENDIAN)
            .putInt(Size / 4)
            .putInt(word.subtract(n.modInverse(word)).toInt())
            .put(littleEndian(n))
            .put(littleEndian(BigInteger.ONE.shiftLeft(Size * 16).mod(n)))
            .putInt(65537)
            .array()
        return Base64.getEncoder().encode(packed) + " Vinyl\u0000".toByteArray()
    }

    private fun littleEndian(value: BigInteger): ByteArray = value.toByteArray().reversedArray().copyOf(Size)

    companion object {
        private const val Size = 256
        private val Sha1Prefix = intArrayOf(0x30, 0x21, 0x30, 0x09, 0x06, 0x05, 0x2b, 0x0e, 0x03, 0x02, 0x1a, 0x05, 0x00, 0x04, 0x14)
            .map(Int::toByte).toByteArray()

        @Synchronized
        fun load(file: File): TvKey {
            runCatching { KeyFactory.getInstance("RSA").generatePrivate(PKCS8EncodedKeySpec(file.readBytes())) as RSAPrivateKey }
                .getOrNull()?.let { return TvKey(it) }
            val made = KeyPairGenerator.getInstance("RSA").apply { initialize(Size * 8) }.generateKeyPair().private as RSAPrivateKey
            file.parentFile?.mkdirs()
            file.writeBytes(made.encoded)
            return TvKey(made)
        }
    }
}

internal class TvDebug private constructor(private val socket: Socket, private val stopped: () -> Boolean) : Closeable {
    private class Packet(val command: Int, val first: Int, val second: Int, val data: ByteArray)

    private class Line(val mine: Int, val theirs: Int)

    private val input = socket.getInputStream()
    private val output = socket.getOutputStream()
    private var largest = Piece
    private var next = 1

    override fun close() {
        runCatching { socket.close() }
    }

    fun run(words: String): String = rest(open("shell:$words"), StringBuilder())

    fun install(app: InputStream, size: Long, sent: (Float) -> Unit) {
        val line = open("exec:cmd package install -r -S $size")
        val said = StringBuilder()
        val piece = ByteArray(largest)
        var done = 0L
        while (done < size) {
            val count = app.readNBytesInto(piece, minOf(piece.size.toLong(), size - done).toInt())
            if (count <= 0) throw TvException(TvTrouble.Refused, "the app ended early")
            send(Write, line.mine, line.theirs, piece, count)
            waitForOkay(line, said)
            done += count
            sent(done.toFloat() / size)
        }
        val answer = rest(line, said)
        if ("Success" !in answer) throw refused(answer)
    }

    private fun waitForOkay(line: Line, said: StringBuilder) {
        while (true) {
            val packet = take(QuietMs)
            if (packet.second != line.mine) continue
            when (packet.command) {
                Okay -> return
                Write -> {
                    said.append(String(packet.data))
                    send(Okay, line.mine, line.theirs)
                }
                Close -> throw refused(said.toString())
            }
        }
    }

    private fun greet(key: TvKey, asked: () -> Unit) {
        send(Connect, Version, Largest, "host::\u0000".toByteArray())
        var tried = 0
        while (true) {
            val packet = take(if (tried > 1) PatienceMs else QuietMs)
            when (packet.command) {
                Connect -> {
                    largest = packet.second.coerceIn(4096, Piece)
                    return
                }
                Secure -> throw TvException(TvTrouble.NeedsCode)
                Auth -> when {
                    packet.first != Token || tried > 1 -> throw TvException(TvTrouble.NotAllowed)
                    tried == 0 -> send(Auth, Signature, 0, key.sign(packet.data))
                    else -> {
                        asked()
                        send(Auth, PublicKey, 0, key.shown())
                    }
                }
                else -> continue
            }
            tried++
        }
    }

    private fun open(service: String): Line {
        val mine = next++
        send(Open, mine, 0, "$service\u0000".toByteArray())
        while (true) {
            val packet = take(QuietMs)
            if (packet.second != mine) continue
            when (packet.command) {
                Okay -> return Line(mine, packet.first)
                Close -> throw refused(service.substringBefore(':'))
            }
        }
    }

    private fun rest(line: Line, said: StringBuilder): String {
        while (true) {
            val packet = take(QuietMs * 2)
            if (packet.second != line.mine) continue
            when (packet.command) {
                Write -> {
                    said.append(String(packet.data))
                    send(Okay, line.mine, line.theirs)
                }
                Close -> {
                    send(Close, line.mine, line.theirs)
                    return said.trim().toString()
                }
            }
        }
    }

    private fun send(command: Int, first: Int, second: Int, data: ByteArray = ByteArray(0), count: Int = data.size) {
        var sum = 0
        for (i in 0 until count) sum += data[i].toInt() and 0xff
        val packet = ByteBuffer.allocate(24 + count).order(ByteOrder.LITTLE_ENDIAN)
            .putInt(command).putInt(first).putInt(second).putInt(count).putInt(sum).putInt(command.inv())
            .put(data, 0, count)
        guarded { output.write(packet.array()) }
    }

    private fun take(waitMs: Long): Packet {
        val head = ByteBuffer.wrap(fill(24, waitMs)).order(ByteOrder.LITTLE_ENDIAN)
        val command = head.getInt(0)
        val size = head.getInt(12)
        if (head.getInt(20) != command.inv() || size !in 0..Largest) throw TvException(TvTrouble.Refused, "unexpected answer")
        return Packet(command, head.getInt(4), head.getInt(8), fill(size, QuietMs))
    }

    private fun fill(size: Int, waitMs: Long): ByteArray {
        val into = ByteArray(size)
        val until = System.nanoTime() + waitMs * 1_000_000
        var at = 0
        while (at < size) {
            if (stopped()) throw TvException(TvTrouble.Stopped)
            val count = try {
                guarded { input.read(into, at, size - at) }
            } catch (_: SocketTimeoutException) {
                if (System.nanoTime() > until) throw TvException(TvTrouble.NotAllowed)
                continue
            }
            if (count < 0) throw TvException(TvTrouble.NotAllowed)
            at += count
        }
        return into
    }

    private inline fun <T> guarded(work: () -> T): T = try {
        work()
    } catch (_: SocketException) {
        throw TvException(if (stopped()) TvTrouble.Stopped else TvTrouble.NotAllowed)
    }

    companion object {
        const val Port = 5555
        private const val Connect = 0x4e584e43
        private const val Auth = 0x48545541
        private const val Secure = 0x534c5453
        private const val Open = 0x4e45504f
        private const val Okay = 0x59414b4f
        private const val Write = 0x45545257
        private const val Close = 0x45534c43
        private const val Version = 0x01000000
        private const val Piece = 256 * 1024
        private const val Largest = 1024 * 1024
        private const val Token = 1
        private const val Signature = 2
        private const val PublicKey = 3
        private const val ReachMs = 5_000
        private const val QuietMs = 90_000L
        private const val PatienceMs = 120_000L

        fun answers(host: String, waitMs: Int = 500): Boolean =
            runCatching { Socket().use { it.connect(InetSocketAddress(host, Port), waitMs) } }.isSuccess

        fun connect(host: String, port: Int, key: TvKey, stopped: () -> Boolean, opened: (Closeable) -> Unit, asked: () -> Unit): TvDebug {
            val socket = Socket()
            opened(socket)
            try {
                socket.connect(InetSocketAddress(host, port), ReachMs)
                socket.tcpNoDelay = true
                socket.soTimeout = 400
            } catch (_: IOException) {
                runCatching { socket.close() }
                throw TvException(if (stopped()) TvTrouble.Stopped else TvTrouble.Away)
            }
            val tv = TvDebug(socket, stopped)
            try {
                tv.greet(key, asked)
            } catch (why: Throwable) {
                tv.close()
                throw why
            }
            return tv
        }

        internal fun refused(answer: String): TvException = TvException(
            when {
                "INSUFFICIENT_STORAGE" in answer -> TvTrouble.NoSpace
                "NO_MATCHING_ABIS" in answer -> TvTrouble.WrongChip
                "OLDER_SDK" in answer -> TvTrouble.OldAndroid
                "UPDATE_INCOMPATIBLE" in answer -> TvTrouble.OtherCopy
                "VERSION_DOWNGRADE" in answer -> TvTrouble.NewerThere
                else -> TvTrouble.Refused
            },
            answer.trim(),
        )

        private fun InputStream.readNBytesInto(into: ByteArray, count: Int): Int {
            var at = 0
            while (at < count) {
                val read = read(into, at, count - at)
                if (read < 0) break
                at += read
            }
            return at
        }
    }
}
