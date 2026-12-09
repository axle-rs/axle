package dev.axlers.axle

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

private const val NOW = 1_800_000_000_000L
private const val MINUTE = 60_000L

private fun rehearsed(cache: String, lastRun: LastRun? = null) =
    Rehearsed(
        "web#build",
        "web",
        "build",
        "apps/web",
        false,
        emptyList(),
        "a".repeat(64),
        cache,
        lastRun,
    )

class DescribeTest {
    @Test
    fun `matches how Axle prints a duration`() {
        assertEquals("3.1s", seconds(3100))
        assertEquals("1m 5s", seconds(65_000))
    }

    @Test
    fun `rounds down to the largest whole unit`() {
        assertEquals("just now", ago(NOW - 10_000, NOW))
        assertEquals("5 min ago", ago(NOW - 5 * MINUTE, NOW))
        assertEquals("2 h ago", ago(NOW - 150 * MINUTE, NOW))
        assertEquals("yesterday", ago(NOW - 30 * 60 * MINUTE, NOW))
        assertEquals("3 days ago", ago(NOW - 72 * 60 * MINUTE, NOW))
        assertEquals("just now", ago(NOW + MINUTE, NOW))
    }

    @Test
    fun `says a task is cached and when it last ran`() {
        val last = LastRun(NOW - 120 * MINUTE, 3100, "a".repeat(64))
        assertEquals(CacheState.CACHED, cacheState(rehearsed("hit", last)))
        assertEquals("cached · 3.1s, 2 h ago", description(rehearsed("hit", last), NOW))
        assertEquals(CacheState.CHANGED, cacheState(rehearsed("miss", last)))
        assertEquals("3.1s, 2 h ago", description(rehearsed("miss", last), NOW))
        assertEquals("", description(rehearsed("miss"), NOW))
    }

    @Test
    fun `knows nothing about a task Axle didn't plan`() {
        assertEquals(CacheState.UNKNOWN, cacheState(null))
        assertEquals(CacheState.WAITING, cacheState(rehearsed("after-dependencies")))
        assertEquals(CacheState.UNCACHED, cacheState(rehearsed("off")))
    }

    @Test
    fun `escapes repository text shown in tooltips`() {
        assertEquals(
            "<html>&lt;html&gt;&lt;b&gt;echo&lt;/b&gt; &amp; exit<br>It is never cached.</html>",
            html(listOf("<html><b>echo</b> & exit", "It is never cached.")),
        )
        assertNull(html(emptyList()))
    }

    @Test
    fun `starts a task's tooltip with its description`() {
        val task = Task("build", "vite build", false, true, null, "Builds the site for production")
        assertEquals(
            "<html>Builds the site for production<br>vite build<br>It is never cached.</html>",
            tooltip(task, CacheState.UNCACHED),
        )
        assertEquals(
            "<html>vite build</html>",
            tooltip(task.copy(description = null), CacheState.UNKNOWN),
        )
    }
}
