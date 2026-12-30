package com.vinyl.essentials.directlyrics

import java.text.Normalizer
import kotlin.math.abs

internal data class TrackCandidate<T>(
    val titles: List<String>,
    val artists: List<String>,
    val durationSec: Int,
    val ref: T,
)

private const val DurationTolerance = 8
private const val UnsureTolerance = 3
private const val ShortestPart = 3

internal fun <T> List<TrackCandidate<T>>.bestMatch(title: String, artist: String, durationSec: Int): T? =
    asSequence()
        .filter { durationSec <= 0 || abs(it.durationSec - durationSec) <= DurationTolerance }
        .map { it to songScore(it.titles, it.artists, it.durationSec, title, artist, durationSec) }
        .filter { (_, score) -> score > 0 }
        .maxByOrNull { (_, score) -> score }
        ?.first
        ?.ref

internal fun songScore(titles: List<String>, artists: List<String>, foundSec: Int, title: String, artist: String, durationSec: Int): Int {
    val wantedTitle = normalize(title)
    if (wantedTitle.isEmpty()) return 0
    val titleScore = titles.map(::normalize).filter { it.isNotEmpty() }.maxOfOrNull { found ->
        when {
            found == wantedTitle -> 2
            found.contains(wantedTitle) || wantedTitle.contains(found) -> 1
            else -> 0
        }
    } ?: 0
    if (titleScore == 0) return 0
    return when (sameArtist(artist, artists, wantedTitle)) {
        true -> titleScore + 2
        false -> 0
        null -> if (titleScore == 2 && durationSec > 0 && abs(foundSec - durationSec) <= UnsureTolerance) 1 else 0
    }
}

private fun sameArtist(wanted: String, found: List<String>, wantedTitle: String): Boolean? {
    val ours = artistParts(wanted)
    val theirs = found.flatMap(::artistParts)
    if (ours.isEmpty() || theirs.isEmpty()) return null
    val together = theirs.any { their ->
        ours.any { it == their || holds(it, their) || holds(their, it) } || (their != wantedTitle && holds(wantedTitle, their))
    }
    return if (together) true else if (ours.any(::isLatin) == theirs.any(::isLatin)) false else null
}

private fun holds(whole: String, part: String): Boolean =
    (part.length >= ShortestPart || (part.length >= 2 && !isLatin(part))) && whole.contains(part)

private fun isLatin(text: String): Boolean = text.any { Character.UnicodeScript.of(it.code) == Character.UnicodeScript.LATIN }

private val ArtistBreaks = Regex("""[,;/&+|·、，()（）]|\s(?:and|x|y|e|feat\.?|ft\.?|featuring|with|con|vs\.?)\s""", RegexOption.IGNORE_CASE)

private val Decorations = Regex("""\s*[(（\[【「『《].*?[)）\]】」』》]""")

private val Accents = Regex("""\p{Mn}+""")

private fun artistParts(text: String): List<String> = text.split(ArtistBreaks).map(::plain).filter { it.isNotEmpty() }

private fun normalize(text: String): String = plain(text.replace(Decorations, "")).ifEmpty { plain(text) }

private fun plain(text: String): String =
    Normalizer.normalize(text, Normalizer.Form.NFD).replace(Accents, "").lowercase().filter { it.isLetterOrDigit() }
