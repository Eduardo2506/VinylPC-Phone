package com.mochyy.mochymusic.modules.youtube

import com.mochyy.mochymusic.module.HttpRequest
import com.mochyy.mochymusic.module.LyricsModule
import com.mochyy.mochymusic.module.ModuleHost
import com.mochyy.mochymusic.module.ModuleInfo
import com.mochyy.mochymusic.module.TrackQuery
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.net.URLEncoder
import kotlin.math.abs

class LrcLibModule : LyricsModule {

    override val info = ModuleInfo(
        id = Id,
        name = "LRCLIB",
        version = "1.0",
        description = "Synced lyrics from LRCLIB, free and without an account",
    )

    private lateinit var host: ModuleHost

    override fun attach(host: ModuleHost) {
        this.host = host
    }

    override suspend fun lyrics(track: TrackQuery): String? = withContext(Dispatchers.IO) {
        val artist = track.artists.firstOrNull().orEmpty()
        val response = host.http(HttpRequest("$Search?track_name=${encode(track.title)}&artist_name=${encode(artist)}"))
        if (!response.ok) return@withContext null
        val found = JSONArray(response.text)
        val songs = (0 until found.length()).mapNotNull(found::optJSONObject)
        val seconds = track.durationMs?.div(1000.0)
        val fitting = songs.filter { song -> seconds == null || abs(song.optDouble("duration", seconds) - seconds) <= MaxGapSeconds }
        fitting.firstNotNullOfOrNull { it.words("syncedLyrics") } ?: fitting.firstNotNullOfOrNull { it.words("plainLyrics") }
    }

    private fun JSONObject.words(key: String): String? = if (isNull(key)) null else optString(key).takeIf { it.isNotBlank() }

    private fun encode(text: String): String = URLEncoder.encode(text, "UTF-8")

    companion object {
        const val Id = "lrclib"
        private const val Search = "https://lrclib.net/api/search"
        private const val MaxGapSeconds = 4.0
    }
}
