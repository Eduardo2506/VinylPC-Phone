package com.vinyl.essentials

import com.mochyy.mochymusic.module.CoverModule
import com.mochyy.mochymusic.module.ModuleHost
import com.mochyy.mochymusic.module.ModuleInfo
import com.mochyy.mochymusic.module.TrackQuery
import com.mochyy.mochymusic.module.catalog.CoverCandidate
import com.vinyl.essentials.canvas.CanvasMatch
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope

class EssentialCovers : CoverModule {

    override val info = ModuleInfo(
        id = Id,
        name = "Cover & Artist Art Pack",
        version = EssentialsVersion,
        description = "High-resolution covers and artist photos from Apple Music and Deezer",
    )

    override fun attach(host: ModuleHost) = Unit

    override suspend fun searchCovers(track: TrackQuery): List<CoverCandidate> = coroutineScope {
        listOf(async { appleMusic(track) }, async { deezer(track) }).awaitAll().flatten().sortedByDescending { it.score }
    }

    override suspend fun resolveArtistImage(artistName: String, artistId: String?): String? {
        val wanted = plainName(artistName)
        if (wanted.isEmpty()) return null
        return EssentialHttp.json("https://api.deezer.com/search/artist?limit=5&q=${EssentialHttp.encode(artistName)}")
            ?.rows("data").orEmpty()
            .firstOrNull { plainName(it.text("name").orEmpty()) == wanted }
            ?.text("picture_xl")
            ?.takeIf { "/artist//" !in it }
    }

    private suspend fun appleMusic(track: TrackQuery): List<CoverCandidate> =
        EssentialHttp.json("https://itunes.apple.com/search?media=music&entity=song&limit=15&term=${term(track)}")
            ?.rows("results").orEmpty()
            .map { it to score(track, it.text("trackName"), it.text("artistName")) }
            .filter { it.second > 0f }
            .sortedByDescending { it.second }
            .distinctBy { it.first.text("collectionId") }
            .take(PerSource)
            .mapNotNull { (song, score) ->
                song.text("artworkUrl100")?.let { CoverCandidate("Apple Music", it.replace("100x100bb", "${Side}x${Side}bb"), Side, Side, score) }
            }

    private suspend fun deezer(track: TrackQuery): List<CoverCandidate> =
        EssentialHttp.json("https://api.deezer.com/search?limit=15&q=${term(track)}")
            ?.rows("data").orEmpty()
            .map { it to score(track, it.text("title"), it.child("artist")?.text("name")) }
            .filter { it.second > 0f }
            .sortedByDescending { it.second }
            .distinctBy { it.first.child("album")?.text("id") }
            .take(PerSource)
            .mapNotNull { (song, score) ->
                song.child("album")?.text("cover_xl")?.let { CoverCandidate("Deezer", it, 1000, 1000, score) }
            }

    private fun term(track: TrackQuery): String = EssentialHttp.encode("${track.artists.firstOrNull().orEmpty()} ${track.title}".trim())

    private fun score(track: TrackQuery, title: String?, artist: String?): Float {
        val sameSong = CanvasMatch.sameSong(title.orEmpty(), track.title)
        val sameArtist = track.artists.any { CanvasMatch.sameArtist(artist.orEmpty(), it) }
        return when {
            sameSong && sameArtist -> 1f
            sameArtist -> 0.4f
            sameSong -> 0.3f
            else -> 0f
        }
    }

    companion object {
        const val Id = "vinyl-covers"
        private const val PerSource = 3
        private const val Side = 1200
    }
}
