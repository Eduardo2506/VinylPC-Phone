package com.mochyy.mochymusic.cast

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Rect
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

enum class TvLook(val width: Int, val height: Int, internal val level: Int, internal val pictureBits: Int, internal val steps: Int, internal val changing: Int) {
    Simple(1280, 720, 31, 800_000, 6, 280),
    Full(1920, 1080, 40, 1_300_000, 12, 400),
    ;

    internal fun changing(hurry: Boolean) = if (hurry) minOf(changing, HurriedPictures) else changing

    private companion object {
        const val HurriedPictures = 220
    }
}

internal class TvCue(val frame: Int, val line: Int, val from: Int = line, val progress: Float = 1f)

internal object TvTimeline {
    private const val StepFrames = 3
    private const val LeastApart = 6
    private const val ChangeFrames = 12
    private const val EarlyMs = 160L

    fun cues(durationMs: Long, everyMs: Long, steps: Int, changing: Int, lineAt: (Long) -> Int): List<TvCue> {
        val frames = (durationMs * TvMovie.FramesPerSecond / 1000L).toInt()
        val tick = (everyMs * TvMovie.FramesPerSecond / 1000L).toInt()
        val changes = arrayListOf(0 to lineAt(EarlyMs))
        for (frame in StepFrames until frames step StepFrames) {
            val last = changes.last()
            if (frame - last.first < LeastApart) continue
            val line = lineAt(frame * 1000L / TvMovie.FramesPerSecond + EarlyMs)
            if (line != last.second) changes += frame to line
        }
        val each = (changing / changes.size).coerceIn(1, steps)
        val cues = ArrayList<TvCue>()
        for ((n, change) in changes.withIndex()) {
            val (start, line) = change
            val end = changes.getOrNull(n + 1)?.first ?: frames
            if (n == 0) {
                cues += TvCue(0, line)
            } else {
                val room = minOf(ChangeFrames, end - start)
                val count = minOf(each, room)
                for (step in 0 until count) cues += TvCue(start + step * room / count, line, changes[n - 1].second, eased((step + 1f) / count))
            }
            while (cues.last().frame + tick <= end - LeastApart) cues += TvCue(cues.last().frame + tick, line)
        }
        return cues
    }

    private fun eased(at: Float): Float = if (at >= 1f) 1f else at * at * (3f - 2f * at)
}

internal class TvScreen(context: Context, private val song: TvSong, private val cover: Bitmap?, private val look: TvLook) {
    private class Line(val picture: Bitmap, val middle: Float)

    private val bold = ResourcesCompat.getFont(context, R.font.inter_bold) ?: Typeface.DEFAULT_BOLD
    private val medium = ResourcesCompat.getFont(context, R.font.inter_medium) ?: Typeface.DEFAULT
    private val scale = look.width / DesignWidth
    private val places = song.lyrics?.lines.orEmpty().indices.filter { song.lyrics!!.lines[it].isNotBlank() }
    private val sung = places.isNotEmpty()
    private val bar = if (sung) RectF(CoverLeft, 838f, CoverLeft + CoverSide, 846f) else RectF(CoverLeft, 946f, DesignWidth - CoverLeft, 954f)
    private val back = Bitmap.createBitmap(look.width, look.height, Bitmap.Config.ARGB_8888).also { drawBack(Canvas(it)) }
    private val lines = linesOf()
    private val whole = Bitmap.createBitmap(look.width, look.height, Bitmap.Config.ARGB_8888)
    private val canvas = Canvas(whole)
    private val everything = listOf(Rect(0, 0, look.width, look.height))
    private val moving = listOfNotNull(
        pixels(bar.left - 4f, bar.top - 4f, bar.right + 4f, bar.bottom + 4f),
        if (sung) pixels(LyricsLeft - 20f, 0f, LyricsLeft + LyricsWidth + 20f, DesignHeight) else null,
    )
    private var begun = false

    val picture: Bitmap get() = whole

    fun draw(cue: TvCue): List<Rect> {
        val changed = if (begun) moving else everything
        begun = true
        for (part in changed) canvas.drawBitmap(back, part, part, null)
        if (sung) drawLyrics(cue)
        drawBar(cue.frame * 1000L / TvMovie.FramesPerSecond)
        return changed
    }

    private fun pixels(left: Float, top: Float, right: Float, bottom: Float) = Rect(
        (left * scale).toInt() / 2 * 2,
        (top * scale).toInt() / 2 * 2,
        ((right * scale).toInt() / 2 * 2 + 2).coerceAtMost(look.width),
        ((bottom * scale).toInt() / 2 * 2 + 2).coerceAtMost(look.height),
    )

