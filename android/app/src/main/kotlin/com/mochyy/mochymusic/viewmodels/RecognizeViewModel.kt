package com.mochyy.mochymusic.viewmodels

import android.content.Context
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.mochyy.mochymusic.db.MusicDatabase
import com.mochyy.mochymusic.db.entities.RecognitionHistory
import com.mochyy.mochymusic.db.entities.SongEntity
import com.mochyy.mochymusic.importer.ImportedTrack
import com.mochyy.mochymusic.importer.TrackMatcher
import com.mochyy.mochymusic.models.toMediaMetadata
import com.mochyy.mochymusic.module.catalog.SongItem
import com.mochyy.mochymusic.recognition.MusicRecognitionService
import com.mochyy.mochymusic.utils.SyncUtils
import com.music.shazamkit.models.RecognitionResult
import com.music.shazamkit.models.RecognitionStatus
import dagger.hilt.android.lifecycle.HiltViewModel
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import timber.log.Timber
import javax.inject.Inject

sealed interface HeardStage {
    data object Resting : HeardStage
    data object Listening : HeardStage
    data object Unknown : HeardStage
    data object Deaf : HeardStage
    data object Offline : HeardStage
    data class Named(val result: RecognitionResult, val song: SongItem? = null, val searching: Boolean = true) : HeardStage
}

@OptIn(ExperimentalCoroutinesApi::class)
@HiltViewModel
class RecognizeViewModel @Inject constructor(
    @ApplicationContext private val context: Context,
    private val database: MusicDatabase,
    private val syncUtils: SyncUtils,
) : ViewModel() {
    private val _stage = MutableStateFlow<HeardStage>(HeardStage.Resting)
    val stage: StateFlow<HeardStage> = _stage.asStateFlow()
    val level: StateFlow<Float> = MusicRecognitionService.level

    val before: StateFlow<List<RecognitionHistory>> = database.recognitionHistory()
        .map { all -> all.filter { it.youtubeVideoId != null }.distinctBy { it.youtubeVideoId }.take(Shown) }
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    val liked: StateFlow<Boolean> = stage
        .flatMapLatest { now ->
            val song = (now as? HeardStage.Named)?.song
            if (song == null) flowOf(false) else database.song(song.id).map { it?.song?.liked == true }
        }
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), false)

    private var job: Job? = null

    fun listen() {
        job?.cancel()
        job = viewModelScope.launch {
            _stage.value = HeardStage.Listening
            when (val outcome = MusicRecognitionService.recognize(context)) {
                is RecognitionStatus.Success -> found(outcome.result)
                is RecognitionStatus.NoMatch -> _stage.value = HeardStage.Unknown
                is RecognitionStatus.Error -> _stage.value = if (outcome.microphone) HeardStage.Deaf else HeardStage.Offline
                else -> _stage.value = HeardStage.Unknown
            }
        }
    }

    fun stop() {
        job?.cancel()
        if (_stage.value == HeardStage.Listening) _stage.value = HeardStage.Resting
    }

    private suspend fun found(result: RecognitionResult) {
        _stage.value = HeardStage.Named(result)
        val song = withContext(Dispatchers.IO) {
            try {
                TrackMatcher().match(
                    ImportedTrack(title = result.title, artist = result.artist, album = result.album, isrc = result.isrc),
                )
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Timber.w(e, "Recognised song search failed")
                null
            }
        }
        _stage.value = HeardStage.Named(result, song, searching = false)
        withContext(Dispatchers.IO) { remember(result, song) }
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

    fun toggleLike() {
        val song = (_stage.value as? HeardStage.Named)?.song ?: return
        viewModelScope.launch(Dispatchers.IO) {
            val known = database.song(song.id).first()?.song
            val changed: SongEntity
            if (known == null) {
                changed = song.toMediaMetadata().toSongEntity().toggleLike()
                database.withTransaction { insert(song.toMediaMetadata(), SongEntity::toggleLike) }
            } else {
                changed = known.toggleLike()
                database.withTransaction { update(changed) }
            }
            syncUtils.likeSong(changed)
        }
    }

    private companion object {
        const val Shown = 12
    }
}
