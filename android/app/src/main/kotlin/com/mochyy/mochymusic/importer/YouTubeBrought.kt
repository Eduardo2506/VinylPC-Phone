package com.mochyy.mochymusic.importer

import android.content.Context
import java.io.File

object YouTubeBrought {
    enum class Kind(val mark: String) { Song("song"), Album("album"), Artist("artist"), Playlist("playlist") }

    private const val FileName = "yt_brought.txt"
    private val lock = Any()

    fun add(context: Context, kind: Kind, ids: Collection<String>) {
        if (ids.isEmpty()) return
        synchronized(lock) { write(context, read(context) + ids.map { line(kind, it) }) }
    }

    fun of(context: Context, kind: Kind): Set<String> = synchronized(lock) { idsIn(read(context), kind) }

    fun clear(context: Context) {
        synchronized(lock) { file(context).delete() }
    }

    internal fun line(kind: Kind, id: String): String = "${kind.mark}\t$id"

    internal fun idsIn(lines: Collection<String>, kind: Kind): Set<String> =
        lines.filter { it.startsWith("${kind.mark}\t") }.mapTo(LinkedHashSet()) { it.substringAfter('\t') }

    private fun file(context: Context) = File(context.filesDir, FileName)

    private fun read(context: Context): Set<String> =
        runCatching { file(context).readLines().filterTo(LinkedHashSet()) { '\t' in it } }.getOrElse { emptySet() }

    private fun write(context: Context, lines: Set<String>) {
        val target = file(context)
        val fresh = File(context.filesDir, "$FileName.tmp")
        fresh.writeText(lines.joinToString("\n"))
        if (!fresh.renameTo(target)) {
            fresh.copyTo(target, overwrite = true)
            fresh.delete()
        }
    }
}
