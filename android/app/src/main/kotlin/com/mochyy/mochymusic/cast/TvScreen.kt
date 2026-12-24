package com.mochyy.mochymusic.cast

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.text.TextUtils
import androidx.core.content.res.ResourcesCompat
import com.mochyy.mochymusic.R

class TvLyrics(val lines: List<String>, val at: (Long) -> Int)

class TvSong(val title: String, val artist: String, val album: String?, val durationMs: Long, val lyrics: TvLyrics?)

internal class TvCue(val frame: Int, val line: Int)

internal object TvTimeline {
    private const val StepFrames = 3
    private const val LeastApart = 6

    fun cues(durationMs: Long, everyMs: Long, lineAt: (Long) -> Int): List<TvCue> {
        val frames = (durationMs * TvMovie.FramesPerSecond / 1000L).toInt()
        val tick = (everyMs * TvMovie.FramesPerSecond / 1000L).toInt()
        val cues = arrayListOf(TvCue(0, lineAt(0L)))
        for (frame in StepFrames until frames step StepFrames) {
            val last = cues.last()
            if (frame - last.frame < LeastApart) continue
            val line = lineAt(frame * 1000L / TvMovie.FramesPerSecond)
            if (line != last.line || frame - last.frame >= tick) cues += TvCue(frame, line)
        }
        return cues
    }
}

internal class TvScreen(context: Context, private val song: TvSong, private val cover: Bitmap?) {
    private val bold = ResourcesCompat.getFont(context, R.font.inter_bold) ?: Typeface.DEFAULT_BOLD
    private val medium = ResourcesCompat.getFont(context, R.font.inter_medium) ?: Typeface.DEFAULT
    private val lines = song.lyrics?.lines.orEmpty()
    private val back = Bitmap.createBitmap(Width, Height, Bitmap.Config.ARGB_8888).also { drawBack(Canvas(it)) }
    private val whole = Bitmap.createBitmap(Width, Height, Bitmap.Config.ARGB_8888)
    private val canvas = Canvas(whole)

