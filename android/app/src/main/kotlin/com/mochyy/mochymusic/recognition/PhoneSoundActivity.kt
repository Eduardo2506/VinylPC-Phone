package com.mochyy.mochymusic.recognition

import android.Manifest
import android.content.Intent
import android.media.projection.MediaProjectionConfig
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import com.mochyy.mochymusic.R
import com.mochyy.mochymusic.ui.component.TopToaster

class PhoneSoundActivity : ComponentActivity() {
    private val permissions = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        if (MusicRecognitionService.hasRecordPermission(this)) askForSound() else finish()
    }

    private val sound = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { answer ->
        val grant = answer.data
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && answer.resultCode == RESULT_OK && grant != null) {
            PhoneSoundService.start(this, grant)
            TopToaster.show(getString(R.string.recognize_phone_waiting_note), iconRes = R.drawable.graphic_eq)
        }
        finish()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (!PhoneSound.works(this)) return finish()
        if (savedInstanceState != null) return
        val wanted = buildList {
            add(Manifest.permission.RECORD_AUDIO)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) add(Manifest.permission.POST_NOTIFICATIONS)
        }
        permissions.launch(wanted.toTypedArray())
    }

    private fun askForSound() {
        val manager = getSystemService(MediaProjectionManager::class.java)
        val question: Intent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            manager.createScreenCaptureIntent(MediaProjectionConfig.createConfigForDefaultDisplay())
        } else {
            manager.createScreenCaptureIntent()
        }
        runCatching { sound.launch(question) }.onFailure { finish() }
    }
}
