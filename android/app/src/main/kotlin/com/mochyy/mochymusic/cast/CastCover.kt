package com.mochyy.mochymusic.cast

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import java.io.ByteArrayOutputStream

internal object CastCover {
    const val Side = 480
    private const val Quality = 88

    fun jpeg(picture: ByteArray): ByteArray? {
        val cover = bitmap(picture) ?: return null
        return ByteArrayOutputStream().use { out -> out.takeIf { cover.compress(Bitmap.CompressFormat.JPEG, Quality, it) }?.toByteArray() }
    }

    fun bitmap(picture: ByteArray, side: Int = Side): Bitmap? {
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(picture, 0, picture.size, size)
        if (size.outWidth <= 0 || size.outHeight <= 0) return null
        val options = BitmapFactory.Options().apply { inSampleSize = shrink(size.outWidth, size.outHeight, side) }
        val whole = BitmapFactory.decodeByteArray(picture, 0, picture.size, options) ?: return null
        val across = minOf(whole.width, whole.height)
        val square = Bitmap.createBitmap(whole, (whole.width - across) / 2, (whole.height - across) / 2, across, across)
        return Bitmap.createScaledBitmap(square, side, side, true)
    }

    fun shrink(width: Int, height: Int, side: Int = Side): Int {
        var by = 1
        while (minOf(width, height) / (by * 2) >= side) by *= 2
        return by
    }
}
