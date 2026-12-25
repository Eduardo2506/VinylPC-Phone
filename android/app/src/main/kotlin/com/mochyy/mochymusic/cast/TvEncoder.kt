package com.mochyy.mochymusic.cast

import android.graphics.Bitmap
import android.graphics.Rect
import android.media.Image
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.os.Bundle
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.nio.ByteBuffer

internal class TvShow(val still: AvcStill, val pictures: List<TvPicture>, val kept: File, val width: Int, val height: Int)

internal object TvEncoder {
    private const val Mime = "video/avc"
    private const val PicturesPerSecond = 2
    private const val WaitUs = 10_000L
    private const val StuckAfter = 600

    fun encode(look: TvLook, cues: List<TvCue>, picture: Bitmap, into: File, draw: (TvCue) -> List<Rect>, keepGoing: () -> Unit): TvShow {
        val width = look.width
        val height = look.height
        val format = MediaFormat.createVideoFormat(Mime, width, height).apply {
            setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible)
            setInteger(MediaFormat.KEY_BIT_RATE, look.pictureBits * PicturesPerSecond)
            setInteger(MediaFormat.KEY_FRAME_RATE, PicturesPerSecond)
            setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 0)
            setInteger(MediaFormat.KEY_PROFILE, MediaCodecInfo.CodecProfileLevel.AVCProfileBaseline)
            setInteger(MediaFormat.KEY_LEVEL, if (look == TvLook.Full) MediaCodecInfo.CodecProfileLevel.AVCLevel4 else MediaCodecInfo.CodecProfileLevel.AVCLevel31)
        }
        val codec = MediaCodec.createEncoderByType(Mime)
        try {
            codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            codec.start()
            val pixels = IntArray(width * height)
            val colours = TvColors(width, height)
            val info = MediaCodec.BufferInfo()
            val heads = ArrayList<ByteArray>()
            val pictures = ArrayList<TvPicture>(cues.size)
            var written = 0L
            var fed = 0
            var ended = false
            var idle = 0
            FileOutputStream(into).buffered(256 * 1024).use { out ->
                while (true) {
                    keepGoing()
                    val input = if (ended) -1 else codec.dequeueInputBuffer(0L)
                    if (input >= 0) {
                        val at = fed * 1_000_000L / PicturesPerSecond
                        if (fed == cues.size) {
                            codec.queueInputBuffer(input, 0, 0, at, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                            ended = true
                        } else {
                            for (part in draw(cues[fed])) {
                                picture.getPixels(pixels, 0, part.width(), part.left, part.top, part.width(), part.height())
                                colours.take(pixels, part.left, part.top, part.width(), part.height())
                            }
                            fill(codec.getInputImage(input) ?: throw IOException("the encoder has no picture to fill"), colours)
                            codec.setParameters(Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0) })
                            codec.queueInputBuffer(input, 0, width * height * 3 / 2, at, 0)
                            fed++
                        }
                        idle = 0
                    }
                    val output = codec.dequeueOutputBuffer(info, if (input >= 0) 0L else WaitUs)
                    if (output == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                        for (name in listOf("csd-0", "csd-1")) codec.outputFormat.getByteBuffer(name)?.let { heads += AvcStill.units(it.bytes()) }
                    }
                    if (output < 0) {
                        if (input < 0 && ++idle > StuckAfter) throw IOException("the encoder stopped answering")
                        continue
                    }
                    idle = 0
                    if (info.size > 0) {
                        val data = codec.getOutputBuffer(output)!!
                        data.position(info.offset)
                        data.limit(info.offset + info.size)
                        val found = AvcStill.units(data.bytes())
                        if (heads.size < 2) heads += found.filter { AvcStill.kind(it) == 7 || AvcStill.kind(it) == 8 }
                        if (found.any { AvcStill.kind(it) == 1 }) throw IOException("the encoder didn't make whole pictures")
                        val slices = found.filter { AvcStill.kind(it) == 5 }
                        if (slices.isNotEmpty()) {
                            val sample = AvcStill.sized(slices)
                            out.write(sample)
                            pictures += TvPicture(cues[pictures.size].frame, written, sample.size)
                            written += sample.size
                        }
                    }
                    codec.releaseOutputBuffer(output, false)
                    if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) break
                }
            }
            if (pictures.size != cues.size) throw IOException("the encoder lost ${cues.size - pictures.size} pictures")
            val still = heads.firstOrNull { AvcStill.kind(it) == 7 }?.let { sps -> heads.firstOrNull { AvcStill.kind(it) == 8 }?.let { AvcStill.from(sps, it, look.level) } }
            return TvShow(still ?: throw IOException("the encoder's video can't be stretched"), pictures, into, width, height)
        } finally {
            runCatching { codec.stop() }
            codec.release()
        }
    }

    private fun ByteBuffer.bytes() = ByteArray(remaining()).also { duplicate().get(it) }

    private fun fill(image: Image, colours: TvColors) {
        val (y, u, v) = image.planes
        colours.fill(y.buffer, y.rowStride, y.pixelStride, u.buffer, v.buffer, u.rowStride, u.pixelStride)
    }
}

internal class TvColors(private val width: Int, private val height: Int) {
    private val bright = ByteArray(width * height)
    private val blues = ByteArray(width * height / 4)
    private val reds = ByteArray(width * height / 4)

    fun take(pixels: IntArray, left: Int, top: Int, wide: Int, high: Int) {
        for (row in 0 until high) {
            var at = row * wide
            var to = (top + row) * width + left
            repeat(wide) {
                val c = pixels[at++]
                bright[to++] = ((11966 * (c ushr 16 and 0xFF) + 40254 * (c ushr 8 and 0xFF) + 4064 * (c and 0xFF) + 1081344) shr 16).toByte()
            }
        }
        for (row in 0 until high / 2) {
            var at = row * 2 * wide
            var to = (top / 2 + row) * (width / 2) + left / 2
            repeat(wide / 2) {
                val a = pixels[at]
                val b = pixels[at + 1]
                val c = pixels[at + wide]
                val d = pixels[at + wide + 1]
                val red = (a ushr 16 and 0xFF) + (b ushr 16 and 0xFF) + (c ushr 16 and 0xFF) + (d ushr 16 and 0xFF)
                val green = (a ushr 8 and 0xFF) + (b ushr 8 and 0xFF) + (c ushr 8 and 0xFF) + (d ushr 8 and 0xFF)
                val blue = (a and 0xFF) + (b and 0xFF) + (c and 0xFF) + (d and 0xFF)
                blues[to] = ((-6596 * red - 22188 * green + 28784 * blue + 33685504) shr 18).toByte()
                reds[to++] = ((28784 * red - 26145 * green - 2639 * blue + 33685504) shr 18).toByte()
                at += 2
            }
        }
    }

    fun fill(y: ByteBuffer, yRow: Int, yStep: Int, u: ByteBuffer, v: ByteBuffer, uvRow: Int, uvStep: Int) {
        spread(bright, width, height, y, yRow, yStep)
        spread(blues, width / 2, height / 2, u, uvRow, uvStep)
        spread(reds, width / 2, height / 2, v, uvRow, uvStep)
    }

    private fun spread(from: ByteArray, wide: Int, high: Int, into: ByteBuffer, stride: Int, step: Int) {
        for (row in 0 until high) {
            var at = row * wide
            var to = row * stride
            if (step == 1) {
                into.position(to)
                into.put(from, at, wide)
            } else {
                repeat(wide) {
                    into.put(to, from[at++])
                    to += step
                }
            }
        }
    }
}
