package com.mochyy.mochymusic.recognition

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.Process
import androidx.annotation.RequiresApi
import androidx.core.app.NotificationChannelCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import androidx.core.content.IntentCompat
import com.mochyy.mochymusic.MainActivity
import com.mochyy.mochymusic.R
import com.music.shazamkit.models.RecognitionStatus
import dagger.hilt.android.AndroidEntryPoint
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import timber.log.Timber
import javax.inject.Inject

@RequiresApi(Build.VERSION_CODES.Q)
@AndroidEntryPoint
class PhoneSoundService : Service() {
    @Inject
    lateinit var songs: RecognizedSongs

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var projection: MediaProjection? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val grant = intent?.let { IntentCompat.getParcelableExtra(it, Grant, Intent::class.java) }
        val shown = runCatching {
            ServiceCompat.startForeground(this, WorkingId, working(R.string.recognize_phone_waiting), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION)
        }
        if (intent?.action == ActionStop || grant == null || shown.isFailure || projection != null) {
            shown.exceptionOrNull()?.let { Timber.w(it, "Phone sound couldn't start") }
            if (projection == null || intent?.action == ActionStop) {
                PhoneSound.taken()
                stopSelf()
            }
            return START_NOT_STICKY
        }
        scope.launch {
            try {
                listen(grant)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Timber.w(e, "Phone sound failed")
                end(PhoneSound.Stage.Quiet)
            }
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        scope.cancel()
        projection?.stop()
        projection = null
        if (PhoneSound.stage.value is PhoneSound.Stage.Waiting || PhoneSound.stage.value is PhoneSound.Stage.Listening) PhoneSound.taken()
        super.onDestroy()
    }

    private suspend fun listen(grant: Intent) {
        PhoneSound.tell(PhoneSound.Stage.Waiting)
        val allowed = getSystemService(MediaProjectionManager::class.java).getMediaProjection(Activity.RESULT_OK, grant)
            ?: return end(PhoneSound.Stage.Quiet)
        projection = allowed
        allowed.registerCallback(object : MediaProjection.Callback() {
            override fun onStop() = stopSelf()
        }, Handler(Looper.getMainLooper()))
        val outcome = MusicRecognitionService.recognizePhone(this, { recorder(allowed) }) {
            PhoneSound.tell(PhoneSound.Stage.Listening)
            say(WorkingId, working(R.string.recognize_phone_listening))
        }
        when (outcome) {
            null -> end(PhoneSound.Stage.Quiet)
            is RecognitionStatus.Success -> end(PhoneSound.Stage.Found(outcome.result, songs.find(outcome.result)))
            is RecognitionStatus.Error -> end(PhoneSound.Stage.Offline)
            else -> end(PhoneSound.Stage.Unknown)
        }
    }

    @SuppressLint("MissingPermission")
    private fun recorder(allowed: MediaProjection): AudioRecord {
        val heard = AudioPlaybackCaptureConfiguration.Builder(allowed)
            .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
            .addMatchingUsage(AudioAttributes.USAGE_GAME)
            .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
            .excludeUid(Process.myUid())
            .build()
        val format = AudioFormat.Builder()
            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
            .setSampleRate(Rate)
            .setChannelMask(AudioFormat.CHANNEL_IN_MONO)
            .build()
        return AudioRecord.Builder().setAudioFormat(format).setBufferSizeInBytes(Rate / 2).setAudioPlaybackCaptureConfig(heard).build()
    }

    private fun end(stage: PhoneSound.Stage) {
        PhoneSound.tell(stage)
        val (title, detail) = when (stage) {
            is PhoneSound.Stage.Found -> stage.result.title to getString(R.string.recognize_phone_found, stage.result.artist)
            PhoneSound.Stage.Quiet -> getString(R.string.recognize_phone_quiet) to getString(R.string.recognize_phone_quiet_note)
            PhoneSound.Stage.Offline -> getString(R.string.recognize_offline) to getString(R.string.recognize_offline_note)
            else -> getString(R.string.recognize_unknown) to getString(R.string.recognize_unknown_note)
        }
        channel(ResultChannel, NotificationManagerCompat.IMPORTANCE_HIGH, R.string.recognize_phone_channel)
        say(
            ResultId,
            NotificationCompat.Builder(this, ResultChannel)
                .setSmallIcon(R.drawable.mochy_notification)
                .setContentTitle(title)
                .setContentText(detail)
                .setStyle(NotificationCompat.BigTextStyle().bigText(detail))
                .setContentIntent(open())
                .setAutoCancel(true)
                .setPriority(NotificationCompat.PRIORITY_HIGH)
                .build(),
        )
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    private fun open(): PendingIntent = PendingIntent.getActivity(
        this,
        0,
        Intent(this, MainActivity::class.java).setAction(PhoneSound.ActionOpen).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    private fun working(title: Int): android.app.Notification {
        channel(WorkingChannel, NotificationManagerCompat.IMPORTANCE_LOW, R.string.recognize_title)
        val stop = PendingIntent.getService(this, 1, Intent(this, PhoneSoundService::class.java).setAction(ActionStop), PendingIntent.FLAG_IMMUTABLE)
        return NotificationCompat.Builder(this, WorkingChannel)
            .setSmallIcon(R.drawable.mochy_notification)
            .setContentTitle(getString(title))
            .setContentText(getString(R.string.recognize_phone_waiting_note))
            .setOngoing(true)
            .setSilent(true)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .addAction(0, getString(R.string.send_tv_cancel), stop)
            .build()
    }

    private fun channel(id: String, importance: Int, name: Int) = NotificationManagerCompat.from(this)
        .createNotificationChannel(NotificationChannelCompat.Builder(id, importance).setName(getString(name)).build())

    @SuppressLint("MissingPermission")
    private fun say(id: Int, notification: android.app.Notification) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            return
        }
        NotificationManagerCompat.from(this).notify(id, notification)
    }

    companion object {
        private const val Grant = "grant"
        private const val ActionStop = "com.mochyy.mochymusic.recognition.STOP"
        private const val WorkingChannel = "phone_sound"
        private const val ResultChannel = "phone_sound_found"
        private const val WorkingId = 4_721
        private const val ResultId = 4_722
        private const val Rate = 44_100

        fun start(context: Context, grant: Intent) =
            ContextCompat.startForegroundService(context, Intent(context, PhoneSoundService::class.java).putExtra(Grant, grant))
    }
}
