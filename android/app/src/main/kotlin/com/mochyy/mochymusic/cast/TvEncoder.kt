package com.mochyy.mochymusic.cast

import android.graphics.Bitmap
import android.media.Image
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.os.Bundle
import java.io.IOException
import java.nio.ByteBuffer

internal class TvShow(val still: AvcStill, val pictures: List<TvPicture>)

internal object TvEncoder {
    private const val Mime = "video/avc"
    private const val BitsPerSecond = 1_800_000
    private const val PicturesPerSecond = 2
    private const val WaitUs = 10_000L
    private const val StuckAfter = 600

    fun encode(cues: List<TvCue>, draw: (TvCue) -> Bitmap, keepGoing: () -> Unit): TvShow {
        val width = TvScreen.Width
        val height = TvScreen.Height
        val format = MediaFormat.createVideoFormat(Mime, width, height).apply {
            setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible)
            setInteger(MediaFormat.KEY_BIT_RATE, BitsPerSecond)
            setInteger(MediaFormat.KEY_FRAME_RATE, PicturesPerSecond)
            setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 0)
            setInteger(MediaFormat.KEY_PROFILE, MediaCodecInfo.CodecProfileLevel.AVCProfileBaseline)
            setInteger(MediaFormat.KEY_LEVEL, MediaCodecInfo.CodecProfileLevel.AVCLevel31)
        }
        val codec = MediaCodec.createEncoderByType(Mime)
        try {
            codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            codec.start()
            val pixels = IntArray(width * height)
            val info = MediaCodec.BufferInfo()
            val units = ArrayList<ByteArray>()
            val pictures = ArrayList<TvPicture>(cues.size)
            var fed = 0
            var ended = false
            var idle = 0
            while (true) {
                keepGoing()
                val input = if (ended) -1 else codec.dequeueInputBuffer(0L)
                if (input >= 0) {
                    val at = fed * 1_000_000L / PicturesPerSecond
                    if (fed == cues.size) {
                        codec.queueInputBuffer(input, 0, 0, at, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                        ended = true
                    } else {
                        draw(cues[fed]).getPixels(pixels, 0, width, 0, 0, width, height)
                        fill(codec.getInputImage(input) ?: throw IOException("the encoder has no picture to fill"), pixels, width, height)
                        codec.setParameters(Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0) })
                        codec.queueInputBuffer(input, 0, width * height * 3 / 2, at, 0)
                        fed++
                    }
                    idle = 0
                }
                val output = codec.dequeueOutputBuffer(info, if (input >= 0) 0L else WaitUs)
                if (output == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    for (name in listOf("csd-0", "csd-1")) codec.outputFormat.getByteBuffer(name)?.let { units += AvcStill.units(it.bytes()) }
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
                    units += found.filter { AvcStill.kind(it) == 7 || AvcStill.kind(it) == 8 }
                    if (found.any { AvcStill.kind(it) == 1 }) throw IOException("the encoder didn't make whole pictures")
                    val picture = found.filter { AvcStill.kind(it) == 5 }
                    if (picture.isNotEmpty()) pictures += TvPicture(cues[pictures.size].frame, AvcStill.sized(picture))
                }
                codec.releaseOutputBuffer(output, false)
                if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) break
            }
            if (pictures.size != cues.size) throw IOException("the encoder lost ${cues.size - pictures.size} pictures")
            val still = units.firstOrNull { AvcStill.kind(it) == 7 }?.let { sps -> units.firstOrNull { AvcStill.kind(it) == 8 }?.let { AvcStill.from(sps, it) } }
            return TvShow(still ?: throw IOException("the encoder's video can't be stretched"), pictures)
        } finally {
            runCatching { codec.stop() }
            codec.release()
        }
    }

    private fun ByteBuffer.bytes() = ByteArray(remaining()).also { duplicate().get(it) }

    private fun fill(image: Image, pixels: IntArray, width: Int, height: Int) {
        val (y, u, v) = image.planes
        TvColors.fill(pixels, width, height, y.buffer, y.rowStride, y.pixelStride, u.buffer, v.buffer, u.rowStride, u.pixelStride)
    }
}

internal object TvColors {
    fun fill(pixels: IntArray, width: Int, height: Int, y: ByteBuffer, yRow: Int, yStep: Int, u: ByteBuffer, v: ByteBuffer, uvRow: Int, uvStep: Int) {
        for (row in 0 until height) {
            var at = row * width
            var to = row * yRow
            repeat(width) {
                val c = pixels[at++]
                val red = c ushr 16 and 0xFF
                val green = c ushr 8 and 0xFF
                val blue = c and 0xFF
                y.put(to, ((11966 * red + 40254 * green + 4064 * blue + 1081344) shr 16).toByte())
                to += yStep
            }
        }
        for (row in 0 until height / 2) {
            var at = row * 2 * width
            var to = row * uvRow
            repeat(width / 2) {
                val a = pixels[at]
                val b = pixels[at + 1]
                val c = pixels[at + width]
                val d = pixels[at + width + 1]
                val red = (a ushr 16 and 0xFF) + (b ushr 16 and 0xFF) + (c ushr 16 and 0xFF) + (d ushr 16 and 0xFF)
                val green = (a ushr 8 and 0xFF) + (b ushr 8 and 0xFF) + (c ushr 8 and 0xFF) + (d ushr 8 and 0xFF)
                val blue = (a and 0xFF) + (b and 0xFF) + (c and 0xFF) + (d and 0xFF)
                u.put(to, ((-6596 * red - 22188 * green + 28784 * blue + 33685504) shr 18).toByte())
                v.put(to, ((28784 * red - 26145 * green - 2639 * blue + 33685504) shr 18).toByte())
                to += uvStep
                at += 2
            }
        }
    }
}
