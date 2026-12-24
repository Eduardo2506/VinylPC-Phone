package com.mochyy.mochymusic.core.updater

import android.content.Context
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import com.mochyy.mochymusic.ui.screens.update.maybeNotifyUpdate
import java.util.concurrent.TimeUnit

class UpdateCheckWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        if (!getAutoUpdateCheckSetting(applicationContext)) return Result.success()
        val looked = getLatestRelease(updateChannel(applicationContext), force = true)
        if (looked.isFailure) return if (runAttemptCount < Tries) Result.retry() else Result.success()
        val release = looked.getOrNull()?.takeIf { isNewerThanInstalled(it.version) }
        saveUpdateAvailableState(applicationContext, release != null)
        if (release != null && getUpdateNotificationsSetting(applicationContext)) maybeNotifyUpdate(applicationContext, release)
        return Result.success()
    }

    companion object {
        private const val WorkName = "update_check"
        private const val EveryHours = 8L
        private const val Tries = 3

        fun schedule(context: Context) {
            val request = PeriodicWorkRequestBuilder<UpdateCheckWorker>(EveryHours, TimeUnit.HOURS)
                .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
                .setInitialDelay(EveryHours, TimeUnit.HOURS)
                .build()
            WorkManager.getInstance(context).enqueueUniquePeriodicWork(WorkName, ExistingPeriodicWorkPolicy.KEEP, request)
        }
    }
}
