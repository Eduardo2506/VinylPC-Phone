package com.mochyy.mochymusic.cast

import java.io.ByteArrayOutputStream

internal class AvcStill private constructor(val sps: ByteArray, val pps: ByteArray, private val shape: Shape) {
    private class Shape(
        val frameNumBits: Int,
        val pocType: Int,
        val pocBits: Int,
        val pocDeltas: Boolean,
        val blocks: Int,
        val ppsId: Int,
        val bottomPoc: Boolean,
        val weighted: Boolean,
        val deblockingControl: Boolean,
        val redundant: Boolean,
    )

    fun same(after: Int): ByteArray {
        val bits = BitWriter()
        bits.ue(0)
        bits.ue(0)
        bits.ue(shape.ppsId)
        bits.put(after and ((1 shl shape.frameNumBits) - 1), shape.frameNumBits)
        if (shape.pocType == 0) {
            bits.put((after * 2) and ((1 shl shape.pocBits) - 1), shape.pocBits)
            if (shape.bottomPoc) bits.ue(0)
        }
        if (shape.pocType == 1 && shape.pocDeltas) {
            bits.ue(0)
            if (shape.bottomPoc) bits.ue(0)
        }
        if (shape.redundant) bits.ue(0)
        bits.put(1, 1)
        bits.ue(0)
        bits.put(0, 1)
        if (shape.weighted) {
            bits.ue(0)
            bits.ue(0)
            bits.put(0, 2)
        }
        bits.put(0, 1)
        bits.ue(0)
        if (shape.deblockingControl) bits.ue(1)
        bits.ue(shape.blocks)
        return escaped(0x41, bits.done())
    }

    companion object {
        private val HighProfiles = setOf(100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135)
        private const val Level = 31

        fun from(sps: ByteArray, pps: ByteArray): AvcStill? = runCatching { read(sps, pps) }.getOrNull()

        private fun read(sps: ByteArray, pps: ByteArray): AvcStill? {
            val raw = plain(sps)
            val s = BitReader(raw)
            val profile = s.take(8)
            s.take(16)
            s.ue()
            if (profile in HighProfiles) {
                if (s.ue() == 3) return null
                s.ue()
                s.ue()
                s.take(1)
                if (s.take(1) == 1) return null
            }
            val frameNumBits = s.ue() + 4
            val pocType = s.ue()
            var pocBits = 0
            var pocDeltas = false
            when (pocType) {
                0 -> pocBits = s.ue() + 4
                1 -> {
                    pocDeltas = s.take(1) == 0
                    s.ue()
                    s.ue()
                    repeat(s.ue()) { s.ue() }
                }
            }
            val refsAt = s.at
            val refs = s.ue()
            val afterRefs = s.at
            s.take(1)
            val blocks = (s.ue() + 1) * (s.ue() + 1)
            if (s.take(1) == 0) return null
            s.take(1)
            if (s.take(1) == 1) repeat(4) { s.ue() }
            val vuiAt = s.at

            val clean = BitWriter()
            val copy = BitReader(raw)
            repeat(refsAt) { clean.put(copy.take(1), 1) }
            clean.ue(refs.coerceAtLeast(1))
            copy.at = afterRefs
            repeat(vuiAt - afterRefs) { clean.put(copy.take(1), 1) }
            clean.put(0, 1)
            val fixed = clean.done()
            fixed[2] = Level.toByte()

            val p = BitReader(plain(pps))
            val ppsId = p.ue()
            p.ue()
            if (p.take(1) == 1) return null
            val bottomPoc = p.take(1) == 1
            if (p.ue() != 0) return null
            p.ue()
            p.ue()
            val weighted = p.take(1) == 1
            p.take(2)
            repeat(3) { p.ue() }
            val deblockingControl = p.take(1) == 1
            p.take(1)
            val redundant = p.take(1) == 1
            val shape = Shape(frameNumBits, pocType, pocBits, pocDeltas, blocks, ppsId, bottomPoc, weighted, deblockingControl, redundant)
            return AvcStill(escaped(sps[0].toInt(), fixed), pps, shape)
        }

        fun units(stream: ByteArray): List<ByteArray> {
            val starts = ArrayList<Int>()
            var i = 0
            while (i + 2 < stream.size) {
                if (stream[i].toInt() == 0 && stream[i + 1].toInt() == 0 && stream[i + 2].toInt() == 1) {
                    starts += i + 3
                    i += 3
                } else {
                    i++
                }
            }
            return starts.mapIndexedNotNull { n, start ->
                var end = if (n + 1 < starts.size) starts[n + 1] - 3 else stream.size
                while (end > start && stream[end - 1].toInt() == 0) end--
                if (end > start) stream.copyOfRange(start, end) else null
            }
        }

        fun kind(unit: ByteArray): Int = unit[0].toInt() and 31

        fun sized(units: List<ByteArray>): ByteArray {
            val out = ByteArrayOutputStream(units.sumOf { it.size + 4 })
            for (unit in units) {
                for (shift in intArrayOf(24, 16, 8, 0)) out.write(unit.size ushr shift)
                out.write(unit)
            }
            return out.toByteArray()
        }

        private fun plain(unit: ByteArray): ByteArray {
            val out = ByteArrayOutputStream(unit.size)
            var zeros = 0
            for (i in 1 until unit.size) {
                val b = unit[i].toInt()
                if (zeros >= 2 && b == 3) {
                    zeros = 0
                    continue
                }
                zeros = if (b == 0) zeros + 1 else 0
                out.write(b)
            }
            return out.toByteArray()
        }

        private fun escaped(head: Int, body: ByteArray): ByteArray {
            val out = ByteArrayOutputStream(body.size + 4)
            out.write(head)
            var zeros = 0
            for (byte in body) {
                val b = byte.toInt() and 0xFF
                if (zeros >= 2 && b <= 3) {
                    out.write(3)
                    zeros = 0
                }
                zeros = if (b == 0) zeros + 1 else 0
                out.write(b)
            }
            return out.toByteArray()
        }
    }
}

private class BitReader(private val data: ByteArray) {
    var at = 0

    fun take(count: Int): Int {
        var value = 0
        repeat(count) {
            value = (value shl 1) or ((data[at ushr 3].toInt() ushr (7 - (at and 7))) and 1)
            at++
        }
        return value
    }

    fun ue(): Int {
        var zeros = 0
        while (take(1) == 0) zeros++
        return (1 shl zeros) - 1 + take(zeros)
    }
}

private class BitWriter {
    private val out = ByteArrayOutputStream()
    private var held = 0
    private var count = 0

    fun put(value: Int, bits: Int) {
        for (shift in bits - 1 downTo 0) {
            held = (held shl 1) or ((value ushr shift) and 1)
            if (++count == 8) {
                out.write(held)
                held = 0
                count = 0
            }
        }
    }

    fun ue(value: Int) {
        val bits = 32 - Integer.numberOfLeadingZeros(value + 1)
        put(0, bits - 1)
        put(value + 1, bits)
    }

    fun done(): ByteArray {
        put(1, 1)
        while (count != 0) put(0, 1)
        return out.toByteArray()
    }
}
