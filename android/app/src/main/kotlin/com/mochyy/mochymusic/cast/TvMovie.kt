package com.mochyy.mochymusic.cast

import java.io.BufferedOutputStream
import java.io.ByteArrayOutputStream
import java.io.DataOutputStream
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.io.RandomAccessFile
import java.nio.ByteBuffer

internal class TvPicture(val frame: Int, val at: Long, val size: Int)

internal object TvMovie {
    const val FramesPerSecond = 30
    private const val FrameTicks = 1000
    private const val VideoScale = FramesPerSecond * FrameTicks
    private const val FramesPerChunk = FramesPerSecond / 2
    private const val MovieScale = 1000

    private class Track(val description: ByteArray, val scale: Int, val offsets: LongArray, val sizes: IntArray, val lengths: IntArray) {
        val duration = lengths.sumOf { it.toLong() }
    }

    fun write(song: File, show: TvShow, into: File, keepGoing: () -> Unit) {
        val still = show.still
        val pictures = show.pictures
        if (pictures.isEmpty() || pictures[0].frame != 0) throw IOException("no first picture")
        RandomAccessFile(song, "r").use { raf -> RandomAccessFile(show.kept, "r").use { kept ->
            val audio = readAudio(raf)
            val frames = (audio.duration * FramesPerSecond / audio.scale).toInt().coerceAtLeast(1)
            val shown = pictures.filter { it.frame < frames }
            val repeats = (1..(shown.indices.maxOf { (shown.getOrNull(it + 1)?.frame ?: frames) - shown[it].frame })).map { AvcStill.sized(listOf(still.same(it))) }
            val drawn = arrayOfNulls<TvPicture>(frames)
            val held = arrayOfNulls<ByteArray>(frames)
            for ((n, picture) in shown.withIndex()) {
                val end = shown.getOrNull(n + 1)?.frame ?: frames
                drawn[picture.frame] = picture
                for (frame in picture.frame + 1 until end) held[frame] = repeats[frame - picture.frame - 1]
            }

            val chunks = (frames + FramesPerChunk - 1) / FramesPerChunk
            val audioCounts = IntArray(chunks)
            var next = 0
            var ticks = 0L
            for (chunk in 0 until chunks) {
                val until = if (chunk == chunks - 1) Long.MAX_VALUE else (chunk + 1L) * FramesPerChunk * audio.scale / FramesPerSecond
                val first = next
                while (next < audio.sizes.size && ticks < until) ticks += audio.lengths[next++]
                audioCounts[chunk] = next - first
            }
            val videoCounts = IntArray(chunks) { minOf(FramesPerChunk, frames - it * FramesPerChunk) }

            val videoSizes = IntArray(frames) { drawn[it]?.size ?: held[it]!!.size }
            val videoAt = IntArray(chunks)
            val audioAt = IntArray(chunks)
            fun place(start: Long): Long {
                var at = start
                var v = 0
                var a = 0
                for (chunk in 0 until chunks) {
                    videoAt[chunk] = at.toInt()
                    repeat(videoCounts[chunk]) { at += videoSizes[v++] }
                    audioAt[chunk] = at.toInt()
                    repeat(audioCounts[chunk]) { at += audio.sizes[a++] }
                }
                return at
            }

            val keys = IntArray(shown.size) { shown[it].frame + 1 }
            fun moov(): ByteArray = moov(audio, still, show.width, show.height, frames, videoSizes, keys, videoCounts, videoAt, audioCounts, audioAt)
            val ftyp = box("ftyp") {
                writeBytes("mp42")
                writeInt(0)
                writeBytes("mp42isomavc1")
            }
            val start = ftyp.size + moov().size + 8L
            val end = place(start)
            if (end > Int.MAX_VALUE) throw IOException("the video is too big")

            DataOutputStream(BufferedOutputStream(FileOutputStream(into), 128 * 1024)).use { out ->
                out.write(ftyp)
                out.write(moov())
                out.writeInt((end - start + 8L).toInt())
                out.writeBytes("mdat")
                var v = 0
                var a = 0
                var buf = ByteArray(8 * 1024)
                for (chunk in 0 until chunks) {
                    keepGoing()
                    repeat(videoCounts[chunk]) {
                        val picture = drawn[v]
                        if (picture == null) {
                            out.write(held[v]!!)
                        } else {
                            if (picture.size > buf.size) buf = ByteArray(picture.size)
                            kept.seek(picture.at)
                            kept.readFully(buf, 0, picture.size)
                            out.write(buf, 0, picture.size)
                        }
                        v++
                    }
                    repeat(audioCounts[chunk]) {
                        val size = audio.sizes[a]
                        if (size > buf.size) buf = ByteArray(size)
                        raf.seek(audio.offsets[a++])
                        raf.readFully(buf, 0, size)
                        out.write(buf, 0, size)
                    }
                }
            }
        } }
    }

