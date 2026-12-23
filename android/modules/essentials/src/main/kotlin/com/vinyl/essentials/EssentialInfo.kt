package com.vinyl.essentials

import com.mochyy.mochymusic.module.ExtendedMetadataModule
import com.mochyy.mochymusic.module.ModuleHost
import com.mochyy.mochymusic.module.ModuleInfo
import com.mochyy.mochymusic.module.TrackMetadata
import com.mochyy.mochymusic.module.TrackQuery
import com.mochyy.mochymusic.module.catalog.SongDetailBundle
import com.mochyy.mochymusic.module.catalog.SongSourceDetail
import com.vinyl.essentials.canvas.AppleMusicArtistBackgroundProvider
import com.vinyl.essentials.genius.Genius
import com.vinyl.essentials.wikipedia.Wikipedia
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope

class EssentialInfo : ExtendedMetadataModule {

    override val info = ModuleInfo(
        id = Id,
        name = "Song & Album Info Pack",
        version = EssentialsVersion,
        description = "Credits, genres and stories from Genius and Wikipedia, and album notes from Apple Music",
    )

    override fun attach(host: ModuleHost) = Unit

    override suspend fun songDetailBundle(track: TrackQuery): SongDetailBundle = coroutineScope {
        val artist = track.artists.joinToString(", ")
        val genius = async { genius(track.title, artist) }
        val wikipedia = async { wikipedia(track.title, artist) }
        SongDetailBundle(listOfNotNull(genius.await(), wikipedia.await()))
    }

    override suspend fun metadata(track: TrackQuery): TrackMetadata? {
        val sources = songDetailBundle(track).sources
        if (sources.isEmpty()) return null
        fun <T> first(pick: (SongSourceDetail) -> T?): T? = sources.firstNotNullOfOrNull(pick)
        fun all(pick: (SongSourceDetail) -> List<String>): List<String> = first { pick(it).ifEmpty { null } }.orEmpty()
        return TrackMetadata(
            album = first { it.album },
            releaseDate = first { it.releaseDate },
            genres = all { it.genres },
            writers = all { it.writers },
            producers = all { it.producers },
            label = first { it.label },
            about = first { it.about },
        )
    }

    override suspend fun albumAbout(albumTitle: String, artistName: String?): String? =
        AppleMusicArtistBackgroundProvider.getAlbumNotes(albumTitle, artistName.orEmpty())

    override suspend fun artistGenre(artistName: String): String? {
        val wanted = plainName(artistName)
        if (wanted.isEmpty()) return null
        return EssentialHttp.json("https://itunes.apple.com/search?media=music&entity=musicArtist&limit=5&term=${EssentialHttp.encode(artistName)}")
            ?.rows("results").orEmpty()
            .firstOrNull { plainName(it.text("artistName").orEmpty()) == wanted }
            ?.text("primaryGenreName")
    }

    private suspend fun genius(title: String, artist: String): SongSourceDetail? = Genius.song(title, artist)?.let { song ->
        SongSourceDetail(
            sourceId = "genius",
            sourceName = "Genius",
            album = song.album,
            releaseDate = song.releaseDate,
            genres = song.genres,
            writers = song.writers,
            producers = song.producers,
            about = song.about,
            sourceUrl = song.pageUrl,
            spotifyId = song.spotifyId,
            appleMusicId = song.appleMusicId,
            artistImageUrl = song.artistImageUrl,
        )
    }

    private suspend fun wikipedia(title: String, artist: String): SongSourceDetail? = Wikipedia.song(title, artist)?.let { song ->
        SongSourceDetail(
            sourceId = "wikipedia",
            sourceName = "Wikipedia",
            releaseDate = song.releaseDate,
            genres = song.genres,
            writers = song.writers,
            producers = song.producers,
            label = song.label,
            about = song.about,
            sourceUrl = song.articleUrl,
        )
    }

    companion object {
        const val Id = "vinyl-info"
    }
}
