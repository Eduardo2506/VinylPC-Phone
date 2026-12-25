// CastMediaProxy.kt

package com.mochyy.mochymusic.cast

import com.mochyy.mochymusic.utils.AppProxy
import com.mochyy.mochymusic.utils.LanHttpClient
import com.mochyy.mochymusic.backend.CatalogBackend
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import timber.log.Timber
import java.io.BufferedInputStream
import java.io.File
import java.io.FileOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.io.RandomAccessFile
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.InetAddress
import java.net.NetworkInterface
import java.net.ServerSocket
import java.net.Socket
import java.net.SocketException
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.TimeUnit

// tiny lan http media proxy started only while casting, it solves four reasons samsung and othr dlna tvs fail with format not supported, it serves plain http with a clean extension, answers head requests with the content length and dlna headers without sending head to googlevideo which answers 403, attaches youtube's origin, referer and user agent headers upstream, and remuxes dash fragmented mp4 into a plain faststart m4a so tv parsers play and seek cleanly
class CastMediaProxy(
    private val cacheDir: File,
    private val httpClient: OkHttpClient = AppProxy.sharedClient.newBuilder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(30, TimeUnit.SECONDS)
        .followSslRedirects(false)
        .build(),
) {
    data class ServedTrack(
        val url: String,
        val mimeType: String,
        val contentLength: Long,
        val dlnaFeatures: String,
    )

    private sealed interface Entry {
        val token: String
        val mimeType: String
        val dlnaFeatures: String

        data class LocalFile(
            override val token: String,
            override val mimeType: String,
            override val dlnaFeatures: String,
            val file: File,
        ) : Entry

        data class Converting(
            override val token: String,
            override val mimeType: String,
            override val dlnaFeatures: String,
            val wav: GrowingWav,
        ) : Entry

        data class RemoteStream(
            override val token: String,
            override val mimeType: String,
            override val dlnaFeatures: String,
            val upstreamUrl: String,
            val headers: Map<String, String>,
            @Volatile var contentLength: Long,
        ) : Entry
    }

    private class Cover(val token: String, val jpeg: ByteArray)
    private class Ahead(val key: String, val token: String, val file: Deferred<File?>)

    @Volatile private var serverSocket: ServerSocket? = null
    private var workers: ExecutorService? = null
    @Volatile private var currentEntry: Entry? = null
    @Volatile private var currentCover: Cover? = null
    private val ownedFiles = ArrayList<File>()
    private val work = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    @Volatile private var converting: Job? = null
    private val aheadLock = Any()
    private var ahead: Ahead? = null
    private val busy = HashSet<String>()
    private val fileLock = Any()

    val port: Int get() = serverSocket?.localPort ?: -1

    @Synchronized
    fun ensureStarted(): Int {
        serverSocket?.takeIf { !it.isClosed }?.let { return it.localPort }
        // sweep leftover temp files from prior crashes or killed sessions before serving anything new
        cleanStaleFiles(keep = (currentEntry as? Entry.LocalFile)?.file)
        val server = ServerSocket(0)
        serverSocket = server
        com.mochyy.mochymusic.utils.OwnPorts.add(server.localPort)
        // allow idle cast proxy threads to retire instead of holding 8 permanent threads after casting goes quiet
        val pool = java.util.concurrent.ThreadPoolExecutor(
            MaxConnections,
            MaxConnections,
            30L,
            java.util.concurrent.TimeUnit.SECONDS,
            java.util.concurrent.LinkedBlockingQueue(),
        ) { r ->
            Thread(r, "CastProxy-conn").apply { isDaemon = true }
        }.apply { allowCoreThreadTimeOut(true) }
        workers = pool
        Thread({ acceptLoop(server, pool) }, "CastProxy-accept").apply { isDaemon = true }.start()
        Timber.d("CastMediaProxy listening on port ${server.localPort}")
        return server.localPort
    }

    @Synchronized
    fun stop() {
        currentEntry = null
        currentCover = null
        converting?.cancel()
        synchronized(aheadLock) { dropAhead() }
        serverSocket?.let { com.mochyy.mochymusic.utils.OwnPorts.remove(it.localPort) }
        runCatching { serverSocket?.close() }
        serverSocket = null
        workers?.shutdownNow()
        workers = null
        deleteOwnedFiles()
    }

    // prepares the upstream url to be served on the lan to the receiver host, when remux is true and the stream is an mp4 under the max buffer size it downloads and remuxes fragmented dash mp4 into a faststart m4a file and otherwise streams through on the fly
    suspend fun prepare(
        receiverHost: String,
        upstreamUrl: String,
        mimeType: String,
        headers: Map<String, String>,
        contentLength: Long,
        dlnaFeatures: String,
        remuxMp4: Boolean,
        toWav: Boolean = false,
    ): ServedTrack? = withContext(Dispatchers.IO) {
        converting?.cancel()
        val parsedUpstream = upstreamUrl.toHttpUrlOrNull()
        if (parsedUpstream == null || !parsedUpstream.isHttps) {
            Timber.w("CastMediaProxy refused non-HTTPS upstream URL")
            return@withContext null
        }
        val localIp = localAddressFor(receiverHost) ?: return@withContext null
        val listeningPort = ensureStarted()
        val token = generateToken()
        val cleanMime = mimeType.substringBefore(';').trim().ifBlank { "audio/mp4" }
        val ext = extensionFor(cleanMime)

        if (toWav) {
            val song = runCatching { downloadAndRemux(upstreamUrl, headers, token, contentLength) }
                .onFailure {
                    if (it is kotlinx.coroutines.CancellationException) throw it
                    Timber.w(it, "CastMediaProxy couldn't fetch the song")
                }
                .getOrNull() ?: return@withContext null
            val wav = convert(song, token) ?: return@withContext null
            replaceEntry(Entry.Converting(token, cleanMime, dlnaFeatures, wav), keep = wav.file, also = song)
            return@withContext ServedTrack("http://$localIp:$listeningPort/media/$token.$ext", cleanMime, wav.total, dlnaFeatures)
        }

        val isMp4 = cleanMime.equals("audio/mp4", ignoreCase = true) ||
            cleanMime.equals("audio/m4a", ignoreCase = true) ||
            cleanMime.equals("audio/x-m4a", ignoreCase = true)

        if (remuxMp4 && isMp4 && (contentLength <= 0L || contentLength <= MaxBufferBytes)) {
            val preparedFile = runCatching { downloadAndRemux(upstreamUrl, headers, token, contentLength) }
                .onFailure {
                    if (it is kotlinx.coroutines.CancellationException) throw it
                    Timber.w(it, "CastMediaProxy remux failed, falling back to live stream proxy")
                }
                .getOrNull()
            if (preparedFile != null && preparedFile.length() > 0L) {
                val entry = Entry.LocalFile(token, cleanMime, dlnaFeatures, preparedFile)
                replaceEntry(entry, keep = preparedFile)
                val url = "http://$localIp:$listeningPort/media/$token.$ext"
                return@withContext ServedTrack(url, cleanMime, preparedFile.length(), dlnaFeatures)
            }
        }

        val resolvedLength = if (contentLength > 0L) contentLength else probeLength(upstreamUrl, headers)
        val entry = Entry.RemoteStream(
            token = token,
            mimeType = cleanMime,
            dlnaFeatures = dlnaFeatures,
            upstreamUrl = upstreamUrl,
            headers = headers,
            contentLength = resolvedLength,
        )
        replaceEntry(entry, keep = null)
        val url = "http://$localIp:$listeningPort/media/$token.$ext"
        ServedTrack(url, cleanMime, resolvedLength, dlnaFeatures)
    }

    suspend fun prepareCover(receiverHost: String, artworkUrl: String): String? = withContext(Dispatchers.IO) {
        val localIp = localAddressFor(receiverHost) ?: return@withContext null
        val picture = picture(artworkUrl) ?: return@withContext null
        currentCoroutineContext().ensureActive()
        val jpeg = runCatching { CastCover.jpeg(picture) }.getOrNull() ?: return@withContext null
        serveCover(localIp, jpeg)
    }

    internal fun serveCover(localIp: String, jpeg: ByteArray): String {
        val cover = Cover(generateToken(), jpeg)
        val listeningPort = ensureStarted()
        currentCover = cover
        return "http://$localIp:$listeningPort/cover/${cover.token}.jpg"
    }

    private fun InputStream.readNBytesUpTo(limit: Int): ByteArray? {
        val out = java.io.ByteArrayOutputStream()
        val buf = ByteArray(16 * 1024)
        while (true) {
            val n = read(buf)
            if (n < 0) return out.toByteArray()
            if (out.size() + n > limit) return null
            out.write(buf, 0, n)
        }
    }

    /** Serves an already-present local file over LAN HTTP (also useful for tests). */
    fun serveLocalFile(
        localIp: String,
        file: File,
        mimeType: String,
        dlnaFeatures: String = DefaultDlnaFeatures,
    ): ServedTrack {
        val listeningPort = ensureStarted()
        val token = generateToken()
        val ext = extensionFor(mimeType)
        currentEntry = Entry.LocalFile(token, mimeType, dlnaFeatures, file)
        return ServedTrack(
            url = "http://$localIp:$listeningPort/media/$token.$ext",
            mimeType = mimeType,
            contentLength = file.length(),
            dlnaFeatures = dlnaFeatures,
        )
    }

    private suspend fun convert(song: File, token: String): GrowingWav? {
        val wav = GrowingWav(File(cacheDir, "cast_play_$token.wav"))
        trackFile(wav.file)
        converting = work.launch {
            try {
                AudioToWav.convert(song, wav, MaxWavBytes) { ensureActive() }
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                Timber.w(e, "CastMediaProxy couldn't turn the song into wav")
            } finally {
                song.delete()
            }
        }
        return wav.takeIf { it.awaitBegin(ConvertStartMs) }
    }

    fun fetchAhead(url: String, headers: Map<String, String>, contentLength: Long) =
        startAhead(url) { fetch(url, headers, it, contentLength) }

    internal fun makeVideoAhead(id: String, look: TvLook, url: String, headers: Map<String, String>, contentLength: Long, show: suspend (into: File) -> TvShow?) =
        startAhead(videoKey(id, look)) { makeVideo(url, headers, it, contentLength, show) }

    private fun startAhead(key: String, make: suspend (token: String) -> File?) {
        synchronized(aheadLock) {
            if (ahead?.key == key) return
            dropAhead()
            val token = generateToken()
            synchronized(fileLock) { busy += token }
            ahead = Ahead(key, token, work.async { runCatching { ensureStarted(); make(token) }.onFailure { Timber.w(it, "CastMediaProxy couldn't get the next song ready") }.getOrNull() })
        }
    }

    private suspend fun takeAhead(key: String): File? {
        val mine = synchronized(aheadLock) { ahead?.takeIf { it.key == key }?.also { ahead = null } ?: null.also { dropAhead() } } ?: return null
        return mine.file.await()?.takeIf { it.length() > 0L }
    }

    private fun dropAhead() {
        val old = ahead ?: return
        ahead = null
        old.file.cancel()
        work.launch {
            old.file.join()
            synchronized(fileLock) {
                busy -= old.token
                ownedFiles.removeAll { file -> (old.token in file.name).also { if (it) file.delete() } }
            }
        }
    }

    private suspend fun fetched(url: String, headers: Map<String, String>, token: String, knownLength: Long): File? =
        takeAhead(url) ?: fetch(url, headers, token, knownLength)

    private fun videoKey(id: String, look: TvLook) = "video:$look:$id"

    private suspend fun makeVideo(url: String, headers: Map<String, String>, token: String, contentLength: Long, show: suspend (into: File) -> TvShow?): File? = coroutineScope {
        cacheDir.mkdirs()
        val drawn = File(cacheDir, "cast_raw_$token.h264")
        val video = File(cacheDir, "cast_play_$token.mp4")
        trackFile(drawn)
        trackFile(video)
        var song: File? = null
        try {
            val pictures = async { show(drawn) }
            song = remuxed(fetch(url, headers, token, contentLength), token)
            if (song == null) pictures.cancel()
            val ready = if (song == null) null else pictures.await()
            if (song == null || ready == null) return@coroutineScope null
            TvMovie.write(song, ready, video) { ensureActive() }
            video
        } catch (t: Throwable) {
            video.delete()
            throw t
        } finally {
            drawn.delete()
            song?.delete()
        }
    }

    internal suspend fun prepareVideo(
        receiverHost: String,
        id: String,
        look: TvLook,
        upstreamUrl: String,
        headers: Map<String, String>,
        contentLength: Long,
        show: suspend (into: File) -> TvShow?,
    ): ServedTrack? = withContext(Dispatchers.IO) {
        converting?.cancel()
        if (upstreamUrl.toHttpUrlOrNull()?.isHttps != true) return@withContext null
        val localIp = localAddressFor(receiverHost) ?: return@withContext null
        val listeningPort = ensureStarted()
        val token = generateToken()
        val video = takeAhead(videoKey(id, look)) ?: runCatching { makeVideo(upstreamUrl, headers, token, contentLength, show) }
            .onFailure {
                if (it is kotlinx.coroutines.CancellationException) throw it
                Timber.w(it, "CastMediaProxy couldn't make the video")
            }
            .getOrNull() ?: return@withContext null
        replaceEntry(Entry.LocalFile(token, "video/mp4", DefaultDlnaFeatures, video), keep = video)
        ServedTrack("http://$localIp:$listeningPort/media/$token.mp4", "video/mp4", video.length(), DefaultDlnaFeatures)
    }

    internal suspend fun picture(url: String): ByteArray? = withContext(Dispatchers.IO) {
        val link = url.toHttpUrlOrNull()?.takeIf { it.isHttps } ?: return@withContext null
        runCatching {
            httpClient.newCall(Request.Builder().url(link).build()).execute().use { resp ->
                if (!resp.isSuccessful || resp.body.contentLength() > MaxCoverBytes) null else resp.body.byteStream().use { it.readNBytesUpTo(MaxCoverBytes) }
            }
        }.getOrNull()
    }

    private suspend fun downloadAndRemux(url: String, headers: Map<String, String>, token: String, knownLength: Long): File? =
        remuxed(fetched(url, headers, token, knownLength), token)

    private fun remuxed(raw: File?, token: String): File? {
        if (raw == null) return null
        val remuxed = File(cacheDir, "cast_play_$token.m4a")
        trackFile(remuxed)
        val didRemux = runCatching { Fmp4Remuxer.remuxIfFragmented(raw, remuxed) }
            .onFailure { Timber.w(it, "Fmp4Remuxer failed") }
            .getOrDefault(false)
        return if (didRemux && remuxed.length() > 0L) {
            raw.delete()
            remuxed
        } else {
            remuxed.delete()
            raw
        }
    }

    private suspend fun fetch(url: String, headers: Map<String, String>, token: String, knownLength: Long): File? {
        cacheDir.mkdirs()
        val raw = File(cacheDir, "cast_raw_$token.m4a")
        trackFile(raw)
        try {
            val total = if (knownLength > 0L) knownLength else probeLength(url, headers)
            val whole = total <= MaxBufferBytes && ((total > 0L && fetchParts(url, headers, total, raw)) || fetchWhole(url, headers, raw))
            if (!whole) raw.delete()
            return raw.takeIf { whole }
        } catch (t: Throwable) {
            raw.delete()
            throw t
        }
    }

    private suspend fun fetchParts(url: String, headers: Map<String, String>, total: Long, into: File): Boolean = coroutineScope {
        RandomAccessFile(into, "rw").use { it.setLength(total) }
        val gate = Semaphore(PartsAtOnce)
        (0L until total step ChunkBytes).map { start ->
            async(Dispatchers.IO) { gate.withPermit { runCatchingIo { fetchPart(url, headers, start, minOf(start + ChunkBytes, total), into) } } }
        }.awaitAll().all { it }
    }

    private suspend fun runCatchingIo(block: suspend () -> Boolean): Boolean = try {
        block()
    } catch (e: java.io.IOException) {
        Timber.w(e, "CastMediaProxy lost a piece of the song")
        false
    }

    private suspend fun fetchPart(url: String, headers: Map<String, String>, start: Long, end: Long, into: File): Boolean {
        val context = currentCoroutineContext()
        return httpClient.newCall(buildUpstreamRequest(url, headers, rangeHeader = "bytes=$start-${end - 1L}")).execute().use { resp ->
            if (resp.code != 206) {
                Timber.w("CastMediaProxy upstream returned ${resp.code}")
                return@use false
            }
            RandomAccessFile(into, "rw").use { out ->
                out.seek(start)
                val input = resp.body.byteStream()
                val buf = ByteArray(64 * 1024)
                var left = end - start
                while (left > 0L) {
                    context.ensureActive()
                    val n = input.read(buf, 0, minOf(buf.size.toLong(), left).toInt())
                    if (n < 0) break
                    out.write(buf, 0, n)
                    left -= n
                }
                left == 0L
            }
        }
    }

    private suspend fun fetchWhole(url: String, headers: Map<String, String>, into: File): Boolean {
        val context = currentCoroutineContext()
        return httpClient.newCall(buildUpstreamRequest(url, headers, rangeHeader = null)).execute().use { resp ->
            if (!resp.isSuccessful || resp.body.contentLength() > MaxBufferBytes) {
                Timber.w("CastMediaProxy upstream returned ${resp.code}")
                return@use false
            }
            FileOutputStream(into).use { out ->
                val input = resp.body.byteStream()
                val buf = ByteArray(64 * 1024)
                var total = 0L
                while (true) {
                    context.ensureActive()
                    val n = input.read(buf)
                    if (n < 0) break
                    total += n
                    if (total > MaxBufferBytes) return@use false
                    out.write(buf, 0, n)
                }
                total > 0L
            }
        }
    }

    private fun probeLength(url: String, headers: Map<String, String>): Long {
        // googlevideo rejects HEAD with 403, so probe with a 1-byte ranged GET instead.
        return runCatching {
            val req = buildUpstreamRequest(url, headers, rangeHeader = "bytes=0-0")
            httpClient.newCall(req).execute().use { resp ->
                val contentRange = resp.header("Content-Range")
                val totalFromRange = contentRange?.substringAfter('/', "")?.trim()?.toLongOrNull()
                if (totalFromRange != null && totalFromRange > 0L) return@use totalFromRange
                if (resp.code == 200) resp.body.contentLength().takeIf { it > 0L } ?: -1L else -1L
            }
        }.getOrDefault(-1L)
    }

    private fun buildUpstreamRequest(url: String, headers: Map<String, String>, rangeHeader: String?): Request {
        val builder = Request.Builder().get().url(url)
        headers.forEach { (k, v) -> builder.header(k, v) }
        if (rangeHeader != null) builder.header("Range", rangeHeader)
        // Never send the user's Google/YouTube cookies to non-YouTube third-party stream servers
        if (shouldAttachYouTubeCookie(url)) {
            CatalogBackend.cookie?.let { cookie ->
                if (headers.keys.none { it.equals("Cookie", ignoreCase = true) }) {
                    builder.header("Cookie", cookie)
                }
            }
        }
        return builder.build()
    }

    private fun acceptLoop(server: ServerSocket, pool: ExecutorService) {
        while (!server.isClosed) {
            val client = try {
                server.accept()
            } catch (_: SocketException) {
                break
            } catch (e: Exception) {
                Timber.d(e, "CastMediaProxy accept ended")
                continue
            }
            try {
                pool.execute { serve(client) }
            } catch (_: RejectedExecutionException) {
                runCatching { client.close() }
            }
        }
    }

    private fun serve(socket: Socket) {
        socket.use { conn ->
            runCatching {
                if (!LanHttpClient.isLocalOrLoopbackAddress(conn.inetAddress)) return
                conn.soTimeout = ReadTimeoutMs
                val input = BufferedInputStream(conn.getInputStream())
                val requestLine = readLine(input) ?: return
                val parts = requestLine.split(' ')
                if (parts.size < 2) return
                val method = parts[0].uppercase()
                val rawPath = parts[1].substringBefore('?')
                val reqHeaders = HashMap<String, String>()
                var headerCount = 0
                while (true) {
                    val line = readLine(input) ?: break
                    if (line.isEmpty()) break
                    if (++headerCount > MaxHeaderCount) return
                    val colon = line.indexOf(':')
                    if (colon > 0) reqHeaders[line.substring(0, colon).trim().lowercase()] = line.substring(colon + 1).trim()
                }

                val out = conn.getOutputStream().buffered(64 * 1024)
                if (method == "OPTIONS") {
                    writeResponseHead(out, 200, "text/plain", 0L, null, DefaultDlnaFeatures)
                    out.flush()
                    return
                }
                if (method != "GET" && method != "HEAD") {
                    writeSimpleStatus(out, 405, "Method Not Allowed")
                    return
                }

                val cover = currentCover
                if (cover != null && rawPath.startsWith("/cover/") && sameToken(rawPath.removePrefix("/cover/").substringBefore('.'), cover.token)) {
                    writeResponseHead(out, 200, "image/jpeg", cover.jpeg.size.toLong(), null, CoverFeatures, "Interactive")
                    if (method == "GET") out.write(cover.jpeg)
                    out.flush()
                    return
                }

                val entry = currentEntry
                val reqToken = if (rawPath.startsWith("/media/")) rawPath.removePrefix("/media/").substringBefore('.') else ""
                if (entry == null || reqToken.isEmpty() || !sameToken(reqToken, entry.token)) {
                    writeSimpleStatus(out, 404, "Not Found")
                    return
                }

                when (entry) {
                    is Entry.LocalFile -> {
                        if (entry.file.exists()) {
                            serveSized(entry, entry.file.length(), method, reqHeaders["range"], out) { start, length -> streamFileSlice(entry.file, start, length, out) }
                        } else {
                            writeSimpleStatus(out, 404, "Not Found")
                        }
                    }
                    is Entry.Converting -> serveSized(entry, entry.wav.total, method, reqHeaders["range"], out) { start, length -> streamGrowing(entry.wav, start, length, out) }
                    is Entry.RemoteStream -> serveRemote(entry, method, reqHeaders["range"], out)
                }
                out.flush()
            }.onFailure {
                if (it !is SocketException) Timber.d(it, "CastMediaProxy client connection closed")
            }
        }
    }

    private fun serveSized(entry: Entry, total: Long, method: String, rangeHeader: String?, out: OutputStream, send: (start: Long, length: Long) -> Unit) {
        val range = parseRange(rangeHeader, total)
        if (rangeHeader != null && range == null) {
            writeUnsatisfiable(out, total)
            return
        }
        if (range != null) {
            val (start, end) = range
            if (start >= total || start > end) {
                writeUnsatisfiable(out, total)
                return
            }
            val length = end - start + 1L
            writeResponseHead(
                out = out,
                status = 206,
                contentType = entry.mimeType,
                contentLength = length,
                contentRange = "bytes $start-$end/$total",
                dlnaFeatures = entry.dlnaFeatures,
            )
            if (method == "HEAD") return
            send(start, length)
        } else {
            writeResponseHead(
                out = out,
                status = 200,
                contentType = entry.mimeType,
                contentLength = total,
                contentRange = null,
                dlnaFeatures = entry.dlnaFeatures,
            )
            if (method == "HEAD") return
            send(0L, total)
        }
    }

    private fun streamFileSlice(file: File, start: Long, length: Long, out: OutputStream) {
        RandomAccessFile(file, "r").use { raf ->
            raf.seek(start)
            val buf = ByteArray(64 * 1024)
            var remaining = length
            while (remaining > 0L) {
                val n = raf.read(buf, 0, minOf(buf.size.toLong(), remaining).toInt())
                if (n <= 0) break
                out.write(buf, 0, n)
                remaining -= n
            }
        }
    }

    private fun streamGrowing(wav: GrowingWav, start: Long, length: Long, out: OutputStream) {
        RandomAccessFile(wav.file, "r").use { raf ->
            raf.seek(start)
            val buf = ByteArray(64 * 1024)
            var at = start
            val end = start + length
            while (at < end) {
                val ready = wav.readyAfter(at, ConvertWaitMs)
                if (ready <= 0L) throw java.io.IOException("the song wasn't converted in time")
                val n = raf.read(buf, 0, minOf(buf.size.toLong(), end - at, ready).toInt())
                if (n <= 0) throw java.io.IOException("the converted song ended early")
                out.write(buf, 0, n)
                at += n
            }
        }
    }

    private fun serveRemote(entry: Entry.RemoteStream, method: String, rangeHeader: String?, out: OutputStream) {
        val knownTotal = entry.contentLength
        if (method == "HEAD") {
            val total = if (knownTotal > 0L) knownTotal else probeLength(entry.upstreamUrl, entry.headers).also {
                if (it > 0L) entry.contentLength = it
            }
            writeResponseHead(
                out = out,
                status = 200,
                contentType = entry.mimeType,
                contentLength = total,
                contentRange = null,
                dlnaFeatures = entry.dlnaFeatures,
            )
            return
        }

        val req = buildUpstreamRequest(entry.upstreamUrl, entry.headers, rangeHeader)
        httpClient.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful && resp.code != 206) {
                writeSimpleStatus(out, 502, "Bad Gateway")
                return
            }
            val body = resp.body
            val contentRange = resp.header("Content-Range")
            contentRange?.substringAfter('/', "")?.trim()?.toLongOrNull()?.takeIf { it > 0L }?.let {
                entry.contentLength = it
            }
            val len = body.contentLength()
            writeResponseHead(
                out = out,
                status = resp.code,
                contentType = entry.mimeType,
                contentLength = len,
                contentRange = contentRange,
                dlnaFeatures = entry.dlnaFeatures,
            )
            val buf = ByteArray(64 * 1024)
            val input = body.byteStream()
            while (true) {
                val n = input.read(buf)
                if (n < 0) break
                out.write(buf, 0, n)
            }
        }
    }

    private fun writeResponseHead(
        out: OutputStream,
        status: Int,
        contentType: String,
        contentLength: Long,
        contentRange: String?,
        dlnaFeatures: String,
        transferMode: String = "Streaming",
    ) {
        val reason = when (status) {
            200 -> "OK"
            206 -> "Partial Content"
            else -> "Error"
        }
        val sb = StringBuilder()
            .append("HTTP/1.1 ").append(status).append(' ').append(reason).append("\r\n")
            .append("Content-Type: ").append(contentType).append("\r\n")
            .append("Accept-Ranges: bytes\r\n")
            .append("transferMode.dlna.org: ").append(transferMode).append("\r\n")
            .append("Access-Control-Allow-Origin: *\r\n")
            .append("Access-Control-Expose-Headers: Content-Length, Content-Range, Accept-Ranges\r\n")
            .append("Connection: close\r\n")
        if (dlnaFeatures.isNotBlank() && dlnaFeatures != "*") {
            sb.append("contentFeatures.dlna.org: ").append(dlnaFeatures).append("\r\n")
        }
        if (contentLength >= 0L) sb.append("Content-Length: ").append(contentLength).append("\r\n")
        if (contentRange != null) sb.append("Content-Range: ").append(contentRange).append("\r\n")
        sb.append("\r\n")
        out.write(sb.toString().toByteArray(Charsets.US_ASCII))
    }

    private fun writeSimpleStatus(out: OutputStream, status: Int, reason: String) {
        val head = "HTTP/1.1 $status $reason\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        out.write(head.toByteArray(Charsets.US_ASCII))
        out.flush()
    }

    private fun writeUnsatisfiable(out: OutputStream, total: Long) {
        val head = "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */$total\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        out.write(head.toByteArray(Charsets.US_ASCII))
        out.flush()
    }

    private fun readLine(input: InputStream): String? {
        val sb = StringBuilder()
        while (true) {
            val b = input.read()
            if (b < 0) return if (sb.isEmpty()) null else sb.toString()
            if (b == '\n'.code) return sb.toString().trimEnd('\r')
            if (sb.length > MaxHeaderLine) return null
            sb.append(b.toChar())
        }
    }

    private fun trackFile(file: File) {
        synchronized(fileLock) { ownedFiles.add(file) }
    }

    private fun replaceEntry(entry: Entry, keep: File?, also: File? = null) {
        currentEntry = entry
        val waiting = synchronized(aheadLock) { ahead?.token }
        synchronized(fileLock) {
            busy.retainAll { it == waiting }
            val iter = ownedFiles.iterator()
            while (iter.hasNext()) {
                val f = iter.next()
                if (f != keep && f != also && busy.none { it in f.name }) {
                    runCatching { f.delete() }
                    iter.remove()
                }
            }
        }
    }

    private fun deleteOwnedFiles() {
        synchronized(fileLock) {
            ownedFiles.forEach { runCatching { it.delete() } }
            ownedFiles.clear()
        }
        cleanStaleFiles(keep = null)
    }

    // removes any leftover cast temp files in the cache folder so failed or killed sessions never pile up on storage
    private fun cleanStaleFiles(keep: File?) {
        runCatching {
            cacheDir.listFiles()?.forEach { file ->
                if (file != keep && (file.name.startsWith("cast_raw_") || file.name.startsWith("cast_play_"))) {
                    file.delete()
                }
            }
        }
    }

    companion object {
        const val DefaultDlnaFeatures = "DLNA.ORG_OP=01;DLNA.ORG_CI=0;DLNA.ORG_FLAGS=01700000000000000000000000000000"
        private const val PartsAtOnce = 4
        private const val ConvertStartMs = 15_000L
        private const val ConvertWaitMs = 20_000L
        private const val MaxConnections = 8
        private const val ReadTimeoutMs = 15_000
        private const val MaxHeaderLine = 16 * 1024
        private const val MaxHeaderCount = 64
        private const val ChunkBytes = 1024L * 1024L
        private const val MaxBufferBytes = 32L * 1024L * 1024L
        private const val CoverFeatures = "DLNA.ORG_PN=JPEG_SM;DLNA.ORG_OP=00;DLNA.ORG_CI=1;DLNA.ORG_FLAGS=00D00000000000000000000000000000"
        private const val MaxCoverBytes = 6 * 1024 * 1024
        private const val MaxWavBytes = 320L * 1024L * 1024L
        private val tokenRandom = SecureRandom()

        private fun sameToken(given: String, kept: String) = MessageDigest.isEqual(given.toByteArray(Charsets.UTF_8), kept.toByteArray(Charsets.UTF_8))

        private fun generateToken(): String =
            ByteArray(16).also(tokenRandom::nextBytes).joinToString("") { "%02x".format(it) }

        /** True only for HTTPS YouTube / GoogleVideo URLs where Google session cookies belong. */
        internal fun shouldAttachYouTubeCookie(url: String): Boolean {
            val parsed = url.toHttpUrlOrNull() ?: return false
            if (!parsed.isHttps) return false
            val host = parsed.host.lowercase().trimEnd('.')
            return host == "googlevideo.com" || host.endsWith(".googlevideo.com") ||
                host == "youtube.com" || host.endsWith(".youtube.com")
        }

        fun extensionFor(mimeType: String): String = when (mimeType.substringBefore(';').trim().lowercase()) {
            "audio/mp4", "audio/m4a", "audio/x-m4a" -> "m4a"
            "audio/mpeg", "audio/mp3" -> "mp3"
            "audio/aac" -> "aac"
            "audio/flac" -> "flac"
            "audio/ogg" -> "ogg"
            "audio/webm" -> "webm"
            "audio/wav", "audio/x-wav", "audio/wave" -> "wav"
            else -> "m4a"
        }

        /** Finds the local IPv4 address on the interface the OS routes to [targetHost]. */
        fun localAddressFor(targetHost: String): String? {
            runCatching {
                DatagramSocket().use { sock ->
                    sock.connect(InetAddress.getByName(targetHost), 80)
                    val addr = sock.localAddress
                    if (addr is Inet4Address && !addr.isLoopbackAddress && !addr.isAnyLocalAddress) {
                        return addr.hostAddress
                    }
                }
            }
            return runCatching {
                NetworkInterface.getNetworkInterfaces()?.asSequence()
                    ?.filter { it.isUp && !it.isLoopback }
                    ?.flatMap { it.inetAddresses.asSequence() }
                    ?.filterIsInstance<Inet4Address>()
                    ?.firstOrNull { !it.isLoopbackAddress && it.isSiteLocalAddress }
                    ?.hostAddress
            }.getOrNull()
        }

        internal fun parseRange(header: String?, total: Long): Pair<Long, Long>? {
            val trimmed = header?.trim() ?: return null
            if (!trimmed.startsWith("bytes=", ignoreCase = true) || total <= 0L) return null
            val first = trimmed.substring(6).substringBefore(',').trim()
            val dash = first.indexOf('-')
            if (dash < 0) return null
            val startStr = first.substring(0, dash).trim()
            val endStr = first.substring(dash + 1).trim()
            if (startStr.isEmpty()) {
                val suffix = endStr.toLongOrNull()?.takeIf { it > 0L } ?: return null
                return (total - suffix).coerceAtLeast(0L) to (total - 1L)
            }
            val start = startStr.toLongOrNull() ?: return null
            val end = if (endStr.isEmpty()) {
                total - 1L
            } else {
                endStr.toLongOrNull()?.coerceAtMost(total - 1L) ?: return null
            }
            return start to end
        }
    }
}
