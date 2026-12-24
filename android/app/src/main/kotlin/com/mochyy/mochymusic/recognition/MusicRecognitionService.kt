package com.mochyy.mochymusic.recognition

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.SystemClock
import androidx.core.content.ContextCompat
import com.mochyy.mochymusic.R
import com.music.shazamkit.Shazam
import com.music.shazamkit.models.RecognitionStatus
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import timber.log.Timber
import java.io.ByteArrayOutputStream
import kotlin.math.sqrt

object MusicRecognitionService {
    private const val Channels = AudioFormat.CHANNEL_IN_MONO
    private const val Encoding = AudioFormat.ENCODING_PCM_16BIT
    private const val LongestSeconds = 12
    private val Rates = intArrayOf(VibraSignature.REQUIRED_SAMPLE_RATE, 44_100)
    private val Sources = intArrayOf(MediaRecorder.AudioSource.VOICE_RECOGNITION, MediaRecorder.AudioSource.MIC)
    private val Tries = longArrayOf(4_000, 7_000, 10_000, 13_000)

    private const val LongestWaitMs = 60_000L
    private const val Audible = 0.0008f

    private class MicrophoneUnavailable : Exception()

    private val _level = MutableStateFlow(0f)
    val level: StateFlow<Float> = _level.asStateFlow()

    fun hasRecordPermission(context: Context): Boolean =
        ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

    suspend fun recognize(context: Context): RecognitionStatus {
        if (!hasRecordPermission(context)) {
            return RecognitionStatus.Error(context.getString(R.string.s3_recognition_mic_permission), microphone = true)
        }
        return try {
            listen(context, ::openMicrophone) ?: RecognitionStatus.NoMatch(context.getString(R.string.s3_recognition_no_match))
        } catch (e: CancellationException) {
            throw e
        } catch (e: MicrophoneUnavailable) {
            Timber.w("Recognition has no microphone")
            RecognitionStatus.Error(context.getString(R.string.s3_recognition_mic_unavailable), microphone = true)
        } catch (e: Exception) {
            Timber.w(e, "Recognition failed")
            RecognitionStatus.Error(e.message ?: context.getString(R.string.s3_recognition_failed))
        } finally {
            _level.value = 0f
        }
    }

    suspend fun recognizePhone(context: Context, open: () -> AudioRecord, onHeard: () -> Unit): RecognitionStatus? = try {
        listen(context, open, LongestWaitMs, onHeard)
    } catch (e: MicrophoneUnavailable) {
        null
    } finally {
        _level.value = 0f
    }

    private suspend fun listen(context: Context, open: () -> AudioRecord, waitMs: Long = 0L, onHeard: () -> Unit = {}): RecognitionStatus? = coroutineScope {
        val microphone = withContext(Dispatchers.IO) { open() }
        val heard = ByteArrayOutputStream()
        val sounding = CompletableDeferred<Unit>()
        if (waitMs == 0L) sounding.complete(Unit)
        val recording = launch(Dispatchers.IO) {
            try {
                val buffer = ByteArray(microphone.bufferSizeInFrames.coerceIn(1024, 8192) * 2)
                try {
                    microphone.startRecording()
                } catch (e: IllegalStateException) {
                    throw MicrophoneUnavailable()
                }
                if (microphone.recordingState != AudioRecord.RECORDSTATE_RECORDING) throw MicrophoneUnavailable()
                while (isActive) {
                    val count = microphone.read(buffer, 0, buffer.size)
                    if (count < 0) throw MicrophoneUnavailable()
                    val loud = loudness(buffer, count)
                    _level.value = loud
                    if (!sounding.isCompleted) {
                        if (loud < Audible) continue
                        sounding.complete(Unit)
                    }
                    synchronized(heard) { heard.write(buffer, 0, count) }
                }
            } finally {
                runCatching { microphone.stop() }
                microphone.release()
            }
        }
        if (waitMs > 0L) {
            if (withTimeoutOrNull(waitMs) { sounding.await() } == null) {
                recording.cancel()
                return@coroutineScope null
            }
            onHeard()
        }
        val begun = SystemClock.elapsedRealtime()
        var outcome: RecognitionStatus = RecognitionStatus.NoMatch(context.getString(R.string.s3_recognition_no_match))
        try {
            for (moment in Tries) {
                delay((begun + moment - SystemClock.elapsedRealtime()).coerceAtLeast(0))
                val sound = synchronized(heard) { heard.toByteArray() }
                if (sound.all { it == 0.toByte() }) throw MicrophoneUnavailable()
                outcome = name(context, sound, microphone.sampleRate)
                if (outcome is RecognitionStatus.Success) break
            }
        } finally {
            recording.cancel()
        }
        outcome
    }

    @SuppressLint("MissingPermission")
    private fun openMicrophone(): AudioRecord {
        for (source in Sources) {
            for (rate in Rates) {
                val least = AudioRecord.getMinBufferSize(rate, Channels, Encoding)
                if (least <= 0) continue
                val record = AudioRecord(source, rate, Channels, Encoding, maxOf(least, rate / 5))
                if (record.state == AudioRecord.STATE_INITIALIZED) return record
                record.release()
            }
        }
        throw MicrophoneUnavailable()
    }

    private suspend fun name(context: Context, sound: ByteArray, rate: Int): RecognitionStatus = withContext(Dispatchers.Default) {
        val longest = rate * 2 * LongestSeconds
        val recent = if (sound.size > longest) sound.copyOfRange(sound.size - longest, sound.size) else sound
        val ready = AudioResampler.resample(DecodedAudio(recent, 1, rate, Encoding), VibraSignature.REQUIRED_SAMPLE_RATE).getOrThrow()
        if (ready.data.size < VibraSignature.REQUIRED_SAMPLE_RATE) {
            return@withContext RecognitionStatus.NoMatch(context.getString(R.string.s3_recognition_no_match))
        }
        val millis = ready.data.size / 2 * 1000L / VibraSignature.REQUIRED_SAMPLE_RATE
        Shazam.recognize(VibraSignature.fromI16(ready.data), millis).fold(
            onSuccess = { found ->
                if (found != null) RecognitionStatus.Success(found) else RecognitionStatus.NoMatch(context.getString(R.string.s3_recognition_no_match))
            },
            onFailure = { problem ->
                Timber.w(problem, "Recognition could not ask")
                RecognitionStatus.Error(problem.message ?: context.getString(R.string.s3_recognition_failed))
            },
        )
    }

    internal fun loudness(sound: ByteArray, count: Int): Float {
        val samples = count / 2
        if (samples == 0) return 0f
        var sum = 0.0
        for (i in 0 until samples) {
            val value = ((sound[i * 2 + 1].toInt() shl 8) or (sound[i * 2].toInt() and 0xFF)) / 32768.0
            sum += value * value
        }
        return sqrt(sum / samples).toFloat()
    }
}
