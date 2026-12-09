package dev.axlers.axle

import com.intellij.openapi.util.text.StringUtil

private const val MINUTE = 60_000L
private const val HOUR = 60 * MINUTE
private const val DAY = 24 * HOUR

enum class CacheState(val tooltip: String) {
    CACHED("Its inputs haven't changed, so it would come from the cache."),
    CHANGED("Its inputs changed since it last ran, so it would run."),
    WAITING("Whether it would come from the cache depends on what the tasks it waits for produce."),
    UNCACHED("It is never cached."),
    UNKNOWN(""),
}

fun seconds(ms: Long): String {
    val whole = ms / 1000
    return if (whole >= 60) "${whole / 60}m ${whole % 60}s"
    else "%.1fs".format(java.util.Locale.ROOT, ms / 1000.0)
}

fun ago(at: Long, now: Long): String {
    val passed = maxOf(0, now - at)
    return when {
        passed < MINUTE -> "just now"
        passed < HOUR -> "${passed / MINUTE} min ago"
        passed < DAY -> "${passed / HOUR} h ago"
        passed / DAY == 1L -> "yesterday"
        else -> "${passed / DAY} days ago"
    }
}

fun cacheState(rehearsed: Rehearsed?): CacheState =
    when (rehearsed?.cache) {
        "hit" -> CacheState.CACHED
        "miss" -> CacheState.CHANGED
        "after-dependencies" -> CacheState.WAITING
        "off" -> CacheState.UNCACHED
        else -> CacheState.UNKNOWN
    }

fun lastRun(rehearsed: Rehearsed?, now: Long): String {
    val last = rehearsed?.lastRun ?: return ""
    return "${seconds(last.durationMs)}, ${ago(last.at, now)}"
}

fun description(rehearsed: Rehearsed?, now: Long): String {
    val ran = lastRun(rehearsed, now)
    return if (cacheState(rehearsed) == CacheState.CACHED)
        listOf("cached", ran).filter { it.isNotEmpty() }.joinToString(" · ")
    else ran
}

fun html(lines: List<String>): String? =
    lines
        .takeIf { it.isNotEmpty() }
        ?.joinToString("<br>", "<html>", "</html>") { StringUtil.escapeXmlEntities(it) }

fun tooltip(task: Task, cache: CacheState): String? =
    html(listOfNotNull(task.description, task.command, cache.tooltip.ifEmpty { null }))
