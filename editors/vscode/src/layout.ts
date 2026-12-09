import type { Planned } from './model.ts'

type Placed = { task: Planned; column: number; row: number }

type Line = { from: Placed; to: Placed }

export type Layout = { placed: Placed[]; lines: Line[]; columns: number; rows: number }

export function layout(tasks: Planned[]): Layout {
    const byName = new Map(tasks.map((task) => [task.task, task]))
    const columns = new Map<string, number>()
    const column = (task: Planned, seen: Set<string>): number => {
        const known = columns.get(task.task)
        if (known !== undefined) return known
        seen.add(task.task)
        const before = task.waitsFor
            .map((name) => byName.get(name))
            .filter((found): found is Planned => found !== undefined && !seen.has(found.task))
            .map((found) => column(found, seen) + 1)
        const placed = Math.max(0, ...before)
        columns.set(task.task, placed)
        return placed
    }
    const rows = new Map<number, number>()
    const placed = tasks.map((task) => {
        const at = column(task, new Set())
        const row = rows.get(at) ?? 0
        rows.set(at, row + 1)
        return { task, column: at, row }
    })
    const found = new Map(placed.map((entry) => [entry.task.task, entry]))
    const lines = placed.flatMap((to) =>
        to.task.waitsFor
            .map((name) => found.get(name))
            .filter((from): from is Placed => from !== undefined)
            .map((from) => ({ from, to })),
    )
    return {
        placed,
        lines,
        columns: Math.max(0, ...placed.map((entry) => entry.column + 1)),
        rows: Math.max(0, ...rows.values()),
    }
}
