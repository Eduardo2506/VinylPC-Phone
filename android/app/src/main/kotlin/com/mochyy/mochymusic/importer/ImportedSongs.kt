package com.mochyy.mochymusic.importer

import android.content.Context
import com.mochyy.mochymusic.App
import com.mochyy.mochymusic.R
import com.mochyy.mochymusic.db.MusicDatabase
import com.mochyy.mochymusic.module.catalog.CatalogArtistRef
import com.mochyy.mochymusic.module.catalog.SongItem
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import timber.log.Timber
import java.io.File
import java.io.IOException
import java.security.MessageDigest

object ImportedSongs {
    private const val Prefix = "import:"
    private const val FileName = "import_links.json"
    private const val StepMs = 2_500L
    private const val FirstRestMs = 60_000L
    private const val LongestRestMs = 15 * 60_000L

    private val json = Json { ignoreUnknownKeys = true }
    private val searching = Mutex()
    private val lock = Any()
    private var links: HashMap<String, SongItem>? = null
    private var linking: Job? = null

    fun isPlaceholder(id: String): Boolean = id.startsWith(Prefix)

    fun placeholder(track: ImportedTrack): SongItem = SongItem(
        id = Prefix + digest(track.matchKey()),
        title = track.title,
        artists = TrackMatcher.splitArtists(track.artist).map { CatalogArtistRef(name = it) },
        duration = track.durationMs?.let { (it / 1000).toInt() }?.takeIf { it > 0 },
        thumbnail = track.thumbnailUrl.orEmpty(),
    )

    suspend fun onlineId(context: Context, id: String): String {
        val song = linked(context, id) ?: find(context, id)
        return song?.id ?: throw IOException(context.getString(R.string.import_song_not_found))
    }

    fun publicId(id: String): String? = if (isPlaceholder(id)) linked(App.appContext(), id)?.id else id

    fun start(context: Context) {
        synchronized(lock) {
            if (linking?.isActive == true) return
            linking = ImportedVersions.scope.launch { linkAll(context) }
        }
    }

    suspend fun applyLinks(context: Context, database: MusicDatabase) {
        val matches = ImportMatches.get(context)
        for (match in matches.withPrefix(Prefix)) {
            val song = linked(context, match.songId) ?: continue
            val saved = database.getSongById(match.songId)?.song
            if (saved != null && (saved.isDownloaded || saved.dateDownload != null)) continue
            try {
                ImportedVersions.replace(context, database, match.songId, song)
                matches.moveTo(match, song)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Timber.w(e, "Couldn't link an imported song")
            }
        }
    }

    private suspend fun linkAll(context: Context) {
        var rest = FirstRestMs
        for (match in ImportMatches.get(context).withPrefix(Prefix)) {
            var asked = false
            while (!asked && linked(context, match.songId) == null) {
                try {
                    find(context, match.songId)
                    asked = true
                    rest = FirstRestMs
                    delay(StepMs)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    delay(rest)
                    rest = (rest * 2).coerceAtMost(LongestRestMs)
                }
            }
        }
    }

    private suspend fun find(context: Context, id: String): SongItem? = searching.withLock {
        linked(context, id)?.let { return@withLock it }
        val track = ImportMatches.get(context).forSong(id)?.track ?: return@withLock null
        TrackMatcher(failWhenOffline = true).match(track)?.also { link(context, id, it) }
    }

    private fun linked(context: Context, id: String): SongItem? = synchronized(lock) { all(context)[id] }

    private fun link(context: Context, id: String, song: SongItem) = synchronized(lock) {
        val current = all(context)
        current[id] = song
        runCatching {
            val file = File(context.filesDir, FileName)
            val temp = File(context.filesDir, "$FileName.tmp")
            temp.writeText(json.encodeToString<Map<String, SongItem>>(current))
            if (!temp.renameTo(file)) {
                file.writeText(temp.readText())
                temp.delete()
            }
        }.onFailure { Timber.w(it, "Couldn't save the imported links") }
    }

    private fun all(context: Context): HashMap<String, SongItem> {
        links?.let { return it }
        val loaded = HashMap<String, SongItem>()
        val file = File(context.filesDir, FileName)
        if (file.exists()) {
            runCatching { loaded.putAll(json.decodeFromString<Map<String, SongItem>>(file.readText())) }
                .onFailure { Timber.w(it, "Couldn't read the imported links") }
        }
        links = loaded
        return loaded
    }

    private fun digest(text: String): String =
        MessageDigest.getInstance("SHA-256").digest(text.toByteArray()).joinToString("") { "%02x".format(it) }.take(24)
}
