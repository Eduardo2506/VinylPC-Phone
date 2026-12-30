package com.mochyy.mochymusic.link.remote

import android.os.Looper
import androidx.media3.common.C
import androidx.media3.common.DeviceInfo
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.common.util.UnstableApi
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import com.mochyy.mochymusic.extensions.toMediaItem
import com.mochyy.mochymusic.playback.queues.ListQueue
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

@UnstableApi
class SteeredPlayer(private val remote: RemoteControl, scope: CoroutineScope) : SimpleBasePlayer(Looper.getMainLooper()) {
    private val following: List<Job> = listOf(
        scope.launch(Dispatchers.Main) { remote.now.collect { invalidateState() } },
        scope.launch(Dispatchers.Main) { remote.reachable.collect { invalidateState() } },
    )
    private var volumeBeforeMute = 0f

    fun letGo() = following.forEach { it.cancel() }

    override fun getState(): SimpleBasePlayer.State {
        val now = remote.now.value
        val state = SimpleBasePlayer.State.Builder()
        val song = now?.song
        if (now == null || song == null) return state.setAvailableCommands(commands(volume = false)).build()
        val queue = listOf(RemoteQueueItem(now.index, song)) + now.upNext
        val taken = HashSet<String>()
        val items = queue.mapNotNull { row ->
            val uid = "${row.index}:${row.song.id}"
            if (!taken.add(uid)) return@mapNotNull null
            val millis = if (row === queue.first() && now.duration > 0) now.duration else row.song.duration * 1000L
            val item = row.song.toMediaItem()
            SimpleBasePlayer.MediaItemData.Builder(uid)
                .setMediaItem(item)
                .setMediaMetadata(item.mediaMetadata)
                .setIsSeekable(true)
                .setDurationUs(if (millis > 0) millis * 1000L else C.TIME_UNSET)
                .build()
        }
        val volume = now.volume
        state.setAvailableCommands(commands(volume = volume != null))
            .setPlaylist(items)
            .setCurrentMediaItemIndex(0)
            .setPlaybackState(if (now.playing && !now.ready) Player.STATE_BUFFERING else Player.STATE_READY)
            .setPlayWhenReady(now.playing && remote.reachable.value, Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)
            .setContentPositionMs(now.positionAt(System.currentTimeMillis()).coerceAtLeast(0L))
            .setShuffleModeEnabled(now.shuffle)
            .setRepeatMode(now.repeat)
        if (volume != null) {
            state.setDeviceInfo(Elsewhere)
                .setDeviceVolume((volume * VolumeSteps).roundToInt().coerceIn(0, VolumeSteps))
                .setIsDeviceMuted(volume <= 0f)
        }
        return state.build()
    }

    override fun handleSetPlayWhenReady(playWhenReady: Boolean): ListenableFuture<*> {
        if (playWhenReady) remote.play() else remote.pause()
        return Futures.immediateVoidFuture()
    }

    override fun handleSeek(mediaItemIndex: Int, positionMs: Long, seekCommand: Int): ListenableFuture<*> {
        when (seekCommand) {
            Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM -> remote.next()
            Player.COMMAND_SEEK_TO_PREVIOUS, Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM -> remote.previous()
            else -> {
                val picked = if (mediaItemIndex > 0) remote.now.value?.upNext?.getOrNull(mediaItemIndex - 1) else null
                if (picked != null) remote.jump(picked.index) else remote.seek(if (positionMs == C.TIME_UNSET) 0L else positionMs.coerceAtLeast(0L))
            }
        }
        return Futures.immediateVoidFuture()
    }

    override fun handleSetShuffleModeEnabled(shuffleModeEnabled: Boolean): ListenableFuture<*> {
        remote.shuffle(shuffleModeEnabled)
        return Futures.immediateVoidFuture()
    }

    override fun handleSetRepeatMode(repeatMode: Int): ListenableFuture<*> {
        remote.repeat(repeatMode)
        return Futures.immediateVoidFuture()
    }

