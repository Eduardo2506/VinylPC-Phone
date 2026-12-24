package com.mochyy.mochymusic.core.updater

internal object ReleaseFeed {
    const val TagStart = "android-"
    const val LastBeforePhone = "v1.1.1"

    data class Entry(val tag: String, val title: String, val notes: String, val publishedAt: String) {
        fun apkName(arch: String): String = "Vinyl-${tag.removePrefix(TagStart)}-${if (arch == "armeabi") arch else "arm64"}.apk"
    }

    private val Tag = Regex("""/releases/tag/([A-Za-z0-9._-]+)"""")
    private val Title = Regex("""<title>(.*?)</title>""", RegexOption.DOT_MATCHES_ALL)
    private val Content = Regex("""<content[^>]*>(.*?)</content>""", RegexOption.DOT_MATCHES_ALL)
    private val Updated = Regex("""<updated>(.*?)</updated>""")
    private val Markup = Regex("""<[^>]*>""")

    fun read(feed: String): List<Entry> = feed.split("<entry>").drop(1).mapNotNull { entry ->
        val tag = Tag.find(entry)?.groupValues?.get(1)?.takeIf { it.startsWith(TagStart) } ?: return@mapNotNull null
        Entry(
            tag = tag,
            title = plain(Title.find(entry)?.groupValues?.get(1).orEmpty()).ifBlank { tag },
            notes = plain(plain(Content.find(entry)?.groupValues?.get(1).orEmpty()).replace("<li>", "- ").replace(Markup, "")).lines()
                .map(String::trim).filter(String::isNotEmpty).joinToString("\n"),
            publishedAt = Updated.find(entry)?.groupValues?.get(1).orEmpty(),
        )
    }

    private fun plain(text: String): String = text
        .replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&").trim()
}
