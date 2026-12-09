package dev.axlers.axle

data class Placed(val task: Planned, val column: Int, val row: Int)

data class Line(val from: Placed, val to: Placed)

data class Layout(val placed: List<Placed>, val lines: List<Line>, val columns: Int, val rows: Int)

fun layout(tasks: List<Planned>): Layout {
    val byName = tasks.associateBy { it.task }
    val columns = mutableMapOf<String, Int>()
    fun column(task: Planned, seen: MutableSet<String>): Int {
        columns[task.task]?.let {
            return it
        }
        seen += task.task
        val placed =
            task.waitsFor
                .mapNotNull { byName[it] }
                .filter { it.task !in seen }
                .maxOfOrNull { column(it, seen) + 1 } ?: 0
        columns[task.task] = placed
        return placed
    }
    val rows = mutableMapOf<Int, Int>()
    val placed = tasks.map { task ->
        val at = column(task, mutableSetOf())
        val row = rows.getOrDefault(at, 0)
        rows[at] = row + 1
        Placed(task, at, row)
    }
    val found = placed.associateBy { it.task.task }
    val lines = placed.flatMap { to ->
        to.task.waitsFor.mapNotNull { found[it] }.map { Line(it, to) }
    }
    return Layout(
        placed,
        lines,
        placed.maxOfOrNull { it.column + 1 } ?: 0,
        rows.values.maxOrNull() ?: 0,
    )
}
