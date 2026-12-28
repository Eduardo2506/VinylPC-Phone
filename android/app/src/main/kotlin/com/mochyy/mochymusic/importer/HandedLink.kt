package com.mochyy.mochymusic.importer

import java.util.Base64

data class Handed(val name: String, val ids: List<String>)

object HandedLink {
    const val Label = "Vinyl"
    private const val Page = "https://vinylmusic.vercel.app/lista/"
    private const val LongestLink = 8000
    private const val LongestName = 60
    private const val IdLength = 11
    private val Packed = Regex(
        """(?:(?:vinylmusic\.vercel\.app|VinylPC-Phone)/lista/?(?:index\.html)?#|vinyl://lista/)1\.([A-Za-z0-9_-]*)\.([A-Za-z0-9_-]+)\.(\d+)""",
        RegexOption.IGNORE_CASE,
    )

    fun isOurs(text: String): Boolean =
        text.contains("vinylmusic.vercel.app/lista", ignoreCase = true) ||
            text.contains("VinylPC-Phone/lista", ignoreCase = true) || text.contains("vinyl://lista/", ignoreCase = true)

    fun make(name: String, ids: List<String>): String? {
        if (ids.isEmpty()) return null
        val packed = Base64.getUrlEncoder().withoutPadding().encodeToString(shorten(name).toByteArray())
        return "$Page#1.$packed.${ids.joinToString("")}.${ids.size}".takeIf { it.length <= LongestLink }
    }

    fun read(text: String): Handed? {
        val (packed, ids, count) = Packed.find(text)?.destructured ?: return null
        val name = runCatching { String(Base64.getUrlDecoder().decode(packed)) }.getOrNull() ?: return null
        if (count.toLongOrNull()?.times(IdLength) != ids.length.toLong()) return null
        return Handed(name.trim(), ids.chunked(IdLength))
    }

    fun fileName(name: String): String {
        val plain = shorten(name).map { if (it.isISOControl() || it in "<>:\"/\\|?*") ' ' else it }.joinToString("")
        return plain.trim().trimEnd('.').trim().ifEmpty { "Vinyl" } + ".vinyl"
    }

    private fun shorten(name: String): String {
        val trimmed = name.trim()
        if (trimmed.codePointCount(0, trimmed.length) <= LongestName) return trimmed
        return trimmed.substring(0, trimmed.offsetByCodePoints(0, LongestName))
    }
}
