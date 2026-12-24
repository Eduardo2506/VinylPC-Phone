package com.mochyy.mochymusic.recognition

import com.mochyy.mochymusic.db.MusicDatabase
import com.mochyy.mochymusic.db.entities.RecognitionHistory
import com.mochyy.mochymusic.importer.ImportedTrack
import com.mochyy.mochymusic.importer.TrackMatcher
import com.mochyy.mochymusic.module.catalog.SongItem
import com.music.shazamkit.models.RecognitionResult
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import timber.log.Timber
import javax.inject.Inject

class RecognizedSongs @Inject constructor(private val database: MusicDatabase) {
    suspend fun find(result: RecognitionResult): SongItem? = withContext(Dispatchers.IO) {
        val song = try {
            TrackMatcher().match(
                ImportedTrack(title = result.title, artist = result.artist, album = result.album, isrc = result.isrc),
            )
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Timber.w(e, "Recognised song search failed")
            null
        }
        remember(result, song)
        song
    }

    private fun remember(result: RecognitionResult, song: SongItem?) {
        database.insert(
            RecognitionHistory(
                trackId = result.trackId,
                title = result.title,
                artist = result.artist,
                album = result.album,
                coverArtUrl = result.coverArtUrl,
                coverArtHqUrl = result.coverArtHqUrl,
                genre = result.genre,
                releaseDate = result.releaseDate,
                label = result.label,
                shazamUrl = result.shazamUrl,
                appleMusicUrl = result.appleMusicUrl,
                spotifyUrl = result.spotifyUrl,
                isrc = result.isrc,
                youtubeVideoId = song?.id,
            ),
        )
    }
}
