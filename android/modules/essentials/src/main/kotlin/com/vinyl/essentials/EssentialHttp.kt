package com.vinyl.essentials

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import java.net.URLEncoder
import java.text.Normalizer
import java.util.concurrent.TimeUnit

const val EssentialsVersion = "1.0.0"

internal object EssentialHttp {
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }
    private val client by lazy {
        OkHttpClient.Builder()
            .connectTimeout(8, TimeUnit.SECONDS)
            .readTimeout(10, TimeUnit.SECONDS)
            .build()
    }

    suspend fun json(url: String): JsonObject? = withContext(Dispatchers.IO) {
        try {
            client.newCall(Request.Builder().url(url).header("User-Agent", "Vinyl").build()).execute().use { response ->
                if (response.isSuccessful) json.parseToJsonElement(response.body.string()) as? JsonObject else null
            }
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            null
        }
    }

    fun encode(text: String): String = URLEncoder.encode(text, "UTF-8")
}

internal fun JsonObject.child(key: String): JsonObject? = this[key] as? JsonObject

internal fun JsonObject.rows(key: String): List<JsonObject> = (this[key] as? JsonArray).orEmpty().mapNotNull { it as? JsonObject }

internal fun JsonObject.text(key: String): String? = (this[key] as? JsonPrimitive)?.contentOrNull?.trim()?.takeIf { it.isNotEmpty() }

private val Marks = Regex("\\p{M}+")
private val NonWord = Regex("[^\\p{L}\\p{N}]+")

internal fun plainName(text: String): String =
    Normalizer.normalize(text.lowercase(), Normalizer.Form.NFKD).replace(Marks, "").replace(NonWord, "")
