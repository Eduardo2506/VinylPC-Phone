package com.mochyy.mochymusic.link.phone

import android.content.SharedPreferences
import android.database.Cursor
import android.database.sqlite.SQLiteDatabase
import androidx.sqlite.db.SupportSQLiteDatabase
import com.mochyy.mochymusic.link.LinkRows
import org.json.JSONArray
import org.json.JSONObject
import java.security.MessageDigest
import java.util.concurrent.atomic.AtomicLong

internal class SharedLists(
    private val prefs: SharedPreferences,
    private val database: () -> SupportSQLiteDatabase,
    private val isWaiting: (String) -> Boolean,
    private val cameFrom: () -> Map<String, JSONArray>,
    private val newId: () -> String,
    private val told: () -> Unit,
) {
    private val writes = AtomicLong(System.currentTimeMillis())

    private class Row(val key: Long, val songId: String)

    private class View(val mark: String, val lists: JSONArray, val apart: JSONArray, val likes: JSONArray)

    fun isShared(device: String): Boolean = prefs.getBoolean(SharedKey + device, false)

    fun forget(device: String) = prefs.edit().remove(SharedKey + device).apply()

    fun read(device: String, known: String, waitMs: Long, revision: () -> Long): JSONObject {
        begin(device)
        val until = System.currentTimeMillis() + waitMs.coerceIn(0L, LongestWaitMs)
        var seen = revision()
        var view = view()
        while (view.mark == known && System.currentTimeMillis() < until) {
            Thread.sleep(LookMs)
            if (revision() == seen) continue
            Thread.sleep(SettleMs)
            seen = revision()
            view = view()
        }
        if (view.mark == known) return JSONObject().put("same", true)
        return JSONObject()
            .put("mark", view.mark)
            .put("dated", true)
            .put("lists", view.lists)
            .put("apart", view.apart)
            .put("likes", view.likes)
            .put("songs", songs())
    }

    fun write(changes: JSONObject): JSONObject {
        val db = database()
        val made = JSONObject()
        val refused = JSONArray()
        val now = clock()
        db.beginTransaction()
        try {
            val rows = changes.optJSONObject("rows") ?: JSONObject()
            for (table in Parents) LinkRows.write(db, table, rows.optJSONArray(table), SQLiteDatabase.CONFLICT_IGNORE)
            changes.optJSONArray("lists").each { list ->
                val given = list.getString("id")
                val was = list.optJSONArray("was")
                val songs = list.getJSONArray("songs").words()
                if (was == null) {
                    val id = newId()
                    val created = list.optLong("createdAt", 0L).takeIf { it > 0 } ?: now
                    db.execSQL(
                        "INSERT INTO playlist (id, name, createdAt, lastUpdateTime, isEditable, bookmarkedAt, isLocal, isAutoSync, mixItEnabled) VALUES (?, ?, ?, ?, 1, ?, 0, 0, 0)",
                        arrayOf<Any?>(id, list.getString("name"), created, now, now),
                    )
                    put(db, id, emptyList(), songs)
                    made.put(given, id)
                } else {
                    val held = entries(db, given)
                    if (!exists(db, given) || held.map { it.songId } != was.words()) {
                        refused.put(given)
                    } else {
                        db.execSQL("UPDATE playlist SET name = ?, lastUpdateTime = ? WHERE id = ?", arrayOf<Any?>(list.getString("name"), now, given))
                        put(db, given, held, songs)
                    }
                }
            }
            changes.optJSONArray("drops").each { list ->
                val id = list.getString("id")
                if (!exists(db, id)) return@each
                if (entries(db, id).map { it.songId } != list.getJSONArray("was").words()) refused.put(id) else drop(db, id)
            }
            changes.optJSONArray("likes").each { like ->
                val at = like.optLong("at", 0L).takeIf { it > 0 } ?: now
                db.execSQL(
                    "UPDATE song SET liked = 1, likedDate = ?, addedByLike = CASE WHEN inLibrary IS NULL THEN 1 ELSE addedByLike END, inLibrary = COALESCE(inLibrary, ?) WHERE id = ? AND liked = 0",
                    arrayOf<Any?>(at, at, like.getString("id")),
                )
            }
            changes.optJSONArray("unlikes")?.words()?.forEach { id ->
                db.execSQL("UPDATE song SET liked = 0, likedDate = NULL WHERE id = ?", arrayOf<Any?>(id))
            }
            changes.optJSONArray("dates").each { like ->
                db.execSQL("UPDATE song SET likedDate = ? WHERE id = ? AND liked = 1", arrayOf<Any?>(like.getLong("at"), like.getString("id")))
            }
            db.setTransactionSuccessful()
        } finally {
            db.endTransaction()
        }
        writes.incrementAndGet()
        told()
        return JSONObject().put("made", made).put("refused", refused)
    }

    private fun begin(device: String) {
        if (isShared(device)) return
        val db = database()
        val copies = db.query("SELECT id FROM playlist WHERE id LIKE ?", arrayOf<Any?>("pc:$device:%")).all { it.getString(0) }
        if (copies.isNotEmpty()) {
            db.beginTransaction()
            try {
                copies.forEach { drop(db, it) }
                db.setTransactionSuccessful()
            } finally {
                db.endTransaction()
            }
            told()
        }
        prefs.edit().putBoolean(SharedKey + device, true).apply()
    }

    private fun view(): View {
        val turn = writes.get()
        val db = database()
        val songs = HashMap<String, JSONArray>()
        db.query("SELECT playlistId, songId FROM playlist_song_map ORDER BY playlistId, position, id").use { rows ->
            while (rows.moveToNext()) songs.getOrPut(rows.getString(0)) { JSONArray() }.put(rows.getString(1))
        }
        val lists = JSONArray()
        val apart = JSONArray()
        db.query("SELECT id, name, createdAt, browseId, bookmarkedAt FROM playlist ORDER BY rowid").use { rows ->
            while (rows.moveToNext()) {
                val id = rows.getString(0)
                val ownsIt = rows.isNull(3) && !rows.isNull(4) && !id.startsWith("LP_") && !id.startsWith("pc:")
                if (!ownsIt) {
                    apart.put(id)
                    continue
                }
                lists.put(JSONObject().put("id", id).put("name", rows.getString(1)).put("createdAt", if (rows.isNull(2)) 0L else rows.getLong(2)).put("songs", songs[id] ?: JSONArray()))
            }
        }
        val likes = JSONArray()
        db.query("SELECT id, likedDate FROM song WHERE liked = 1 ORDER BY id").use { rows ->
            while (rows.moveToNext()) likes.put(JSONObject().put("id", rows.getString(0)).put("at", if (rows.isNull(1)) 0L else rows.getLong(1)))
        }
        val sum = MessageDigest.getInstance("SHA-256")
        sum.update(turn.toString().toByteArray(Charsets.UTF_8))
        for (part in listOf(lists, apart, likes)) sum.update(part.toString().toByteArray(Charsets.UTF_8))
        return View(sum.digest().take(12).joinToString("") { "%02x".format(it) }, lists, apart, likes)
    }

    private fun songs(): JSONArray {
        val db = database()
        val wanted = "SELECT id FROM song WHERE liked = 1 UNION SELECT songId FROM playlist_song_map"
        val artists = HashMap<String, JSONArray>()
        db.query("SELECT m.songId, a.id, a.name FROM song_artist_map m JOIN artist a ON a.id = m.artistId WHERE m.songId IN ($wanted) ORDER BY m.songId, m.position").use { rows ->
            while (rows.moveToNext()) artists.getOrPut(rows.getString(0)) { JSONArray() }.put(JSONObject().put("id", rows.getString(1)).put("name", rows.getString(2)))
        }
        val origins = cameFrom()
        val out = JSONArray()
        db.query("SELECT id, title, duration, thumbnailUrl, albumId, albumName, explicit, isLocal FROM song WHERE id IN ($wanted) ORDER BY id").use { rows ->
            while (rows.moveToNext()) {
                val id = rows.getString(0)
                val song = JSONObject()
                    .put("id", id)
                    .put("title", rows.getString(1))
                    .put("duration", rows.getLong(2))
                    .put("artists", artists[id] ?: JSONArray())
                    .put("explicit", rows.getInt(6) != 0)
                if (!rows.isNull(3)) song.put("cover", rows.getString(3))
                if (!rows.isNull(4)) song.put("albumId", rows.getString(4))
                if (!rows.isNull(5)) song.put("album", rows.getString(5))
                if (rows.getInt(7) != 0 || id.startsWith("LOCAL_")) song.put("file", true)
                if (isWaiting(id)) song.put("waiting", true)
                origins[id]?.let { song.put("from", it) }
                out.put(song)
            }
        }
        return out
    }

    private fun exists(db: SupportSQLiteDatabase, id: String): Boolean =
        db.query("SELECT 1 FROM playlist WHERE id = ?", arrayOf<Any?>(id)).use { it.moveToFirst() }

    private fun entries(db: SupportSQLiteDatabase, id: String): List<Row> =
        db.query("SELECT id, songId FROM playlist_song_map WHERE playlistId = ? ORDER BY position, id", arrayOf<Any?>(id)).all { Row(it.getLong(0), it.getString(1)) }

    private fun put(db: SupportSQLiteDatabase, id: String, held: List<Row>, songs: List<String>) {
        val free = held.groupByTo(HashMap()) { it.songId }
        var position = 0
        for (song in songs) {
            val row = free[song]?.removeFirstOrNull()
            if (row != null) {
                db.execSQL("UPDATE playlist_song_map SET position = ? WHERE id = ?", arrayOf<Any?>(position, row.key))
            } else {
                db.execSQL(
                    "INSERT INTO playlist_song_map (playlistId, songId, position) SELECT ?, ?, ? WHERE EXISTS (SELECT 1 FROM song WHERE id = ?)",
                    arrayOf<Any?>(id, song, position, song),
                )
            }
            position++
        }
        free.values.flatten().forEach { db.execSQL("DELETE FROM playlist_song_map WHERE id = ?", arrayOf<Any?>(it.key)) }
    }

    private fun drop(db: SupportSQLiteDatabase, id: String) {
        db.execSQL("DELETE FROM playlist_song_map WHERE playlistId = ?", arrayOf<Any?>(id))
        db.execSQL("DELETE FROM imported_playlist WHERE playlistId = ?", arrayOf<Any?>(id))
        db.execSQL("DELETE FROM playlist WHERE id = ?", arrayOf<Any?>(id))
    }

    private fun clock(): Long {
        val now = System.currentTimeMillis()
        return now + java.util.TimeZone.getDefault().getOffset(now)
    }

    private inline fun <T> Cursor.all(row: (Cursor) -> T): List<T> = use { buildList { while (it.moveToNext()) add(row(it)) } }

    private inline fun JSONArray?.each(action: (JSONObject) -> Unit) {
        this ?: return
        for (i in 0 until length()) action(getJSONObject(i))
    }

    private fun JSONArray.words(): List<String> = List(length()) { getString(it) }

    private companion object {
        const val SharedKey = "shared_lists_"
        const val LongestWaitMs = 25_000L
        const val LookMs = 250L
        const val SettleMs = 500L
        val Parents = listOf("artist", "album", "song", "song_artist_map")
    }
}
