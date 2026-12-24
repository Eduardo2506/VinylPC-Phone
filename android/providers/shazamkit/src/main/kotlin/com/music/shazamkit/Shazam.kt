package com.music.shazamkit

import com.music.shazamkit.models.RecognitionResult
import com.music.shazamkit.models.ShazamRequestJson
import com.music.shazamkit.models.ShazamResponseJson
import io.ktor.client.HttpClient
import io.ktor.client.call.body
import io.ktor.client.engine.okhttp.OkHttp
import io.ktor.client.plugins.HttpTimeout
import io.ktor.client.plugins.contentnegotiation.ContentNegotiation
import io.ktor.client.request.header
import io.ktor.client.request.parameter
import io.ktor.client.request.post
import io.ktor.client.request.setBody
import io.ktor.http.ContentType
import io.ktor.http.contentType
import io.ktor.http.isSuccess
import io.ktor.serialization.kotlinx.json.json
import kotlinx.coroutines.CancellationException
import kotlinx.serialization.json.Json
import java.util.UUID

object Shazam {
    private const val Agent = "Dalvik/2.1.0 (Linux; U; Android 13)"
    private const val LongestWaitMs = 12_000L

    private val client by lazy {
        HttpClient(OkHttp) {
            install(ContentNegotiation) {
                json(
                    Json {
                        isLenient = true
                        ignoreUnknownKeys = true
                        coerceInputValues = true
                        encodeDefaults = true
                    },
                )
            }
            install(HttpTimeout) {
                requestTimeoutMillis = LongestWaitMs
                connectTimeoutMillis = LongestWaitMs
                socketTimeoutMillis = LongestWaitMs
            }
            expectSuccess = false
        }
    }

    suspend fun recognize(signature: String, sampleDurationMs: Long): Result<RecognitionResult?> =
        try {
            Result.success(ask(signature, sampleDurationMs))
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Result.failure(e)
        }

    private suspend fun ask(signature: String, sampleDurationMs: Long): RecognitionResult? {
        val now = System.currentTimeMillis()
        val request = ShazamRequestJson(
            geolocation = ShazamRequestJson.Geolocation(altitude = 0.0, latitude = 0.0, longitude = 0.0),
            signature = ShazamRequestJson.Signature(samplems = sampleDurationMs, timestamp = now, uri = signature),
            timestamp = now,
            timezone = "Etc/UTC",
        )
        val one = UUID.randomUUID().toString().uppercase()
        val two = UUID.randomUUID().toString()
        val response = client.post("https://amp.shazam.com/discovery/v5/en/US/android/-/tag/$one/$two") {
            parameter("sync", "true")
            parameter("webv3", "true")
            parameter("sampling", "true")
            parameter("connected", "")
            parameter("shazamapiversion", "v3")
            parameter("sharehub", "true")
            parameter("video", "v3")
            header("User-Agent", Agent)
            header("Content-Language", "en_US")
            contentType(ContentType.Application.Json)
            setBody(request)
        }
        val code = response.status.value
        if (code == 404 || code == 204) return null
        if (!response.status.isSuccess()) error("answered $code")
        return response.body<ShazamResponseJson>().toRecognitionResult()
    }

    private fun ShazamResponseJson.toRecognitionResult(): RecognitionResult? {
        val track = this.track ?: return null
        val title = track.title?.takeIf { it.isNotBlank() } ?: return null
        val facts = track.sections?.find { it?.type == "SONG" }?.metadata
        fun fact(name: String) = facts?.find { it?.title == name }?.text
        val apple = track.hub?.options?.firstOrNull { it?.providername?.contains("apple", ignoreCase = true) == true }
        val spotify = track.hub?.providers?.find { it?.caption?.contains("spotify", ignoreCase = true) == true }
        return RecognitionResult(
            trackId = track.key ?: tagid.orEmpty(),
            title = title,
            artist = track.subtitle.orEmpty(),
            album = fact("Album"),
            coverArtUrl = track.images?.coverart,
            coverArtHqUrl = track.images?.coverarthq,
            genre = track.genres?.primary,
            releaseDate = fact("Released"),
            label = fact("Label"),
            lyrics = track.sections?.find { it?.type == "LYRICS" }?.text,
            shazamUrl = track.url,
            appleMusicUrl = apple?.actions?.firstOrNull()?.uri,
            spotifyUrl = spotify?.actions?.firstOrNull()?.uri,
            isrc = track.isrc,
        )
    }
}
