package com.mochyy.mochymusic.modules.youtube

import com.mochyy.mochymusic.module.catalog.AlbumItem
import com.mochyy.mochymusic.module.catalog.AlbumPage
import com.mochyy.mochymusic.module.catalog.ArtistItem
import com.mochyy.mochymusic.module.catalog.ArtistItemsContinuationPage
import com.mochyy.mochymusic.module.catalog.ArtistItemsPage
import com.mochyy.mochymusic.module.catalog.ArtistPage
import com.mochyy.mochymusic.module.catalog.ArtistSection
import com.mochyy.mochymusic.module.catalog.BrowseEndpoint
import com.mochyy.mochymusic.module.catalog.BrowseResult
import com.mochyy.mochymusic.module.catalog.CatalogAlbumRef
import com.mochyy.mochymusic.module.catalog.CatalogArtistRef
import com.mochyy.mochymusic.module.catalog.CatalogItem
import com.mochyy.mochymusic.module.catalog.ChartsPage
import com.mochyy.mochymusic.module.catalog.HomePage
import com.mochyy.mochymusic.module.catalog.MoodAndGenres
import com.mochyy.mochymusic.module.catalog.NextResult
import com.mochyy.mochymusic.module.catalog.PlaylistItem
import com.mochyy.mochymusic.module.catalog.PlaylistPage
import com.mochyy.mochymusic.module.catalog.SearchSummary
import com.mochyy.mochymusic.module.catalog.SearchSummaryPage
import com.mochyy.mochymusic.module.catalog.SongItem
import com.mochyy.mochymusic.module.catalog.TextRun
import com.mochyy.mochymusic.module.catalog.WatchEndpoint
import com.music.innertube.models.BrowseEndpoint.BrowseEndpointContextSupportedConfigs
import com.music.innertube.models.BrowseEndpoint.BrowseEndpointContextSupportedConfigs.BrowseEndpointContextMusicConfig
import com.music.innertube.models.WatchEndpoint.WatchEndpointMusicSupportedConfigs
import com.music.innertube.models.WatchEndpoint.WatchEndpointMusicSupportedConfigs.WatchEndpointMusicConfig
import com.music.innertube.models.AlbumItem as YtAlbum
import com.music.innertube.models.Artist as YtArtistRef
import com.music.innertube.models.ArtistItem as YtArtist
import com.music.innertube.models.BrowseEndpoint as YtBrowse
import com.music.innertube.models.PlaylistItem as YtPlaylist
import com.music.innertube.models.Run as YtRun
import com.music.innertube.models.SongItem as YtSong
import com.music.innertube.models.WatchEndpoint as YtWatch
import com.music.innertube.models.YTItem
import com.music.innertube.pages.AlbumPage as YtAlbumPage
import com.music.innertube.pages.ArtistItemsContinuationPage as YtArtistItemsMore
import com.music.innertube.pages.ArtistItemsPage as YtArtistItems
import com.music.innertube.pages.ArtistPage as YtArtistPage
import com.music.innertube.pages.BrowseResult as YtBrowseResult
import com.music.innertube.pages.ChartsPage as YtCharts
import com.music.innertube.pages.HomePage as YtHome
import com.music.innertube.pages.MoodAndGenres as YtMoods
import com.music.innertube.pages.NextResult as YtNext
import com.music.innertube.pages.PlaylistPage as YtPlaylistPage
import com.music.innertube.pages.SearchSummaryPage as YtSummary

internal fun YtWatch.toCatalog() = WatchEndpoint(
    videoId = videoId,
    playlistId = playlistId,
    playlistSetVideoId = playlistSetVideoId,
    params = params,
    index = index,
    musicVideoType = watchEndpointMusicSupportedConfigs?.watchEndpointMusicConfig?.musicVideoType,
)

internal fun WatchEndpoint.toYouTube() = YtWatch(
    videoId = videoId,
    playlistId = playlistId,
    playlistSetVideoId = playlistSetVideoId,
    params = params,
    index = index,
    watchEndpointMusicSupportedConfigs = musicVideoType?.let { WatchEndpointMusicSupportedConfigs(WatchEndpointMusicConfig(it)) },
)

internal fun YtBrowse.toCatalog() = BrowseEndpoint(
    browseId = browseId,
    params = params,
    pageType = browseEndpointContextSupportedConfigs?.browseEndpointContextMusicConfig?.pageType,
)

internal fun BrowseEndpoint.toYouTube() = YtBrowse(
    browseId = browseId,
    params = params,
    browseEndpointContextSupportedConfigs = pageType?.let { BrowseEndpointContextSupportedConfigs(BrowseEndpointContextMusicConfig(it)) },
)

private fun YtArtistRef.toCatalog() = CatalogArtistRef(name = name, id = id)

internal fun YtSong.toCatalog() = SongItem(
    id = id,
    title = title,
    artists = artists.map { it.toCatalog() },
    album = album?.let { CatalogAlbumRef(name = it.name, id = it.id) },
    duration = duration,
    musicVideoType = musicVideoType,
    chartPosition = chartPosition,
    chartChange = chartChange,
    thumbnail = thumbnail,
    explicit = explicit,
    endpoint = endpoint?.toCatalog(),
    setVideoId = setVideoId,
    libraryAddToken = libraryAddToken,
    libraryRemoveToken = libraryRemoveToken,
    historyRemoveToken = historyRemoveToken,
    externalShareUrl = shareLink,
)

