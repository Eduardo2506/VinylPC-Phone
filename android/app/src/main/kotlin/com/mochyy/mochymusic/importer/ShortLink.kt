package com.mochyy.mochymusic.importer

import com.mochyy.mochymusic.utils.AppProxy
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.Request
import java.util.concurrent.TimeUnit

object ShortLink {
    private const val Home = "https://is.gd/"
    private const val Service = "https://is.gd/create.php?format=simple"
    private const val Tries = 2
    private val Homes = listOf(Home, "https://tinyurl.com/")
    private val Code = Regex("[A-Za-z0-9_-]{1,24}")

    private val client by lazy {
        AppProxy.sharedClient.newBuilder().callTimeout(5, TimeUnit.SECONDS).followRedirects(false).build()
    }

    fun find(text: String): String? = Homes.firstNotNullOfOrNull { home ->
        val at = text.indexOf(home.removePrefix("https://"), ignoreCase = true)
        if (at < 0 || (at > 0 && !text[at - 1].let { it.isWhitespace() || it == '/' })) return@firstNotNullOfOrNull null
        Code.find(text, at + home.length - "https://".length)?.let { home + it.value }
    }

    suspend fun make(link: String): String? = withContext(Dispatchers.IO) {
        (1..Tries).firstNotNullOfOrNull {
            runCatching {
                val asked = Service.toHttpUrl().newBuilder().addQueryParameter("url", link).build()
                client.newCall(Request.Builder().url(asked).build()).execute().use { answer ->
                    val made = answer.body?.string()?.trim().orEmpty()
                    made.takeIf { answer.isSuccessful && it.startsWith(Home) && Code.matches(it.removePrefix(Home)) }
                }
            }.getOrNull()
        }
    }

    suspend fun open(short: String): String? = withContext(Dispatchers.IO) {
        var next = short
        repeat(3) {
            val target = runCatching {
                client.newCall(Request.Builder().url(next).build()).execute().use { it.header("Location") }
            }.getOrNull() ?: return@withContext null
            if (HandedLink.isOurs(target)) return@withContext target
            next = target
        }
        null
    }
}
