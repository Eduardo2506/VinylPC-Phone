package com.vinyl.essentials

import com.mochyy.mochymusic.module.CanvasModule
import com.mochyy.mochymusic.module.ModuleHost
import com.mochyy.mochymusic.module.ModuleInfo
import com.mochyy.mochymusic.module.TrackQuery
import com.mochyy.mochymusic.module.catalog.ArtistEditorial
import com.mochyy.mochymusic.module.catalog.ArtistLatestRelease
import com.mochyy.mochymusic.module.catalog.CanvasArtwork
import com.vinyl.essentials.applecanvas.AppleMusicCanvasProvider
import com.vinyl.essentials.canvas.AppleMusicArtistBackgroundProvider

class EssentialCanvas : CanvasModule {

    override val info = ModuleInfo(
        id = Id,
        name = "Animated Canvas & Backgrounds",
        version = EssentialsVersion,
        description = "Animated album covers and artist pages from Apple Music",
    )

    override fun attach(host: ModuleHost) = Unit

    override suspend fun canvasForTrack(
        track: TrackQuery,
        preferredOrder: List<String>,
        allowSpotify: Boolean,
        storefront: String,
    ): CanvasArtwork? {
        val artist = track.artists.firstOrNull().orEmpty()
        if (track.title.isBlank() || artist.isBlank()) return null
        val seconds = track.durationMs?.div(1000)?.toInt()
        if (preferredOrder.isNotEmpty() && Apple !in preferredOrder) return null
        return AppleMusicCanvasProvider.getBySongArtist(track.title, artist, track.album, storefront, seconds)
            ?.takeIf { !it.preferredAnimationUrl.isNullOrBlank() }
            ?.let { CanvasArtwork(it.name, it.artist, it.albumId, it.albumName, it.static, it.animated, it.videoUrl) }
    }

    override suspend fun artistEditorial(artistName: String): ArtistEditorial? =
        AppleMusicArtistBackgroundProvider.getArtistEditorial(artistName)?.let { artist ->
            ArtistEditorial(
                artistName = artist.name,
                motionSquareUrl = artist.motionSquareUrl,
                motionVideoUrl = artist.motionVideoUrl,
                previewFrameUrl = artist.previewFrameUrl,
                bannerUrl = artist.bannerUrl,
                logoUrl = artist.logoUrl,
                logoAspect = artist.logoAspect,
                bio = artist.bio,
                latestRelease = artist.latestRelease?.let {
                    ArtistLatestRelease(it.name, it.releaseDate, it.isSingle, it.trackCount, it.artworkUrl)
                },
            )
        }

    companion object {
        const val Id = "vinyl-canvas"
        private const val Apple = "apple_music"
    }
}