    private fun readAudio(raf: RandomAccessFile): Track {
        var at = 0L
        while (at + 8L <= raf.length()) {
            raf.seek(at)
            var size = raf.readInt().toLong() and 0xFFFFFFFFL
            val name = ByteArray(4).also(raf::readFully).toString(Charsets.ISO_8859_1)
            if (size == 1L) size = raf.readLong()
            if (size == 0L) size = raf.length() - at
            if (size < 8L) break
            if (name == "moov") {
                val moov = ByteArray((size - 8L).toInt()).also(raf::readFully)
                return audioIn(moov) ?: throw IOException("no plain audio in this song")
            }
            at += size
        }
        throw IOException("not an mp4 song")
    }

    private fun parts(data: ByteBuffer): List<Pair<String, ByteBuffer>> = buildList {
        var at = 0
        while (at + 8 <= data.limit()) {
            val size = data.getInt(at)
            if (size < 8 || at + size > data.limit()) break
            val name = String(ByteArray(4) { data.get(at + 4 + it) }, Charsets.ISO_8859_1)
            val body = data.duplicate()
            body.position(at + 8)
            body.limit(at + size)
            add(name to body.slice())
            at += size
        }
    }

    private fun ByteBuffer.part(name: String): ByteBuffer? = parts(this).firstOrNull { it.first == name }?.second

    private fun audioIn(moov: ByteArray): Track? {
        for ((name, trak) in parts(ByteBuffer.wrap(moov))) {
            if (name != "trak") continue
            val mdia = trak.part("mdia") ?: continue
            val handler = mdia.part("hdlr") ?: continue
            if (String(ByteArray(4) { handler.get(8 + it) }, Charsets.ISO_8859_1) != "soun") continue
            val mdhd = mdia.part("mdhd") ?: return null
            val scale = mdhd.getInt(if (mdhd.get(0).toInt() == 1) 20 else 12)
            val stbl = mdia.part("minf")?.part("stbl") ?: return null
            val stsd = stbl.part("stsd") ?: return null
            val stsz = stbl.part("stsz") ?: return null
            val stts = stbl.part("stts") ?: return null
            val stsc = stbl.part("stsc") ?: return null
            val short = stbl.part("stco")
            val chunkAt = short ?: stbl.part("co64") ?: return null
            val count = stsz.getInt(8)
            if (count <= 0 || scale <= 0) return null
            val same = stsz.getInt(4)
            val sizes = IntArray(count) { if (same != 0) same else stsz.getInt(12 + it * 4) }
            val lengths = IntArray(count)
            var n = 0
            for (i in 0 until stts.getInt(4)) repeat(stts.getInt(8 + i * 8)) { if (n < count) lengths[n++] = stts.getInt(12 + i * 8) }
            val offsets = LongArray(count)
            val runs = stsc.getInt(4)
            var run = 0
            n = 0
            for (chunk in 0 until chunkAt.getInt(4)) {
                while (run + 1 < runs && stsc.getInt(8 + (run + 1) * 12) <= chunk + 1) run++
                var at = if (short != null) chunkAt.getInt(8 + chunk * 4).toLong() and 0xFFFFFFFFL else chunkAt.getLong(8 + chunk * 8)
                repeat(stsc.getInt(12 + run * 12)) {
                    if (n < count) {
                        offsets[n] = at
                        at += sizes[n++]
                    }
                }
            }
            if (n < count) return null
            val description = box("stsd") { write(ByteArray(stsd.limit()) { stsd.get(it) }) }
            return Track(description, scale, offsets, sizes, lengths)
        }
        return null
    }

    private fun moov(
        audio: Track,
        still: AvcStill,
        width: Int,
        height: Int,
        frames: Int,
        videoSizes: IntArray,
        keys: IntArray,
        videoCounts: IntArray,
        videoAt: IntArray,
        audioCounts: IntArray,
        audioAt: IntArray,
    ): ByteArray {
        val videoMs = frames * 1000L / FramesPerSecond
        val audioMs = audio.duration * 1000L / audio.scale
        val video = track(
            1, videoMs, width, height, VideoScale, frames.toLong() * FrameTicks, "vide", "VideoHandler",
            box("vmhd") {
                writeInt(1)
                writeLong(0L)
            },
            box("stsd") {
                writeInt(0)
                writeInt(1)
                write(avc1(still, width, height))
            },
            listOf(frames to FrameTicks), videoSizes, videoCounts, videoAt, keys,
        )
        val sound = track(
            2, audioMs, 0, 0, audio.scale, audio.duration, "soun", "SoundHandler",
            box("smhd") { writeLong(0L) },
            audio.description,
            runsOf(audio.lengths), audio.sizes, audioCounts, audioAt, null,
        )
        return box("moov") {
            write(
                box("mvhd") {
                    writeInt(0)
                    writeLong(0L)
                    writeInt(MovieScale)
                    writeInt(maxOf(videoMs, audioMs).toInt())
                    writeInt(0x00010000)
                    writeShort(0x0100)
                    write(ByteArray(10))
                    matrix()
                    write(ByteArray(24))
                    writeInt(3)
                },
            )
            write(video)
            write(sound)
        }
    }