    private fun drawBar(positionMs: Long) {
        val done = if (song.durationMs > 0L) (positionMs.toFloat() / song.durationMs).coerceIn(0f, 1f) else 0f
        val high = bar.height()
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE }
        canvas.save()
        canvas.scale(scale, scale)
        canvas.drawRoundRect(RectF(bar.left, bar.top, bar.left + high + (bar.width() - high) * done, bar.bottom), high / 2, high / 2, paint)
        canvas.restore()
    }

    private fun linesOf(): List<Line> {
        var top = 0f
        return places.map { place ->
            val layout = text(song.lyrics!!.lines[place], bold, LyricsSize * scale, (LyricsWidth * scale).toInt(), 4)
            val picture = Bitmap.createBitmap(layout.width, layout.height.coerceAtLeast(1), Bitmap.Config.ALPHA_8)
            layout.draw(Canvas(picture))
            Line(picture, top + picture.height / 2f).also { top += picture.height + LyricsGap * scale }
        }
    }

    private fun spot(line: Int): Int {
        val wanted = if (line >= 0) line else -line - 1
        val at = places.binarySearch(wanted)
        return (if (at >= 0) at else -at - 1).coerceIn(places.indices)
    }

    private fun drawLyrics(cue: TvCue) {
        val old = spot(cue.from)
        val now = spot(cue.line)
        val focus = lines[old].middle + (lines[now].middle - lines[old].middle) * cue.progress
        val centre = LyricsCentre * scale
        val reach = LyricsReach * scale
        val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
        for ((n, line) in lines.withIndex()) {
            val away = line.middle - focus
            if (kotlin.math.abs(away) >= reach) continue
            var lit = 0f
            if (n == old && cue.from >= 0) lit += 1f - cue.progress
            if (n == now && cue.line >= 0) lit += cue.progress
            val near = 1f - kotlin.math.abs(away) / reach
            val strength = DimStrength * near * kotlin.math.sqrt(near)
            paint.color = Color.argb(((strength + (1f - strength) * lit) * 255f).toInt().coerceIn(0, 255), 255, 255, 255)
            val size = DimSize + (1f - DimSize) * lit
            canvas.save()
            canvas.translate(LyricsLeft * scale, centre + away)
            canvas.scale(size, size)
            canvas.drawBitmap(line.picture, 0f, -line.picture.height / 2f, paint)
            canvas.restore()
        }
    }

    private fun drawBack(canvas: Canvas) {
        val glow = glow()
        canvas.drawBitmap(glow, null, Rect(0, 0, look.width, look.height), Paint(Paint.FILTER_BITMAP_FLAG))
        canvas.scale(scale, scale)
        val side = if (sung) CoverSide else 600f
        val top = if (sung) 236f else 230f
        drawDisc(canvas, CoverLeft + side * 0.96f, top + side / 2, side * 0.46f)
        drawCover(canvas, RectF(CoverLeft, top, CoverLeft + side, top + side))
        val from = song.album?.takeIf { it.isNotBlank() && it != song.title }
        if (sung) {
            val width = CoverSide.toInt()
            val title = text(song.title, bold, 42f, width, 2, centred = true)
            draw(canvas, title, CoverLeft, bar.bottom + 34f)
            draw(canvas, text(listOfNotNull(song.artist, from).joinToString(" — "), medium, 28f, width, 1, 0xC0, centred = true), CoverLeft, bar.bottom + 46f + title.height)
        } else {
            val left = CoverLeft + side * 1.42f + 80f
            val width = (DesignWidth - CoverLeft - left).toInt()
            val title = text(song.title, bold, 80f, width, 3)
            val artist = text(song.artist, medium, 46f, width, 2, 0xD2)
            val album = from?.let { text(it, medium, 36f, width, 1, 0x96) }
            var at = top + (side - title.height - 22f - artist.height - (album?.let { it.height + 16f } ?: 0f)) / 2
            draw(canvas, title, left, at)
            at += title.height + 22f
            draw(canvas, artist, left, at)
            if (album != null) draw(canvas, album, left, at + artist.height + 16f)
        }
        val rail = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0x48FFFFFF }
        canvas.drawRoundRect(bar, bar.height() / 2, bar.height() / 2, rail)
    }

    private fun glow(): Bitmap {
        val colours = IntArray(GlowWide * GlowHigh)
        val picture = cover
        if (picture != null) {
            Bitmap.createScaledBitmap(picture, GlowWide, GlowHigh, true).getPixels(colours, 0, GlowWide, 0, 0, GlowWide, GlowHigh)
        } else {
            for (n in colours.indices) colours[n] = Color.HSVToColor(floatArrayOf(265f, 0.45f, 0.5f - 0.35f * n / colours.size))
        }
        TvGlow.soften(colours, GlowWide, GlowHigh)
        val small = Bitmap.createBitmap(GlowWide, GlowHigh, Bitmap.Config.ARGB_8888)
        small.setPixels(colours, 0, GlowWide, 0, 0, GlowWide, GlowHigh)
        return small
    }

    private fun drawDisc(canvas: Canvas, x: Float, y: Float, radius: Float) {
        val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        for (step in 1..6) {
            paint.color = 0x0C000000
            canvas.drawCircle(x, y + 6f, radius + step * 4f, paint)
        }
        paint.color = 0xFF0C0C0E.toInt()
        canvas.drawCircle(x, y, radius, paint)
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = 2.2f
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
            paint.color = Color.WHITE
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
        for (step in 1..8) {
            val out = step * 4f
            paint.color = 0x0C000000
            canvas.drawRoundRect(RectF(box.left - out, box.top - out + 10f, box.right + out, box.bottom + out + 10f), CoverCorner + out, CoverCorner + out, paint)
        }
        paint.color = 0xFF232328.toInt()
        cover?.let {
            paint.color = Color.WHITE
            paint.shader = shaderFor(it, box.left, box.top, box.width())
        }
        canvas.drawRoundRect(box, CoverCorner, CoverCorner, paint)
    }

    private fun shaderFor(picture: Bitmap, left: Float, top: Float, side: Float): Shader =
        BitmapShader(picture, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP).apply {
            val by = side / minOf(picture.width, picture.height)
            setLocalMatrix(
                Matrix().apply {
                    setScale(by, by)
                    postTranslate(left - (picture.width * by - side) / 2, top - (picture.height * by - side) / 2)
                },
            )
        }

    private fun text(words: String, face: Typeface, size: Float, width: Int, most: Int, strength: Int = 0xFF, centred: Boolean = false): StaticLayout {
        val paint = TextPaint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG).apply {
            typeface = face
            textSize = size
            letterSpacing = -0.015f
            color = Color.argb(strength, 0xFF, 0xFF, 0xFF)
        }
        return StaticLayout.Builder.obtain(words, 0, words.length, paint, width)
            .setAlignment(if (centred) Layout.Alignment.ALIGN_CENTER else Layout.Alignment.ALIGN_NORMAL)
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

    private companion object {
        const val DesignWidth = 1920f
        const val DesignHeight = 1080f
        const val CoverLeft = 150f
        const val CoverSide = 560f
        const val CoverCorner = 24f
        const val LyricsLeft = 1040f
        const val LyricsWidth = 770f
        const val LyricsSize = 62f
        const val LyricsGap = 52f
        const val LyricsCentre = 510f
        const val LyricsReach = 560f
        const val DimStrength = 0.62f
        const val DimSize = 0.88f
        const val GlowWide = 64
        const val GlowHigh = 36
    }
}