    fun draw(line: Int, positionMs: Long): Bitmap {
        canvas.drawBitmap(back, 0f, 0f, null)
        if (lines.isNotEmpty()) drawLyrics(line)
        val done = if (song.durationMs > 0L) (positionMs.toFloat() / song.durationMs).coerceIn(0f, 1f) else 0f
        val bar = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE }
        val length = (BarHeight + (Width - Side * 2 - BarHeight) * done)
        canvas.drawRoundRect(RectF(Side, BarTop, Side + length, BarTop + BarHeight), BarHeight / 2, BarHeight / 2, bar)
        return whole
    }

    private fun drawBack(canvas: Canvas) {
        val mood = cover?.let(::mood) ?: floatArrayOf(265f, 0.45f)
        val top = Color.HSVToColor(floatArrayOf(mood[0], mood[1], 0.36f))
        val low = Color.HSVToColor(floatArrayOf(mood[0], mood[1] * 0.9f, 0.11f))
        canvas.drawPaint(Paint().apply { shader = LinearGradient(0f, 0f, Width * 0.35f, Height.toFloat(), top, low, Shader.TileMode.CLAMP) })

        val sung = lines.isNotEmpty()
        val size = if (sung) 300f else 380f
        val x = Side
        val y = if (sung) 104f else 130f
        drawDisc(canvas, x + size * 0.96f, y + size / 2, size * 0.47f)
        drawCover(canvas, RectF(x, y, x + size, y + size))
        if (sung) {
            val title = text(song.title, bold, 34f, 440, 2)
            draw(canvas, title, x, y + size + 30f)
            draw(canvas, text(song.artist, medium, 25f, 440, 1, 0xC8), x, y + size + 38f + title.height)
        } else {
            val left = x + size * 1.43f + 56f
            val width = (Width - Side - left).toInt()
            val title = text(song.title, bold, 52f, width, 3)
            val artist = text(song.artist, medium, 32f, width, 2, 0xD2)
            val album = song.album?.takeIf { it.isNotBlank() && it != song.title }?.let { text(it, medium, 25f, width, 1, 0x96) }
            var at = y + (size - title.height - 14f - artist.height - (album?.let { it.height + 10f } ?: 0f)) / 2
            draw(canvas, title, left, at)
            at += title.height + 14f
            draw(canvas, artist, left, at)
            if (album != null) draw(canvas, album, left, at + artist.height + 10f)
        }
        val rail = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x38FFFFFF }
        canvas.drawRoundRect(RectF(Side, BarTop, Width - Side, BarTop + BarHeight), BarHeight / 2, BarHeight / 2, rail)
    }

    private fun drawDisc(canvas: Canvas, x: Float, y: Float, radius: Float) {
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFF0C0C0E.toInt() }
        canvas.drawCircle(x, y, radius, paint)
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = 1.6f
        paint.color = 0xFF29292E.toInt()
        var ring = radius * 0.93f
        while (ring > radius * 0.42f) {
            canvas.drawCircle(x, y, ring, paint)
            ring -= radius * 0.075f
        }
        paint.style = Paint.Style.FILL
        val label = radius * 0.35f
        val picture = cover
        if (picture != null) {
            paint.shader = shaderFor(picture, x - label, y - label, label * 2)
            canvas.drawCircle(x, y, label, paint)
            paint.shader = null
        } else {
            paint.color = 0xFFE8E8EA.toInt()
            canvas.drawCircle(x, y, label, paint)
        }
        paint.color = 0xFF0C0C0E.toInt()
        canvas.drawCircle(x, y, radius * 0.035f, paint)
    }

    private fun drawCover(canvas: Canvas, box: RectF) {
        val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
        paint.color = 0x3C000000
        canvas.drawRoundRect(RectF(box.left - 5f, box.top - 2f, box.right + 7f, box.bottom + 9f), 26f, 26f, paint)
        paint.color = 0xFF232328.toInt()
        cover?.let {
            paint.color = Color.WHITE
            paint.shader = shaderFor(it, box.left, box.top, box.width())
        }
        canvas.drawRoundRect(box, 20f, 20f, paint)
    }

    private fun shaderFor(picture: Bitmap, left: Float, top: Float, side: Float): Shader =
        BitmapShader(picture, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP).apply {
            val scale = side / minOf(picture.width, picture.height)
            setLocalMatrix(
                android.graphics.Matrix().apply {
                    setScale(scale, scale)
                    postTranslate(left - (picture.width * scale - side) / 2, top - (picture.height * scale - side) / 2)
                },
            )
        }

    private fun drawLyrics(line: Int) {
        val now = lines.getOrNull(line)
        val after = if (line >= 0) line + 1 else -line - 1
        var at = LyricsMiddle
        if (now != null) {
            val shown = text(now, bold, 46f, LyricsWidth, 4)
            val top = LyricsMiddle - shown.height / 2f
            lines.subList(0, line).lastOrNull { it.isNotBlank() }?.let { before ->
                val old = text(before, medium, 29f, LyricsWidth, 2, 0x69)
                draw(canvas, old, LyricsLeft, top - 26f - old.height)
            }
            draw(canvas, shown, LyricsLeft, top)
            at = top + shown.height + 28f
        } else {
            at -= 60f
        }
        var strength = 0x96
        for (next in lines.drop(after).filter { it.isNotBlank() }.take(if (now != null) 2 else 3)) {
            val shown = text(next, medium, 29f, LyricsWidth, 2, strength)
            if (at + shown.height > BarTop - 34f) break
            draw(canvas, shown, LyricsLeft, at)
            at += shown.height + 18f
            strength = strength * 2 / 3
        }
    }

    private fun text(words: String, face: Typeface, size: Float, width: Int, most: Int, strength: Int = 0xFF): StaticLayout {
        val paint = TextPaint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG).apply {
            typeface = face
            textSize = size
            letterSpacing = -0.015f
            color = Color.argb(strength, 0xFF, 0xFF, 0xFF)
        }
        return StaticLayout.Builder.obtain(words, 0, words.length, paint, width)
            .setAlignment(Layout.Alignment.ALIGN_NORMAL)
            .setIncludePad(false)
            .setMaxLines(most)
            .setEllipsize(TextUtils.TruncateAt.END)
            .build()
    }

    private fun draw(canvas: Canvas, layout: StaticLayout, x: Float, y: Float) {
        canvas.save()
        canvas.translate(x, y)
        layout.draw(canvas)
        canvas.restore()
    }

    private fun mood(picture: Bitmap): FloatArray {
        val small = Bitmap.createScaledBitmap(picture, 16, 16, true)
        val pixels = IntArray(256).also { small.getPixels(it, 0, 16, 0, 0, 16, 16) }
        val hsv = FloatArray(3)
        var x = 0.0
        var y = 0.0
        var total = 0.0
        for (pixel in pixels) {
            Color.colorToHSV(pixel, hsv)
            val weight = (hsv[1] * hsv[2]).toDouble()
            val turn = Math.toRadians(hsv[0].toDouble())
            x += Math.cos(turn) * weight
            y += Math.sin(turn) * weight
            total += weight
        }
        val hue = ((Math.toDegrees(Math.atan2(y, x)) + 360.0) % 360.0).toFloat()
        val strength = (total / pixels.size * 1.7).toFloat()
        return floatArrayOf(hue, if (strength < 0.08f) strength else strength.coerceIn(0.35f, 0.72f))
    }

    companion object {
        const val Width = 1280
        const val Height = 720
        private const val Side = 90f
        private const val BarTop = 626f
        private const val BarHeight = 6f
        private const val LyricsLeft = 640f
        private const val LyricsWidth = 550
        private const val LyricsMiddle = 306f
    }
}
