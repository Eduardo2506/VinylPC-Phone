package com.mochyy.mochymusic.importer

import org.junit.Assert.assertEquals
import org.junit.Test

class YouTubeBroughtTest {
    @Test
    fun `each kind keeps its own ids`() {
        val lines = listOf(
            YouTubeBrought.line(YouTubeBrought.Kind.Song, "a"),
            YouTubeBrought.line(YouTubeBrought.Kind.Playlist, "LPone"),
            YouTubeBrought.line(YouTubeBrought.Kind.Song, "b"),
        )
        assertEquals(setOf("a", "b"), YouTubeBrought.idsIn(lines, YouTubeBrought.Kind.Song))
        assertEquals(setOf("LPone"), YouTubeBrought.idsIn(lines, YouTubeBrought.Kind.Playlist))
        assertEquals(emptySet<String>(), YouTubeBrought.idsIn(lines, YouTubeBrought.Kind.Album))
    }
}