internal object TvGlow {
    private const val Reach = 6
    private const val Passes = 3
    private const val Vivid = 1.35f
    private const val Brightness = 0.27f

    fun soften(colours: IntArray, wide: Int, high: Int) {
        val parts = Array(3) { part -> FloatArray(colours.size) { (colours[it] ushr (16 - part * 8) and 0xFF) / 255f } }
        for (part in parts) {
            repeat(Passes) {
                blur(part, high, wide, 1, wide)
                blur(part, wide, high, wide, 1)
            }
        }
        var total = 0f
        for (n in colours.indices) total += grey(parts, n)
        val by = minOf(1f, Brightness / (total / colours.size).coerceAtLeast(0.01f))
        for (n in colours.indices) {
            val grey = grey(parts, n)
            var colour = 0xFF
            for (part in parts) colour = colour shl 8 or (((grey + (part[n] - grey) * Vivid) * by).coerceIn(0f, 1f) * 255f + 0.5f).toInt()
            colours[n] = colour
        }
    }

    private fun grey(parts: Array<FloatArray>, n: Int) = parts[0][n] * 0.2126f + parts[1][n] * 0.7152f + parts[2][n] * 0.0722f

    private fun blur(values: FloatArray, rows: Int, length: Int, step: Int, stride: Int) {
        val line = FloatArray(length)
        for (row in 0 until rows) {
            val start = row * stride
            for (n in 0 until length) line[n] = values[start + n * step]
            for (n in 0 until length) {
                var sum = 0f
                for (d in -Reach..Reach) sum += line[(n + d).coerceIn(0, length - 1)]
                values[start + n * step] = sum / (2 * Reach + 1)
            }
        }
    }
}
