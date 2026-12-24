package com.mochyy.mochymusic.cast

import java.io.File
import java.util.concurrent.TimeUnit
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock

internal class GrowingWav(val file: File) {
    private val lock = ReentrantLock()
    private val moved = lock.newCondition()
    private var size = -1L
    private var ready = 0L
    private var over = false

    val total: Long get() = lock.withLock { size }

    fun begin(total: Long) = change { size = total }

    fun grownTo(bytes: Long) = change { ready = bytes }

    fun end() = change { over = true }

    fun awaitBegin(timeoutMs: Long): Boolean = wait(timeoutMs) { size >= 0L } && size > 0L

    fun readyAfter(position: Long, timeoutMs: Long): Long {
        wait(timeoutMs) { ready > position }
        return lock.withLock { (ready - position).coerceAtLeast(0L) }
    }

    private fun change(edit: () -> Unit) = lock.withLock {
        edit()
        moved.signalAll()
    }

    private fun wait(timeoutMs: Long, done: () -> Boolean): Boolean = lock.withLock {
        var left = TimeUnit.MILLISECONDS.toNanos(timeoutMs)
        while (!done() && !over && left > 0L) left = moved.awaitNanos(left)
        done()
    }
}
