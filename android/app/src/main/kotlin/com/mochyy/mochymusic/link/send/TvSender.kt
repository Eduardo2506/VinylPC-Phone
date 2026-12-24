package com.mochyy.mochymusic.link.send

import android.content.Context
import com.mochyy.mochymusic.BuildConfig
import com.mochyy.mochymusic.core.updater.GithubRepoUrl
import com.mochyy.mochymusic.core.updater.ReleaseFeed
import com.mochyy.mochymusic.core.updater.UpdateChannel
import com.mochyy.mochymusic.core.updater.downloadApk
import com.mochyy.mochymusic.core.updater.getLatestRelease
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import timber.log.Timber
import java.io.Closeable
import java.io.File

sealed interface TvStage {
    data object Connecting : TvStage
    data object Allow : TvStage
    data class Downloading(val share: Float) : TvStage
    data class Sending(val share: Float) : TvStage
    data object Installing : TvStage
    data object Done : TvStage
    data class Failed(val trouble: TvTrouble) : TvStage

    val ended: Boolean get() = this is Done || this is Failed
}

data class TvJob(val name: String?, val stage: TvStage)

object TvSender {
    private const val KeyFile = "Televisor.key"
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val state = MutableStateFlow<TvJob?>(null)
    val job: StateFlow<TvJob?> = state.asStateFlow()

    private class Run(val name: String?) {
        @Volatile var stopped = false
        @Volatile var open: Closeable? = null
        var work: Job? = null
    }

    private var current: Run? = null

    @Synchronized
    fun stop() {
        current?.let { run ->
            run.stopped = true
            run.work?.cancel()
            scope.launch { runCatching { run.open?.close() } }
        }
        current = null
        state.value = null
    }

    @Synchronized
    fun send(context: Context, name: String?, address: String) {
        stop()
        val app = context.applicationContext
        val run = Run(name)
        current = run
        state.value = TvJob(name, TvStage.Connecting)
        run.work = scope.launch {
            val stage = try {
                deliver(app, run, address.substringBefore(':'), address.substringAfter(':', "").toIntOrNull() ?: TvDebug.Port)
                TvStage.Done
            } catch (why: TvException) {
                Timber.tag("Link").w("sending to the tv: ${why.message}")
                TvStage.Failed(why.trouble)
            } catch (why: CancellationException) {
                throw why
            } catch (why: Exception) {
                Timber.tag("Link").w(why, "sending to the tv")
                TvStage.Failed(TvTrouble.Refused)
            }
            if (isActive) say(run, stage)
        }
    }

    @Synchronized
    private fun say(run: Run, stage: TvStage) {
        if (current === run) state.value = TvJob(run.name, stage)
    }

    private suspend fun deliver(context: Context, run: Run, host: String, port: Int) {
        val key = TvKey.load(File(context.noBackupFilesDir, KeyFile))
        fun connect() = TvDebug.connect(host, port, key, { run.stopped }, { run.open = it }) { say(run, TvStage.Allow) }

        val arch = connect().use { archFor(it.run("getprop ro.product.cpu.abilist")) } ?: throw TvException(TvTrouble.WrongChip)
        val apk = ownApk(context, arch) ?: fetch(context, run, arch)
        say(run, TvStage.Sending(0f))
        connect().use { tv ->
            apk.inputStream().use { input ->
                tv.install(input, apk.length()) { share -> say(run, if (share >= 1f) TvStage.Installing else TvStage.Sending((share * 100).toInt() / 100f)) }
            }
            runCatching { tv.run("am start -a android.intent.action.MAIN -c android.intent.category.LEANBACK_LAUNCHER -p ${context.packageName}") }
        }
    }

    internal fun archFor(abis: String): String? = when {
        "arm64-v8a" in abis -> "arm64"
        "armeabi-v7a" in abis -> "armeabi"
        else -> null
    }

    private fun ownApk(context: Context, arch: String): File? {
        val info = context.applicationInfo
        if (BuildConfig.ARCHITECTURE != arch && BuildConfig.ARCHITECTURE != "universal") return null
        if (!info.splitSourceDirs.isNullOrEmpty()) return null
        return File(info.sourceDir).takeIf { it.canRead() && it.length() > 0 }
    }

    private suspend fun fetch(context: Context, run: Run, arch: String): File {
        say(run, TvStage.Downloading(0f))
        val latest = getLatestRelease(UpdateChannel.Release).getOrNull() ?: throw TvException(TvTrouble.NoDownload)
        val apkName = ReleaseFeed.Entry(latest.tag, "", "", "").apkName(arch)
        val wanted = latest.copy(apkName = apkName, apkUrl = "$GithubRepoUrl/releases/download/${latest.tag}/$apkName", apkSizeBytes = 0L)
        val apk = downloadApk(context, wanted) { share ->
            if (run.stopped) throw TvException(TvTrouble.Stopped)
            say(run, TvStage.Downloading((share * 100).toInt() / 100f))
        }
        return apk.getOrNull() ?: throw TvException(if (run.stopped) TvTrouble.Stopped else TvTrouble.NoDownload)
    }
}
