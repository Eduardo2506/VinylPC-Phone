package com.mochyy.mochymusic.recognition

import android.app.StatusBarManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.os.Build
import com.mochyy.mochymusic.R
import com.mochyy.mochymusic.link.isTelevision
import com.mochyy.mochymusic.module.catalog.SongItem
import com.music.shazamkit.models.RecognitionResult
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

object PhoneSound {
    const val ActionOpen = "com.mochyy.mochymusic.action.RECOGNIZED"

    sealed interface Stage {
        data object Idle : Stage
        data object Waiting : Stage
        data object Listening : Stage
        data object Quiet : Stage
        data object Unknown : Stage
        data object Offline : Stage
        data class Found(val result: RecognitionResult, val song: SongItem?) : Stage
    }

    private val state = MutableStateFlow<Stage>(Stage.Idle)
    val stage: StateFlow<Stage> = state.asStateFlow()

    internal fun tell(stage: Stage) {
        state.value = stage
    }

    fun taken() {
        state.value = Stage.Idle
    }

    fun works(context: Context): Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && !context.isTelevision()

    fun begin(context: Context) =
        context.startActivity(Intent(context, PhoneSoundActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))

    fun cancel(context: Context) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) context.stopService(Intent(context, PhoneSoundService::class.java))
        state.value = Stage.Idle
    }

    fun canOfferTile(): Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU

    fun offerTile(context: Context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        context.getSystemService(StatusBarManager::class.java)?.requestAddTileService(
            ComponentName(context, PhoneSoundTile::class.java),
            context.getString(R.string.recognize_title),
            Icon.createWithResource(context, R.drawable.mochy_notification),
            context.mainExecutor,
        ) {}
    }
}
