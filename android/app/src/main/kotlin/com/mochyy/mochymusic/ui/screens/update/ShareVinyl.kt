package com.mochyy.mochymusic.ui.screens.update

import android.content.Context
import android.content.Intent
import com.mochyy.mochymusic.R

private const val DownloadPage = "https://eduardo2506.github.io/VinylPC-Phone/"

fun shareVinyl(context: Context) {
    val send = Intent(Intent.ACTION_SEND)
        .setType("text/plain")
        .putExtra(Intent.EXTRA_SUBJECT, "Vinyl")
        .putExtra(Intent.EXTRA_TEXT, context.getString(R.string.share_vinyl_words, DownloadPage))
    runCatching {
        context.startActivity(Intent.createChooser(send, context.getString(R.string.share_vinyl)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }
}
