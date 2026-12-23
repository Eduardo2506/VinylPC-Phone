package com.mochyy.mochymusic.modules.youtube

import com.mochyy.mochymusic.module.catalog.BackendAudioStream
import com.mochyy.mochymusic.module.catalog.BackendVideoFormat
import com.mochyy.mochymusic.module.catalog.BackendVideoStreams
import com.mochyy.mochymusic.module.catalog.StreamTrackingInfo
import com.mochyy.mochymusic.module.catalog.WatchEndpoint
import com.music.innertube.YouTube
import com.music.innertube.models.YouTubeClient
import com.music.innertube.models.response.PlayerResponse
import com.music.innertube.models.response.PlayerResponse.StreamingData.Format
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit

internal object YouTubeStreams {
    private val clients = listOf(YouTubeClient.VISIONOS, YouTubeClient.IPADOS)
    private const val SessionAttempts = 3
    private val stale = ConcurrentHashMap.newKeySet<String>()
    private val cache = ConcurrentHashMap<String, Pair<Long, BackendAudioStream>>()

    private val probe by lazy {
        OkHttpClient.Builder()
            .proxy(YouTube.proxy)
            .connectTimeout(10, TimeUnit.SECONDS)
            .readTimeout(10, TimeUnit.SECONDS)
            .build()
    }

    fun forget(videoId: String) {
        stale += videoId
        cache.keys.removeAll { it.startsWith("$videoId|") }
    }

    fun clear() = cache.clear()

    suspend fun audio(videoId: String, playlistId: String?, quality: String, preferMp4: Boolean): BackendAudioStream {
        val key = "$videoId|$quality|$preferMp4"
        val now = System.currentTimeMillis()
        if (!stale.remove(videoId)) {
            cache[key]?.takeIf { it.first > now }?.let { return it.second }
        }
        val reasons = mutableListOf<String>()
        for (client in clients) {
            val attempts = if (client.ownVisitorId) SessionAttempts else 1
            for (attempt in 1..attempts) {
                val response = ask(client, videoId, playlistId, reasons) ?: break
                val format = pick(response, quality, preferMp4)
                if (format == null) {
                    reasons += "${client.clientName}: no playable stream found"
                    break
                }
                if (servesWholeSong(format, client)) {
                    val stream = describe(response, format, client)
                    if (cache.size > 48) cache.clear()
                    cache[key] = (now + (stream.expiresInSeconds - 300L).coerceAtLeast(60L) * 1000L) to stream
                    return stream
                }
                if (attempt == attempts || YouTube.refreshVisitorData(client).isFailure) {
                    reasons += "${client.clientName}: only serves the start of the song"
                    break
                }
            }
        }
        throw IOException(reasons.firstOrNull() ?: "Couldn't play this song.")
    }

    suspend fun video(videoId: String): BackendVideoStreams? {
        for (client in clients) {
            val data = ask(client, videoId, null, mutableListOf())?.streamingData ?: continue
            val formats = data.adaptiveFormats.filter { !it.isAudio && it.url != null }.map { it.toVideo() }
            if (formats.isEmpty()) continue
            return BackendVideoStreams(
                videoId = videoId,
                formats = formats,
                audioFormat = data.adaptiveFormats.filter { it.isAudio && it.isOriginal && it.url != null }.maxByOrNull { it.bitrate }?.toVideo(),
                headers = mapOf("User-Agent" to client.userAgent),
                clientName = client.clientName,
                expiresInSeconds = data.expiresInSeconds,
            )
        }
        return null
    }

    private suspend fun ask(client: YouTubeClient, videoId: String, playlistId: String?, reasons: MutableList<String>): PlayerResponse? {
        repeat(2) { attempt ->
            val response = YouTube.player(videoId, playlistId, client).getOrElse { error ->
                if (error is CancellationException) throw error
                reasons += "${client.clientName}: ${error.message}"
                return null
            }
            val status = response.playabilityStatus
            if (status.status == "OK") return response
            val reason = status.reason ?: status.status
            val botCheck = status.status == "LOGIN_REQUIRED" || reason.contains("not a bot", ignoreCase = true)
            if (attempt == 0 && botCheck && client.ownVisitorId) {
                YouTube.refreshVisitorData(client)
            } else {
                reasons += reason
                return null
            }
        }
        return null
    }

    private fun pick(response: PlayerResponse, quality: String, preferMp4: Boolean): Format? {
        val audio = response.streamingData?.adaptiveFormats.orEmpty().filter { it.isAudio && it.isOriginal && it.url != null }
        val fitting = audio.filter { it.mimeType.startsWith("audio/mp4") }.takeIf { preferMp4 && it.isNotEmpty() } ?: audio
        return if (quality.contains("LOW")) fitting.minByOrNull { it.bitrate } else fitting.maxByOrNull { it.bitrate }
    }

    private suspend fun servesWholeSong(format: Format, client: YouTubeClient): Boolean = withContext(Dispatchers.IO) {
        val url = format.url ?: return@withContext false
        val size = format.contentLength ?: return@withContext true
        val request = Request.Builder().url(url).header("User-Agent", client.userAgent).header("Range", "bytes=${(size - 2).coerceAtLeast(0)}-${size - 1}").build()
        runCatching { probe.newCall(request).execute().use { it.isSuccessful } }.getOrDefault(true)
    }

    private fun describe(response: PlayerResponse, format: Format, client: YouTubeClient): BackendAudioStream {
        val details = response.videoDetails
        val type = details?.musicVideoType
        return BackendAudioStream(
            streamUrl = format.url.orEmpty(),
            itag = format.itag,
            mimeType = format.mimeType,
            bitrate = format.bitrate,
            sampleRate = format.audioSampleRate,
            contentLength = format.contentLength,
            loudnessDb = format.loudnessDb ?: response.playerConfig?.audioConfig?.loudnessDb,
            perceptualLoudnessDb = response.playerConfig?.audioConfig?.perceptualLoudnessDb,
            durationSec = details?.lengthSeconds?.toIntOrNull(),
            expiresInSeconds = response.streamingData?.expiresInSeconds ?: 21600,
            clientName = client.clientName,
            headers = mapOf("User-Agent" to client.userAgent),
            fromMusicVideo = type != null && type != WatchEndpoint.MUSIC_VIDEO_TYPE_ATV,
            tracking = response.playbackTracking?.toCatalog(),
            title = details?.title,
            author = details?.author,
            thumbnailUrl = details?.thumbnail?.thumbnails?.lastOrNull()?.url,
        )
    }

    private fun Format.toVideo() = BackendVideoFormat(
        url = url.orEmpty(),
        itag = itag,
        mimeType = mimeType,
        width = width ?: 0,
        height = height ?: 0,
        fps = fps,
        bitrate = bitrate,
        contentLength = contentLength,
        initRangeStart = initRange?.start?.toLongOrNull(),
        initRangeEnd = initRange?.end?.toLongOrNull(),
        indexRangeStart = indexRange?.start?.toLongOrNull(),
        indexRangeEnd = indexRange?.end?.toLongOrNull(),
        durationMs = approxDurationMs?.toLongOrNull(),
        isAudioOnly = isAudio,
    )
}

internal fun PlayerResponse.PlaybackTracking.toCatalog() = StreamTrackingInfo(
    playbackUrl = videostatsPlaybackUrl?.baseUrl,
    watchtimeUrl = videostatsWatchtimeUrl?.baseUrl,
    atrUrl = atrUrl?.baseUrl,
)
