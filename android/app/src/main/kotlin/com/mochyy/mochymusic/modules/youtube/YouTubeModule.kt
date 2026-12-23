package com.mochyy.mochymusic.modules.youtube

import com.mochyy.mochymusic.backend.CatalogBackend
import com.mochyy.mochymusic.module.CatalogModule
import com.mochyy.mochymusic.module.CatalogSessionConfig
import com.mochyy.mochymusic.module.ModuleFeature
import com.mochyy.mochymusic.module.ModuleHost
import com.mochyy.mochymusic.module.ModuleInfo
import com.mochyy.mochymusic.module.catalog.AccountInfo
import com.mochyy.mochymusic.module.catalog.BrowseEndpoint
import com.mochyy.mochymusic.module.catalog.CaptionCue
import com.mochyy.mochymusic.module.catalog.CaptionTrackInfo
import com.mochyy.mochymusic.module.catalog.ExplorePage
import com.mochyy.mochymusic.module.catalog.HistoryPage
import com.mochyy.mochymusic.module.catalog.LibraryContinuationPage
import com.mochyy.mochymusic.module.catalog.LibraryPage
import com.mochyy.mochymusic.module.catalog.MediaInfo
import com.mochyy.mochymusic.module.catalog.PlaylistContinuationPage
import com.mochyy.mochymusic.module.catalog.RelatedPage
import com.mochyy.mochymusic.module.catalog.SearchFilter
import com.mochyy.mochymusic.module.catalog.SearchResult
import com.mochyy.mochymusic.module.catalog.SearchSuggestions
import com.mochyy.mochymusic.module.catalog.StreamTrackingInfo
import com.mochyy.mochymusic.module.catalog.VideoCaptionsInfo
import com.mochyy.mochymusic.module.catalog.WatchEndpoint
import com.music.innertube.VideoCaptions
import com.music.innertube.YouTube
import com.music.innertube.models.IpVersion
import com.music.innertube.models.YouTubeClient
import com.music.innertube.models.YouTubeLocale
import java.util.Collections

class YouTubeModule : CatalogModule {

    override val info = ModuleInfo(
        id = Id,
        name = "YouTube Music",
        version = "1.0",
        description = "Search, home, playlists and playback from YouTube Music",
    )

    override val adds: Set<ModuleFeature> = setOf(ModuleFeature.Catalog)