internal fun YtAlbum.toCatalog() = AlbumItem(
    browseId = browseId,
    playlistId = playlistId,
    id = id,
    title = title,
    artists = artists?.map { it.toCatalog() },
    year = year,
    thumbnail = thumbnail,
    explicit = explicit,
    description = description,
    externalShareUrl = shareLink,
)

internal fun YtPlaylist.toCatalog() = PlaylistItem(
    id = id,
    title = title,
    author = author?.toCatalog(),
    songCountText = songCountText,
    thumbnail = thumbnail,
    playEndpoint = playEndpoint?.toCatalog(),
    shuffleEndpoint = shuffleEndpoint?.toCatalog(),
    radioEndpoint = radioEndpoint?.toCatalog(),
    isEditable = isEditable,
    externalShareUrl = shareLink,
)

internal fun YtArtist.toCatalog() = ArtistItem(
    id = id,
    title = title,
    thumbnail = thumbnail,
    channelId = channelId,
    playEndpoint = playEndpoint?.toCatalog(),
    shuffleEndpoint = shuffleEndpoint?.toCatalog(),
    radioEndpoint = radioEndpoint?.toCatalog(),
    externalShareUrl = shareLink,
)

internal fun YTItem.toCatalogItem(): CatalogItem = when (this) {
    is YtSong -> toCatalog()
    is YtAlbum -> toCatalog()
    is YtPlaylist -> toCatalog()
    is YtArtist -> toCatalog()
}

internal fun List<YTItem>.toCatalogItems(): List<CatalogItem> = map { it.toCatalogItem() }

private fun List<YtRun>.toCatalogRuns() = map { run ->
    TextRun(text = run.text, url = run.navigationEndpoint?.urlEndpoint?.url)
}

internal fun YtSummary.toCatalog() = SearchSummaryPage(
    summaries = summaries.map { SearchSummary(title = it.title, items = it.items.toCatalogItems()) },
)

internal fun YtMoods.Item.toCatalog() = MoodAndGenres.Item(title = title, stripeColor = stripeColor, endpoint = endpoint.toCatalog())

internal fun YtMoods.toCatalog() = MoodAndGenres(title = title, items = items.map { it.toCatalog() })

internal fun YtHome.toCatalog() = HomePage(
    chips = chips?.map { HomePage.Chip(title = it.title, endpoint = it.endpoint?.toCatalog(), deselectEndPoint = it.deselectEndPoint?.toCatalog()) },
    sections = sections.map {
        HomePage.Section(
            title = it.title,
            label = it.label,
            thumbnail = it.thumbnail,
            endpoint = it.endpoint?.toCatalog(),
            items = it.items.toCatalogItems(),
            isSpeedDial = it.isSpeedDial,
        )
    },
    continuation = continuation,
)

internal fun YtBrowseResult.toCatalog() = BrowseResult(
    title = title,
    items = items.map { BrowseResult.Item(title = it.title, items = it.items.toCatalogItems()) },
)

internal fun YtCharts.toCatalog() = ChartsPage(
    sections = sections.map {
        ChartsPage.ChartSection(
            title = it.title,
            items = it.items.toCatalogItems(),
            chartType = ChartsPage.ChartType.valueOf(it.chartType.name),
        )
    },
    continuation = continuation,
)

internal fun YtArtistPage.toCatalog() = ArtistPage(
    artist = artist.toCatalog(),
    sections = sections.map { ArtistSection(title = it.title, items = it.items.toCatalogItems(), moreEndpoint = it.moreEndpoint?.toCatalog()) },
    description = description,
    subscriberCountText = subscriberCountText,
    monthlyListenerCount = monthlyListenerCount,
    descriptionRuns = descriptionRuns?.toCatalogRuns(),
    subscribed = subscribed,
)

internal fun YtArtistItems.toCatalog() = ArtistItemsPage(title = title, items = items.toCatalogItems(), continuation = continuation)

internal fun YtArtistItemsMore.toCatalog() = ArtistItemsContinuationPage(items = items.toCatalogItems(), continuation = continuation)

internal fun YtAlbumPage.toCatalog() = AlbumPage(
    album = album.toCatalog(),
    songs = songs.map { it.toCatalog() },
    otherVersions = otherVersions.map { it.toCatalog() },
    releasesForYou = releasesForYou.map { it.toCatalog() },
    description = description,
    descriptionRuns = descriptionRuns?.toCatalogRuns(),
)

internal fun YtPlaylistPage.toCatalog() = PlaylistPage(
    playlist = playlist.toCatalog(),
    songs = songs.map { it.toCatalog() },
    songsContinuation = songsContinuation,
    continuation = continuation,
    related = related?.toCatalogItems(),
)

internal fun YtNext.toCatalog() = NextResult(
    title = title,
    items = items.map { it.toCatalog() },
    currentIndex = currentIndex,
    lyricsEndpoint = lyricsEndpoint?.toCatalog(),
    relatedEndpoint = relatedEndpoint?.toCatalog(),
    continuation = continuation,
    endpoint = endpoint.toCatalog(),
)
