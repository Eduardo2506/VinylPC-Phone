package com.mochyy.mochymusic.importer

import android.content.Context
import android.content.Intent
import androidx.core.content.FileProvider
import com.mochyy.mochymusic.R
import com.mochyy.mochymusic.db.entities.Song
import com.mochyy.mochymusic.ui.component.TopToaster
import com.mochyy.mochymusic.utils.youtubeIdOrNull
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

object HandedList {
    private const val FileType = "application/x-vinyl"

    fun canShare(songs: List<Song>): Boolean = songs.any { songId(it) != null }

    suspend fun copyLink(context: Context, name: String, songs: List<Song>): Boolean {
        val whole = HandedLink.make(name, songs.mapNotNull(::songId)) ?: return false
        val link = ShortLink.make(whole) ?: whole
        val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as? android.content.ClipboardManager ?: return false
        clipboard.setPrimaryClip(android.content.ClipData.newPlainText(name, link))
        TopToaster.show(text = context.getString(R.string.link_copied), iconRes = R.drawable.link)
        return true
    }

    suspend fun share(context: Context, name: String, songs: List<Song>) {
        val ready = songs.filter { songId(it) != null }
        if (ready.isEmpty()) {
            TopToaster.error(context.getString(R.string.handed_list_only_here))
            return
        }
        val whole = HandedLink.make(name, ready.map { it.song.id })
        val link = whole?.let { ShortLink.make(it) ?: it }
        val count = context.resources.getQuantityString(R.plurals.n_song, ready.size, ready.size)
        val send = Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_SUBJECT, name)
        if (link != null) {
            send.setType("text/plain").putExtra(Intent.EXTRA_TEXT, context.getString(R.string.handed_list_words, name, count, link))
        } else {
            val uri = runCatching { withContext(Dispatchers.IO) { fileOf(context, name, ready) } }.getOrElse {
                TopToaster.error(context.getString(R.string.handed_list_file_failed))
                return
            }
            send.setType(FileType).putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            send.clipData = android.content.ClipData.newRawUri(name, uri)
        }
        runCatching {
            context.startActivity(Intent.createChooser(send, context.getString(R.string.share)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }

    private fun songId(song: Song): String? = youtubeIdOrNull(song.song.id).takeUnless { song.song.isLocal }

    private fun fileOf(context: Context, name: String, songs: List<Song>): android.net.Uri {
        val folder = File(context.cacheDir, "list_share")
        folder.deleteRecursively()
        folder.mkdirs()
        val file = File(folder, HandedLink.fileName(name))
        val rows = songs.map { song ->
            CsvExportRow(
                playlistName = name,
                title = song.song.title,
                artist = song.artists.joinToString(", ") { it.name },
                album = song.album?.title ?: song.song.albumName,
                durationMs = song.song.duration.takeIf { it > 0 }?.times(1000L),
                videoId = song.song.id,
                thumbnailUrl = song.song.thumbnailUrl?.takeIf { it.startsWith("https://") },
            )
        }
        file.writeText("\uFEFF" + writeMochyCsv(rows))
        return FileProvider.getUriForFile(context, "${context.packageName}.FileProvider", file)
    }
}
