package dev.axlers.axle

import org.junit.Assert.assertEquals
import org.junit.Test

private fun planned(task: String, vararg waitsFor: String) =
    Planned(
        task,
        task.substringBefore('#'),
        task.substringAfter('#'),
        ".",
        false,
        waitsFor.toList(),
    )

private val tasks =
    listOf(
        planned("core#build"),
        planned("ui#build", "core#build"),
        planned("api#build", "core#build"),
        planned("web#build", "ui#build", "core#build"),
    )

class LayoutTest {
    @Test
    fun `puts each task one column after the longest chain it waits for`() {
        assertEquals(
            listOf(
                Triple("core#build", 0, 0),
                Triple("ui#build", 1, 0),
                Triple("api#build", 1, 1),
                Triple("web#build", 2, 0),
            ),
            layout(tasks).placed.map { Triple(it.task.task, it.column, it.row) },
        )
    }

    @Test
    fun `draws a line for each task waited for, and sizes the grid`() {
        val graph = layout(tasks)
        assertEquals(
            listOf(
                "core#build -> ui#build",
                "core#build -> api#build",
                "ui#build -> web#build",
                "core#build -> web#build",
            ),
            graph.lines.map { "${it.from.task.task} -> ${it.to.task.task}" },
        )
        assertEquals(3 to 2, graph.columns to graph.rows)
    }

    @Test
    fun `ignores tasks outside the graph and never loops`() {
        assertEquals(
            listOf(1, 0),
            layout(listOf(planned("a#x", "b#x", "gone#x"), planned("b#x", "a#x"))).placed.map {
                it.column
            },
        )
        assertEquals(0, layout(emptyList()).columns)
    }
}
