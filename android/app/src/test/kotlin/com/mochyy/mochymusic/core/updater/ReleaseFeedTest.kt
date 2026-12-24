package com.mochyy.mochymusic.core.updater

import org.junit.Assert.assertEquals
import org.junit.Test

class ReleaseFeedTest {
    private fun entry(tag: String, title: String, notes: String) = """
        <entry>
          <id>tag:github.com,2008:Repository/1/$tag</id>
          <updated>2026-12-24T10:00:00Z</updated>
          <link rel="alternate" type="text/html" href="https://github.com/Eduardo2506/VinylPC-Phone/releases/tag/$tag"/>
          <title>$title</title>
          <content type="html">$notes</content>
        </entry>
    """.trimIndent()

    @Test
    fun onlyThePhoneReleasesAreRead() {
        val feed = "<feed><title>Release notes</title>" +
            entry("v1.1.3", "Vinyl 1.1.3 para Windows", "x") +
            entry("android-10.5.0-14", "Vinyl 10.5.0 (14) para Android", "&lt;ul&gt;\n&lt;li&gt;Uno &amp;amp; dos&lt;/li&gt;\n&lt;li&gt;Tres&lt;/li&gt;\n&lt;/ul&gt;") +
            "</feed>"
        val only = ReleaseFeed.read(feed).single()
        assertEquals("android-10.5.0-14", only.tag)
        assertEquals("Vinyl-10.5.0-14-arm64.apk", only.apkName("arm64"))
        assertEquals("Vinyl-10.5.0-14-armeabi.apk", only.apkName("armeabi"))
        assertEquals("- Uno & dos\n- Tres", only.notes)
        assertEquals(14, parseFullVersion("${only.title} ${only.tag}").buildNumber)
        assertEquals("10.5.0", parseFullVersion("${only.title} ${only.tag}").name)
    }
}
