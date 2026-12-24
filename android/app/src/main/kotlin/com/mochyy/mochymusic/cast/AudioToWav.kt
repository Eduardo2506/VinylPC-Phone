package com.mochyy.mochymusic.cast

import android.media.AudioFormat
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import java.io.Closeable
import java.io.File
import java.io.IOException
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder

internal object AudioToWav {
    private const val WaitUs = 10_000L
    private const val StuckAfter = 1_000

    fun convert(from: File, into: GrowingWav, maxBytes: Long, keepGoing: () -> Unit) {
        val extractor = MediaExtractor()
        var codec: MediaCodec? = null
        try {
            extractor.setDataSource(from.path)
            val track = (0 until extractor.trackCount).firstOrNull { extractor.getTrackFormat(it).getString(MediaFormat.KEY_MIME).orEmpty().startsWith("audio/") }
                ?: throw IOException("no audio in this song")
            extractor.selectTrack(track)
            val format = extractor.getTrackFormat(track)
            val decoder = MediaCodec.createDecoderByType(format.getString(MediaFormat.KEY_MIME)!!).also { codec = it }
            decoder.configure(format, null, null, 0)
            decoder.start()
            val lengthUs = if (format.containsKey(MediaFormat.KEY_DURATION)) format.getLong(MediaFormat.KEY_DURATION) else 0L
            WavWriter(into, maxBytes, lengthUs).use { wav ->
                pump(extractor, decoder, format, wav, keepGoing)
                wav.finish()
            }
        } finally {
            into.end()
            runCatching { codec?.stop() }
            runCatching { codec?.release() }
            extractor.release()
        }
    }

    private fun pump(extractor: MediaExtractor, decoder: MediaCodec, source: MediaFormat, wav: WavWriter, keepGoing: () -> Unit) {
        val info = MediaCodec.BufferInfo()
        var rate = source.getInteger(MediaFormat.KEY_SAMPLE_RATE)
        var channels = source.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
        var float = false
        var fed = false
        var idle = 0
        while (true) {
            keepGoing()
            while (!fed) {
                val index = decoder.dequeueInputBuffer(0L)
                if (index < 0) break
                val size = extractor.readSampleData(decoder.getInputBuffer(index)!!, 0)
                if (size < 0) {
                    decoder.queueInputBuffer(index, 0, 0, 0L, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                    fed = true
                } else {
                    decoder.queueInputBuffer(index, 0, size, extractor.sampleTime, 0)
                    extractor.advance()
                }
            }
            val index = decoder.dequeueOutputBuffer(info, WaitUs)
            if (index == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                val now = decoder.outputFormat
                rate = now.getInteger(MediaFormat.KEY_SAMPLE_RATE)
                channels = now.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
                float = now.containsKey(MediaFormat.KEY_PCM_ENCODING) && now.getInteger(MediaFormat.KEY_PCM_ENCODING) == AudioFormat.ENCODING_PCM_FLOAT
            }
            if (index < 0) {
                if (++idle > StuckAfter) throw IOException("the decoder stopped answering")
                continue
            }
            idle = 0
            if (info.size > 0) {
                val out = decoder.getOutputBuffer(index)!!
                out.position(info.offset)
                out.limit(info.offset + info.size)
                wav.write(out, rate, channels, float)
            }
            decoder.releaseOutputBuffer(index, false)
            if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) return
        }
    }
}

internal class WavWriter(private val wav: GrowingWav, private val maxBytes: Long, private val lengthUs: Long) : Closeable {
    private val out = RandomAccessFile(wav.file, "rw").apply {
        setLength(0L)
        write(ByteArray(HeadBytes))
    }
    private var rate = 0
    private var sides = 0
    private var written = 0L
    private var planned = -1L

    fun write(samples: ByteBuffer, rate: Int, channels: Int, float: Boolean) {
        if (rate <= 0 || channels <= 0) throw IOException("no sample rate")
        if (this.rate == 0) start(rate, channels.coerceAtMost(2))
        if (rate != this.rate || channels.coerceAtMost(2) != sides) throw IOException("the song changes its format halfway")
        val input = samples.order(ByteOrder.nativeOrder())
        val frames = input.remaining() / ((if (float) 4 else 2) * channels)
        val chunk = ByteBuffer.allocate(frames * sides * 2).order(ByteOrder.LITTLE_ENDIAN)
        repeat(frames) {
            for (channel in 0 until channels) {
                val value = if (float) (input.getFloat() * 32767f).toInt().coerceIn(-32768, 32767).toShort() else input.getShort()
                if (channel < sides) chunk.putShort(value)
            }
        }
        val room = if (planned >= 0L) planned - written else Long.MAX_VALUE
        val size = minOf(chunk.position().toLong(), room).toInt()
        if (written + size > maxBytes) throw IOException("the song is too long to convert")
        out.write(chunk.array(), 0, size)
        written += size
        if (planned >= 0L) wav.grownTo(HeadBytes + written)
    }

    fun finish() {
        if (written == 0L) throw IOException("the song came out empty")
        if (planned < 0L) {
            head(written)
            wav.begin(HeadBytes + written)
            wav.grownTo(HeadBytes + written)
        } else if (written < planned) {
            out.setLength(HeadBytes + planned)
            wav.grownTo(HeadBytes + planned)
        }
    }

    private fun start(rate: Int, sides: Int) {
        this.rate = rate
        this.sides = sides
        if (lengthUs <= 0L) return
        planned = lengthUs * rate / 1_000_000L * sides * 2
        if (planned > maxBytes) throw IOException("the song is too long to convert")
        head(planned)
        wav.begin(HeadBytes + planned)
    }

    private fun head(bytes: Long) {
        val head = ByteBuffer.allocate(HeadBytes).order(ByteOrder.LITTLE_ENDIAN)
        head.put("RIFF".toByteArray()).putInt((bytes + HeadBytes - 8).toInt()).put("WAVEfmt ".toByteArray())
        head.putInt(16).putShort(1).putShort(sides.toShort()).putInt(rate).putInt(rate * sides * 2).putShort((sides * 2).toShort()).putShort(16)
        head.put("data".toByteArray()).putInt(bytes.toInt())
        val at = out.filePointer
        out.seek(0L)
        out.write(head.array())
        out.seek(maxOf(at, HeadBytes.toLong()))
    }

    override fun close() {
        out.close()
        wav.end()
    }

    private companion object {
        const val HeadBytes = 44
    }
}