    private val captionsSeen: MutableMap<String, VideoCaptions> = Collections.synchronizedMap(
        object : LinkedHashMap<String, VideoCaptions>(8, 0.75f, true) {
            override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, VideoCaptions>?) = size > 8
        },
    )

    override fun attach(host: ModuleHost) = Unit

    override fun configureSession(config: CatalogSessionConfig) {
        YouTube.locale = YouTubeLocale(gl = config.locale.gl, hl = config.locale.hl)
        YouTube.cookie = config.cookie
        config.visitorData?.takeIf { it.isNotBlank() }?.let { YouTube.visitorData = it }
        YouTube.dataSyncId = config.dataSyncId
        YouTube.useLoginForBrowse = config.useLoginForBrowse
        YouTube.offline = config.offline
        YouTube.ipVersion = IpVersion.valueOf(config.ipVersion.name)
        if (YouTube.proxy != CatalogBackend.proxy) YouTube.proxy = CatalogBackend.proxy
        if (YouTube.proxyAuth != CatalogBackend.proxyAuth) YouTube.proxyAuth = CatalogBackend.proxyAuth
    }

    override fun currentVisitorData(): String? = YouTube.visitorData

    override suspend fun refreshVisitorData(): String? = YouTube.refreshVisitorData().getOrThrow()

    override fun clearGuestSession() = YouTube.clearGuestSession()

    override suspend fun prewarm() {
        if (YouTube.visitorData.isNullOrBlank()) YouTube.refreshVisitorData()
    }

    override fun trimMemory() = YouTubeStreams.clear()

    override fun forceRefreshStream(itemId: String) = YouTubeStreams.forget(itemId)

    override suspend fun searchSuggestions(query: String): SearchSuggestions {
        val found = YouTube.searchSuggestions(query).getOrThrow()
        return SearchSuggestions(queries = found.queries, recommendedItems = found.recommendedItems.toCatalogItems())
    }

    override suspend fun searchSummary(query: String) = YouTube.searchSummary(query).getOrThrow().toCatalog()

    override suspend fun search(query: String, filter: SearchFilter): SearchResult {
        val found = YouTube.search(query, YouTube.SearchFilter(filter.value)).getOrThrow()
        return SearchResult(items = found.items.toCatalogItems(), continuation = found.continuation)
    }

    override suspend fun searchContinuation(continuation: String): SearchResult {
        val found = YouTube.searchContinuation(continuation).getOrThrow()
        return SearchResult(items = found.items.toCatalogItems(), continuation = found.continuation)
    }

    override suspend fun home(continuation: String?, params: String?) = YouTube.home(continuation, params).getOrThrow().toCatalog()

    override suspend fun explore(): ExplorePage {
        val page = YouTube.explore().getOrThrow()
        return ExplorePage(
            newReleaseAlbums = page.newReleaseAlbums.map { it.toCatalog() },
            moodAndGenres = page.moodAndGenres.map { it.toCatalog() },
        )
    }

    override suspend fun charts(continuation: String?) = YouTube.getChartsPage(continuation).getOrThrow().toCatalog()

    override suspend fun moodAndGenres() = YouTube.moodAndGenres().getOrThrow().map { it.toCatalog() }

    override suspend fun newReleaseAlbums() = YouTube.newReleaseAlbums().getOrThrow().map { it.toCatalog() }

    override suspend fun browse(browseId: String, params: String?) = YouTube.browse(browseId, params).getOrThrow().toCatalog()

    override suspend fun artist(browseId: String) = YouTube.artist(browseId).getOrThrow().toCatalog()

    override suspend fun artistItems(endpoint: BrowseEndpoint) = YouTube.artistItems(endpoint.toYouTube()).getOrThrow().toCatalog()

    override suspend fun artistItemsContinuation(continuation: String) = YouTube.artistItemsContinuation(continuation).getOrThrow().toCatalog()

    override suspend fun album(browseId: String, withSongs: Boolean) = YouTube.album(browseId, withSongs).getOrThrow().toCatalog()

    override suspend fun albumSongs(playlistId: String) = YouTube.albumSongs(playlistId).getOrThrow().map { it.toCatalog() }

    override suspend fun playlist(playlistId: String) = YouTube.playlist(playlistId).getOrThrow().toCatalog()

    override suspend fun playlistContinuation(continuation: String): PlaylistContinuationPage {
        val page = YouTube.playlistContinuation(continuation).getOrThrow()
        return PlaylistContinuationPage(songs = page.songs.map { it.toCatalog() }, continuation = page.continuation)
    }

    override suspend fun mediaInfo(videoId: String): MediaInfo {
        val found = YouTube.getMediaInfo(videoId).getOrThrow()
        return MediaInfo(
            videoId = found.videoId,
            title = found.title,
            author = found.author,
            authorId = found.authorId,
            authorThumbnail = found.authorThumbnail,
            description = found.description,
            uploadDate = found.uploadDate,
            subscribers = found.subscribers,
            viewCount = found.viewCount,
            like = found.like,
            dislike = found.dislike,
        )
    }

    override suspend fun channelId(browseId: String): String? = YouTube.getChannelId(browseId).takeIf { it.isNotBlank() }

    override suspend fun next(endpoint: WatchEndpoint, continuation: String?) = YouTube.next(endpoint.toYouTube(), continuation).getOrThrow().toCatalog()

    override suspend fun related(endpoint: BrowseEndpoint): RelatedPage {
        val page = YouTube.related(endpoint.toYouTube()).getOrThrow()
        return RelatedPage(
            songs = page.songs.map { it.toCatalog() },
            albums = page.albums.map { it.toCatalog() },
            artists = page.artists.map { it.toCatalog() },
            playlists = page.playlists.map { it.toCatalog() },
        )
    }

    override suspend fun queue(videoIds: List<String>?, playlistId: String?) = YouTube.queue(videoIds, playlistId).getOrThrow().map { it.toCatalog() }

    override suspend fun resolveAudioStream(
        videoId: String,
        playlistId: String?,
        quality: String,
        networkMetered: Boolean,
        preferVideo: Boolean,
        preferStudio: Boolean,
        preferMp4: Boolean,
    ) = YouTubeStreams.audio(videoId, playlistId, quality, preferMp4)

    override suspend fun resolveVideoStreams(videoId: String) = YouTubeStreams.video(videoId)

    override suspend fun captions(videoId: String): String? = YouTube.captions(videoId).getOrNull()

    override suspend fun videoCaptions(videoId: String): VideoCaptionsInfo {
        val found = YouTube.videoCaptions(videoId).getOrThrow()
        captionsSeen[videoId] = found
        return VideoCaptionsInfo(
            videoId = found.videoId,
            tracks = found.tracks.map { CaptionTrackInfo(baseUrl = it.baseUrl, languageCode = it.languageCode, isAutoGenerated = it.isAutoGenerated) },
        )
    }

    override suspend fun captionCues(captions: VideoCaptionsInfo, track: CaptionTrackInfo): List<CaptionCue> {
        val source = captionsSeen[captions.videoId] ?: YouTube.videoCaptions(captions.videoId).getOrThrow()
        val wanted = source.tracks.firstOrNull { it.baseUrl == track.baseUrl }
            ?: source.tracks.firstOrNull { it.languageCode == track.languageCode && it.isAutoGenerated == track.isAutoGenerated }
            ?: return emptyList()
        return YouTube.captionCues(source, wanted).getOrThrow().map { CaptionCue(startMs = it.startMs, endMs = it.endMs, text = it.text) }
    }

    override suspend fun transcript(videoId: String): String? = YouTube.transcript(videoId).getOrNull()

    override suspend fun accountInfo(): AccountInfo {
        val found = YouTube.accountInfo().getOrThrow()
        return AccountInfo(name = found.name, email = found.email, channelHandle = found.channelHandle, thumbnailUrl = found.thumbnailUrl, isPremium = found.isPremium)
    }

    override suspend fun musicHistory(hlOverride: String?, maxRequests: Int): HistoryPage {
        val page = YouTube.musicHistory(hlOverride, maxRequests).getOrThrow()
        return HistoryPage(sections = page.sections?.map { section -> HistoryPage.HistorySection(section.title, section.songs.map { it.toCatalog() }) })
    }

    override suspend fun library(browseId: String, tabIndex: Int): LibraryPage {
        val page = YouTube.library(browseId, tabIndex).getOrThrow()
        return LibraryPage(items = page.items.toCatalogItems(), continuation = page.continuation)
    }

    override suspend fun libraryContinuation(continuation: String): LibraryContinuationPage {
        val page = YouTube.libraryContinuation(continuation).getOrThrow()
        return LibraryContinuationPage(items = page.items.toCatalogItems(), continuation = page.continuation)
    }

    override suspend fun likeVideo(videoId: String, like: Boolean) = YouTube.likeVideo(videoId, like).isSuccess

    override suspend fun likePlaylist(playlistId: String, like: Boolean) = YouTube.likePlaylist(playlistId, like).isSuccess

    override suspend fun subscribeChannel(channelId: String, subscribe: Boolean) = YouTube.subscribeChannel(channelId, subscribe).isSuccess

    override suspend fun toggleSongLibrary(songId: String, addToLibrary: Boolean) = YouTube.toggleSongLibrary(songId, addToLibrary).getOrDefault(false)

    override suspend fun feedback(tokens: List<String>) = YouTube.feedback(tokens).getOrDefault(false)

    override suspend fun createPlaylist(title: String): String? = YouTube.createPlaylist(title)

    override suspend fun renamePlaylist(playlistId: String, name: String) = YouTube.renamePlaylist(playlistId, name).isSuccess

    override suspend fun deletePlaylist(playlistId: String) = YouTube.deletePlaylist(playlistId).isSuccess

    override suspend fun addToPlaylist(playlistId: String, videoId: String) = YouTube.addToPlaylist(playlistId, videoId).isSuccess

    override suspend fun addVideosToPlaylist(playlistId: String, videoIds: List<String>) = YouTube.addVideosToPlaylist(playlistId, videoIds).isSuccess

    override suspend fun addVideosToPlaylistWithSetVideoIds(playlistId: String, videoIds: List<String>) =
        YouTube.addVideosToPlaylistWithSetVideoIds(playlistId, videoIds).getOrThrow()

    override suspend fun addPlaylistToPlaylist(playlistId: String, addPlaylistId: String) = YouTube.addPlaylistToPlaylist(playlistId, addPlaylistId).isSuccess

    override suspend fun removeFromPlaylist(playlistId: String, videoId: String, setVideoId: String) =
        YouTube.removeFromPlaylist(playlistId, videoId, setVideoId).isSuccess

    override suspend fun moveSongPlaylist(playlistId: String, setVideoId: String, successorSetVideoId: String?) =
        YouTube.moveSongPlaylist(playlistId, setVideoId, successorSetVideoId).isSuccess

    override suspend fun playbackTracking(videoId: String, playlistId: String?): StreamTrackingInfo? =
        YouTube.player(videoId, playlistId, YouTubeClient.WEB_REMIX).getOrThrow().playbackTracking?.toCatalog()

    override suspend fun registerPlayback(tracking: StreamTrackingInfo, cpn: String): Boolean {
        val url = tracking.playbackUrl ?: return false
        return YouTube.registerPlayback(playbackTracking = url, cpn = cpn).isSuccess
    }

    override suspend fun reportWatchtime(
        tracking: StreamTrackingInfo,
        cpn: String,
        playedSeconds: Double,
        totalSeconds: Double,
        startSeconds: Double,
        isFinal: Boolean,
    ): Boolean {
        val url = tracking.watchtimeUrl ?: return false
        val params = buildMap {
            put("st", startSeconds.toString())
            put("et", playedSeconds.toString())
            put("cmt", playedSeconds.toString())
            put("len", totalSeconds.toString())
            if (isFinal) put("final", "1")
        }
        return YouTube.reportWatchtime(watchtimeTracking = url, cpn = cpn, params = params).isSuccess
    }

    companion object {
        const val Id = "youtube"
    }
}