    override fun handleSetDeviceVolume(deviceVolume: Int, flags: Int): ListenableFuture<*> {
        remote.setVolume(deviceVolume.toFloat() / VolumeSteps)
        return Futures.immediateVoidFuture()
    }

    override fun handleIncreaseDeviceVolume(flags: Int): ListenableFuture<*> {
        remote.stepVolume(up = true)
        return Futures.immediateVoidFuture()
    }

    override fun handleDecreaseDeviceVolume(flags: Int): ListenableFuture<*> {
        remote.stepVolume(up = false)
        return Futures.immediateVoidFuture()
    }

    override fun handleSetDeviceMuted(muted: Boolean, flags: Int): ListenableFuture<*> {
        val volume = remote.now.value?.volume ?: 0f
        if (muted && volume > 0f) {
            volumeBeforeMute = volume
            remote.setVolume(0f)
        } else if (!muted && volume <= 0f && volumeBeforeMute > 0f) {
            remote.setVolume(volumeBeforeMute)
        }
        return Futures.immediateVoidFuture()
    }

    override fun handleSetMediaItems(mediaItems: List<MediaItem>, startIndex: Int, startPositionMs: Long): ListenableFuture<*> {
        remote.takeQueue(
            ListQueue(
                items = mediaItems,
                startIndex = if (startIndex == C.INDEX_UNSET) 0 else startIndex,
                position = if (startPositionMs == C.TIME_UNSET) 0L else startPositionMs,
            ),
        )
        return Futures.immediateVoidFuture()
    }

    override fun handleAddMediaItems(index: Int, mediaItems: List<MediaItem>): ListenableFuture<*> {
        remote.takeQueueEnd(mediaItems)
        return Futures.immediateVoidFuture()
    }

    override fun handleMoveMediaItems(fromIndex: Int, toIndex: Int, newIndex: Int): ListenableFuture<*> = Futures.immediateVoidFuture()

    override fun handleRemoveMediaItems(fromIndex: Int, toIndex: Int): ListenableFuture<*> {
        val upNext = remote.now.value?.upNext.orEmpty()
        remote.remove((fromIndex until toIndex).mapNotNull { upNext.getOrNull(it - 1)?.index })
        return Futures.immediateVoidFuture()
    }

    private fun commands(volume: Boolean): Player.Commands {
        val builder = Player.Commands.Builder().addAll(*Buttons)
        return (if (volume) builder.addAll(*VolumeButtons) else builder).build()
    }

    private companion object {
        const val VolumeSteps = 20

        val Elsewhere: DeviceInfo = DeviceInfo.Builder(DeviceInfo.PLAYBACK_TYPE_REMOTE).setMinVolume(0).setMaxVolume(VolumeSteps).build()

        val Buttons = intArrayOf(
            Player.COMMAND_PLAY_PAUSE,
            Player.COMMAND_SEEK_TO_NEXT,
            Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
            Player.COMMAND_SEEK_TO_PREVIOUS,
            Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
            Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM,
            Player.COMMAND_SEEK_TO_MEDIA_ITEM,
            Player.COMMAND_SEEK_TO_DEFAULT_POSITION,
            Player.COMMAND_SET_SHUFFLE_MODE,
            Player.COMMAND_SET_REPEAT_MODE,
            Player.COMMAND_SET_MEDIA_ITEM,
            Player.COMMAND_CHANGE_MEDIA_ITEMS,
            Player.COMMAND_GET_CURRENT_MEDIA_ITEM,
            Player.COMMAND_GET_TIMELINE,
            Player.COMMAND_GET_METADATA,
            Player.COMMAND_GET_AUDIO_ATTRIBUTES,
        )

        @Suppress("DEPRECATION")
        val VolumeButtons = intArrayOf(
            Player.COMMAND_GET_DEVICE_VOLUME,
            Player.COMMAND_SET_DEVICE_VOLUME,
            Player.COMMAND_SET_DEVICE_VOLUME_WITH_FLAGS,
            Player.COMMAND_ADJUST_DEVICE_VOLUME,
            Player.COMMAND_ADJUST_DEVICE_VOLUME_WITH_FLAGS,
        )
    }
}
