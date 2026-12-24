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

    fun convert(from: File, into: File, maxBytes: Long, keepGoing: () -> Unit) {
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
            WavWriter(into, maxBytes).use { wav -> pump(extractor, decoder, format, wav, keepGoing) }
        } finally {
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

internal class WavWriter(file: File, private val maxBytes: Long) : Closeable {
    private val out = RandomAccessFile(file, "rw").apply {
        setLength(0L)
        write(ByteArray(HeadBytes))
    }
    private var rate = 0
    private var sides = 0
    private var written = 0L

    fun write(samples: ByteBuffer, rate: Int, channels: Int, float: Boolean) {
        if (rate <= 0 || channels <= 0) throw IOException("no sample rate")
        if (this.rate == 0) {
            this.rate = rate
            sides = channels.coerceAtMost(2)
        }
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
        written += chunk.position()
        if (written > maxBytes) throw IOException("the song is too long to convert")
        out.write(chunk.array(), 0, chunk.position())
    }

    override fun close() {
        out.use {
            if (written == 0L) return
            val head = ByteBuffer.allocate(HeadBytes).order(ByteOrder.LITTLE_ENDIAN)
            head.put("RIFF".toByteArray()).putInt((written + HeadBytes - 8).toInt()).put("WAVEfmt ".toByteArray())
            head.putInt(16).putShort(1).putShort(sides.toShort()).putInt(rate).putInt(rate * sides * 2).putShort((sides * 2).toShort()).putShort(16)
            head.put("data".toByteArray()).putInt(written.toInt())
            out.seek(0L)
            out.write(head.array())
        }
    }

    private companion object {
        const val HeadBytes = 44
    }
}
