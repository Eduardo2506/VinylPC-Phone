package com.mochyy.mochymusic.link.send

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import com.mochyy.mochymusic.link.hostOf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import java.util.ArrayDeque

data class TvFound(val name: String?, val host: String, val ready: Boolean, val needsCode: Boolean)

private const val RemoteService = "_androidtvremote2._tcp"
private const val OpenDebug = "_adb._tcp"
private const val CodeDebug = "_adb-tls-connect._tcp"
private const val Tries = 3

fun findTvs(context: Context): Flow<List<TvFound>> = callbackFlow {
    class Seen(var name: String? = null, var isTv: Boolean = false, var needsCode: Boolean = false)

    class Waiting(val kind: String, val info: NsdServiceInfo, val tries: Int)

    val nsd = context.getSystemService(Context.NSD_SERVICE) as NsdManager
    val seen = LinkedHashMap<String, Seen>()
    val waiting = ArrayDeque<Waiting>()
    var resolving = false

    fun resolveNext() {
        val turn = synchronized(waiting) {
            if (resolving) return
            waiting.pollFirst()?.also { resolving = true } ?: return
        }

        fun finish(again: Boolean) {
            synchronized(waiting) {
                resolving = false
                if (again && turn.tries < Tries) waiting.addLast(Waiting(turn.kind, turn.info, turn.tries + 1))
            }
            resolveNext()
        }

        @Suppress("DEPRECATION")
        val started = runCatching {
            nsd.resolveService(turn.info, object : NsdManager.ResolveListener {
                override fun onResolveFailed(info: NsdServiceInfo, error: Int) = finish(again = true)

                override fun onServiceResolved(info: NsdServiceInfo) {
                    val host = hostOf(info)
                    if (host != null) {
                        synchronized(seen) {
                            val tv = seen.getOrPut(host) { Seen() }
                            when (turn.kind) {
                                RemoteService -> {
                                    tv.isTv = true
                                    tv.name = info.serviceName.replace("\\032", " ").replace("\\", "")
                                }
                                OpenDebug -> tv.isTv = true
                                CodeDebug -> tv.needsCode = true
                            }
                        }
                    }
                    finish(again = false)
                }
            })
        }.isSuccess
        if (!started) synchronized(waiting) { resolving = false }
    }

    val listeners = listOf(RemoteService, OpenDebug, CodeDebug).mapNotNull { kind ->
        val listener = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(type: String) = Unit
            override fun onDiscoveryStopped(type: String) = Unit
            override fun onStartDiscoveryFailed(type: String, error: Int) = Unit
            override fun onStopDiscoveryFailed(type: String, error: Int) = Unit
            override fun onServiceLost(info: NsdServiceInfo) = Unit
            override fun onServiceFound(info: NsdServiceInfo) {
                synchronized(waiting) { waiting.addLast(Waiting(kind, info, 1)) }
                resolveNext()
            }
        }
        listener.takeIf { runCatching { nsd.discoverServices(kind, NsdManager.PROTOCOL_DNS_SD, it) }.isSuccess }
    }

    launch(Dispatchers.IO) {
        while (isActive) {
            val around = synchronized(seen) { seen.filterValues { it.isTv }.map { (host, tv) -> TvFound(tv.name, host, ready = false, needsCode = tv.needsCode) } }
            send(around.map { tv -> TvDebug.answers(tv.host).let { ready -> tv.copy(ready = ready, needsCode = tv.needsCode && !ready) } })
            delay(if (around.isEmpty()) 700 else 2_500)
        }
    }
    awaitClose { listeners.forEach { runCatching { nsd.stopServiceDiscovery(it) } } }
}
