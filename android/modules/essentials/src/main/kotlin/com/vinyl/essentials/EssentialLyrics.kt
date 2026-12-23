package com.vinyl.essentials

import com.mochyy.mochymusic.module.ModuleHost
import com.mochyy.mochymusic.module.ModuleInfo
import com.mochyy.mochymusic.module.MultiLyricsModule
import com.mochyy.mochymusic.module.TrackQuery
import com.mochyy.mochymusic.module.catalog.LyricsProviderDescriptor
import com.vinyl.essentials.betterlyrics.BetterLyrics
import com.vinyl.essentials.betterlyrics.TTMLParser
import com.vinyl.essentials.directlyrics.Deezer
import com.vinyl.essentials.directlyrics.LrcRed
import com.vinyl.essentials.directlyrics.NetEase
import com.vinyl.essentials.directlyrics.QQMusic
import com.vinyl.essentials.directlyrics.Unison
import com.vinyl.essentials.directlyrics.models.UnisonLyrics
import com.vinyl.essentials.kugou.KuGou
import com.vinyl.essentials.lrclib.LrcLib
import com.vinyl.essentials.youlyplus.YouLyPlus
import kotlinx.coroutines.CancellationException

class EssentialLyrics : MultiLyricsModule {

    override val info = ModuleInfo(
        id = Id,
        name = "Lyrics Pack (9 sources)",
        version = EssentialsVersion,
        description = "YouLyPlus, lrc.red, LRCLIB, Unison, Better Lyrics, Deezer, NetEase, QQ Music and KuGou",
    )

    override val lyricsProviders = listOf(
        LyricsProviderDescriptor("BetterLyrics", "Better Lyrics", 4, projectName = "Better Lyrics", projectUrl = "https://github.com/better-lyrics/better-lyrics"),
        LyricsProviderDescriptor("Unison", "Unison", 5, projectName = "Unison", projectUrl = Unison.RepoUrl, websiteUrl = Unison.BaseUrl),
        LyricsProviderDescriptor("YouLyPlus", "YouLyPlus", 0, projectName = "LyricsPlus", projectUrl = "https://github.com/ibratabian17/LyricsPlus"),
        LyricsProviderDescriptor("LrcRed", "lrc.red", 1, websiteUrl = LrcRed.BaseUrl),
        LyricsProviderDescriptor("LrcLib", "LRCLIB", 2, projectName = "LRCLIB", projectUrl = "https://github.com/tranxuanthang/lrclib"),
        LyricsProviderDescriptor("Deezer", "Deezer", 3),
        LyricsProviderDescriptor("NetEase", "NetEase", 6),
        LyricsProviderDescriptor("QQMusic", "QQ Music", 7),
        LyricsProviderDescriptor("Kugou", "KuGou", 8),
    )

    override fun attach(host: ModuleHost) = Unit

    override suspend fun lyricsFrom(providerId: String, track: TrackQuery): String? {
        val title = track.title
        val artist = track.artists.joinToString(", ")
        val album = track.album
        val seconds = track.durationMs?.div(1000)?.toInt() ?: -1
        val videoId = track.videoId.orEmpty()
        val found = when (providerId) {
            "BetterLyrics" -> BetterLyrics.getLyrics(title, artist, seconds, album)
            "Unison" -> Unison.getLyrics(videoId, title, artist, seconds, album).mapCatching(::unisonText)
            "YouLyPlus" -> YouLyPlus.getLyrics(title, artist, seconds, album, videoId.ifEmpty { null })
            "LrcRed" -> LrcRed.getTtml(title, artist, seconds).mapCatching(::fromTtml)
            "LrcLib" -> LrcLib.getLyrics(title, artist, seconds, album)
            "Deezer" -> Deezer.getLyrics(title, artist, seconds)
            "NetEase" -> NetEase.getLyrics(title, artist, seconds)
            "QQMusic" -> QQMusic.getLyrics(title, artist, seconds)
            "Kugou" -> KuGou.getLyrics(title, artist, seconds, album)
            else -> return null
        }
        (found.exceptionOrNull() as? CancellationException)?.let { throw it }
        return found.getOrNull()?.takeIf { it.isNotBlank() }
    }

    private fun unisonText(result: UnisonLyrics): String {
        val raw = result.lyrics.trim()
        val timed = result.format.equals("ttml", ignoreCase = true) || raw.startsWith("<tt")
        val body = if (timed) fromTtml(raw) else raw
        val videoId = tagValue(result.videoId)
        val name = tagValue(result.submitterName)
        if (videoId.isEmpty() && name.isEmpty()) return body
        return "[unison:$videoId|${tagValue(result.submitterKeyId)}|$name]\n$body"
    }

    private fun fromTtml(ttml: String): String {
        val lines = TTMLParser.parseTTML(ttml)
        check(lines.isNotEmpty())
        return TTMLParser.toLRC(lines)
    }

    private fun tagValue(raw: String?): String = raw.orEmpty().replace(TagBreakers, " ").trim()

    companion object {
        const val Id = "vinyl-lyrics"
        private val TagBreakers = Regex("[|\\]\\r\\n]")
    }
}