    private fun avc1(still: AvcStill, width: Int, height: Int) = box("avc1") {
        write(ByteArray(6))
        writeShort(1)
        write(ByteArray(16))
        writeShort(width)
        writeShort(height)
        writeInt(0x00480000)
        writeInt(0x00480000)
        writeInt(0)
        writeShort(1)
        write(ByteArray(32))
        writeShort(24)
        writeShort(-1)
        write(
            box("avcC") {
                writeByte(1)
                write(still.sps, 1, 3)
                writeByte(0xFF)
                writeByte(0xE1)
                writeShort(still.sps.size)
                write(still.sps)
                writeByte(1)
                writeShort(still.pps.size)
                write(still.pps)
            },
        )
    }

    private fun track(
        id: Int,
        lengthMs: Long,
        width: Int,
        height: Int,
        scale: Int,
        duration: Long,
        handler: String,
        name: String,
        header: ByteArray,
        description: ByteArray,
        lengths: List<Pair<Int, Int>>,
        sizes: IntArray,
        counts: IntArray,
        at: IntArray,
        keys: IntArray?,
    ) = box("trak") {
        write(
            box("tkhd") {
                writeInt(3)
                writeLong(0L)
                writeInt(id)
                writeInt(0)
                writeInt(lengthMs.toInt())
                writeLong(0L)
                writeInt(0)
                writeShort(if (width == 0) 0x0100 else 0)
                writeShort(0)
                matrix()
                writeInt(width shl 16)
                writeInt(height shl 16)
            },
        )
        write(
            box("mdia") {
                write(
                    box("mdhd") {
                        writeInt(0)
                        writeLong(0L)
                        writeInt(scale)
                        writeInt(duration.toInt())
                        writeShort(0x55C4)
                        writeShort(0)
                    },
                )
                write(
                    box("hdlr") {
                        writeLong(0L)
                        writeBytes(handler)
                        write(ByteArray(12))
                        writeBytes(name)
                        writeByte(0)
                    },
                )
                write(
                    box("minf") {
                        write(header)
                        write(
                            box("dinf") {
                                write(
                                    box("dref") {
                                        writeInt(0)
                                        writeInt(1)
                                        write(box("url ") { writeInt(1) })
                                    },
                                )
                            },
                        )
                        write(box("stbl") { samples(description, lengths, sizes, counts, at, keys) })
                    },
                )
            },
        )
    }

    private fun DataOutputStream.samples(description: ByteArray, lengths: List<Pair<Int, Int>>, sizes: IntArray, counts: IntArray, at: IntArray, keys: IntArray?) {
        write(description)
        write(
            box("stts") {
                writeInt(0)
                writeInt(lengths.size)
                for ((count, length) in lengths) {
                    writeInt(count)
                    writeInt(length)
                }
            },
        )
        if (keys != null) {
            write(
                box("stss") {
                    writeInt(0)
                    writeInt(keys.size)
                    keys.forEach(::writeInt)
                },
            )
        }
        val full = counts.indices.filter { counts[it] > 0 }
        val changes = full.indices.filter { it == 0 || counts[full[it]] != counts[full[it - 1]] }
        write(
            box("stsc") {
                writeInt(0)
                writeInt(changes.size)
                for (n in changes) {
                    writeInt(n + 1)
                    writeInt(counts[full[n]])
                    writeInt(1)
                }
            },
        )
        write(
            box("stsz") {
                writeInt(0)
                writeInt(0)
                writeInt(sizes.size)
                sizes.forEach(::writeInt)
            },
        )
        write(
            box("stco") {
                writeInt(0)
                writeInt(full.size)
                full.forEach { writeInt(at[it]) }
            },
        )
    }

    private fun runsOf(lengths: IntArray): List<Pair<Int, Int>> = buildList {
        var count = 0
        for ((n, length) in lengths.withIndex()) {
            count++
            if (n == lengths.lastIndex || lengths[n + 1] != length) {
                add(count to length)
                count = 0
            }
        }
    }

    private fun DataOutputStream.matrix() {
        for (value in intArrayOf(0x00010000, 0, 0, 0, 0x00010000, 0, 0, 0, 0x40000000)) writeInt(value)
    }

    private fun box(name: String, body: DataOutputStream.() -> Unit): ByteArray {
        val bytes = ByteArrayOutputStream()
        DataOutputStream(bytes).use { out ->
            out.writeInt(0)
            out.writeBytes(name)
            out.body()
        }
        return bytes.toByteArray().also { ByteBuffer.wrap(it).putInt(0, it.size) }
    }
}
