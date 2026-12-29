import type { Layout } from './layout.ts'

const WIDTH = 232
const HEIGHT = 52
const GAP_X = 72
const GAP_Y = 16
const ARROW = 5

const escape = (text: string) =>
    text.replaceAll(/[&<>"']/g, (character) => `&#${String(character.codePointAt(0))};`)

const x = (column: number) => column * (WIDTH + GAP_X)
const y = (row: number) => row * (HEIGHT + GAP_Y)

export type Message = { kind: 'open' | 'run'; task: string }

export function page(name: string, graph: Layout, nonce: string, source: string): string {
    const width = Math.max(WIDTH, x(graph.columns) - GAP_X)
    const height = Math.max(HEIGHT, y(graph.rows) - GAP_Y)
    const lines = graph.lines
        .map(({ from, to }) => {
            const startX = x(from.column) + WIDTH
            const startY = y(from.row) + HEIGHT / 2
            const endX = x(to.column) - 1
            const endY = y(to.row) + HEIGHT / 2
            const middle = (startX + endX) / 2
            const ends = `${String(graph.placed.indexOf(from))} ${String(graph.placed.indexOf(to))}`
            return `<g data-ends="${ends}"><path d="M${startX},${startY} C${middle},${startY} ${middle},${endY} ${endX},${endY}"/><path d="M${endX - ARROW},${endY - ARROW} L${endX},${endY} L${endX - ARROW},${endY + ARROW}"/></g>`
        })
        .join('')
    const positions = graph.placed
        .map(
            ({ column, row }, index) =>
                `#task-${index} { left: ${x(column)}px; top: ${y(row)}px; }`,
        )
        .join('\n')
    const tasks = graph.placed
        .map(({ task }, index) => {
            const label = escape(task.task)
            const kind = task.persistent ? ' persistent' : ''
            return `<div id="task-${index}" class="task${kind}" data-index="${index}" title="${label}">
<button class="open" data-kind="open" data-task="${label}"><strong>${escape(task.package)}</strong><span>${escape(task.script)}</span></button>
<button class="run" data-kind="run" data-task="${label}" aria-label="Run ${label}"><svg viewBox="0 0 16 16" aria-hidden="true"><path d="M5 3.5v9l7-4.5z"/></svg></button>
</div>`
        })
        .join('\n')
    return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'nonce-${nonce}' ${source}; script-src 'nonce-${nonce}';">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Axle: ${escape(name)}</title>
<style nonce="${nonce}">
:root { color-scheme: light; --page: hsl(240, 5%, 97%); --panel: hsl(0, 0%, 100%); --raised: hsl(240, 5%, 96%); --line: hsl(240, 6%, 93%); --border: hsl(240, 6%, 86%); --text: hsl(240, 6%, 4%); --muted: hsl(240, 5%, 44%); --mono: 'JetBrains Mono', 'Cascadia Code', ui-monospace, Menlo, Consolas, monospace; }
body { display: grid; grid-template-rows: auto 1fr; height: 100vh; margin: 0; padding: 0; background: var(--page); color: var(--text); font: 14px/1.5 Inter, ui-sans-serif, system-ui, sans-serif; -webkit-font-smoothing: antialiased; }
header { display: flex; align-items: center; gap: 10px; height: 60px; padding: 0 20px; border-bottom: 1px solid var(--line); background: var(--panel); }
header svg { width: 22px; height: 22px; }
h1 { margin: 0; font-size: 15px; font-weight: 600; letter-spacing: -0.01em; }
.slash { color: var(--border); }
.name, .count { color: var(--muted); }
.count { margin-left: auto; font-size: 13px; }
main { min-height: 0; margin: 20px; overflow: auto; border: 1px solid var(--line); border-radius: 18px; background: var(--panel); }
.graph { position: relative; width: ${width}px; height: ${height}px; margin: 32px; }
.edges { position: absolute; inset: 0; overflow: visible; }
.edges path { fill: none; stroke: var(--border); stroke-width: 1.5; stroke-linecap: round; stroke-linejoin: round; transition: stroke 0.15s; }
.edges g.lit path { stroke: var(--text); }
.task { position: absolute; width: ${WIDTH}px; height: ${HEIGHT}px; box-sizing: border-box; display: flex; align-items: center; border: 1.5px solid var(--border); border-radius: 10px; background: var(--panel); transition: border-color 0.15s; }
.task:hover { border-color: var(--text); }
.task.persistent { border-style: dashed; }
button { border: 0; background: none; color: inherit; font: inherit; cursor: pointer; }
button:focus-visible { outline: 2px solid var(--text); outline-offset: -2px; }
.open { flex: 1; min-width: 0; height: 100%; padding: 0 4px 0 14px; text-align: left; border-radius: 9px 0 0 9px; }
.open strong, .open span { display: block; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.open strong { font-weight: 600; }
.open span { font: 12px/1.5 var(--mono); color: var(--muted); }
.run { display: grid; place-items: center; flex: none; width: 28px; height: 28px; margin-right: 10px; border-radius: 6px; color: var(--muted); transition: background-color 0.15s, color 0.15s; }
.run svg { width: 14px; height: 14px; fill: currentColor; }
.task:hover .run { color: var(--text); }
.run:hover { background: var(--raised); }
${positions}
</style>
</head>
<body>
<header>
<svg viewBox="0 0 40 40" aria-hidden="true"><g fill="currentColor" stroke="currentColor" stroke-width="3.2"><path d="M11 11C19 11 19 20 25 20M11 29C19 29 19 20 25 20" fill="none" stroke-linecap="round"/><circle cx="9" cy="11" r="5.8" stroke="none"/><circle cx="9" cy="29" r="5.8" stroke="none"/><circle cx="31" cy="20" r="5.6" fill="none"/><circle cx="31" cy="20" r="1.8" stroke="none"/></g></svg>
<h1>Task graph</h1><span class="slash" aria-hidden="true">/</span><span class="name">${escape(name)}</span>
<span class="count">${String(graph.placed.length)} ${graph.placed.length === 1 ? 'task' : 'tasks'}</span>
</header>
<main>
<div class="graph">
<svg class="edges" width="${width}" height="${height}" aria-hidden="true">${lines}</svg>
${tasks}
</div>
</main>
<script nonce="${nonce}">
const vscode = acquireVsCodeApi()
document.addEventListener('click', (event) => {
    const button = event.target.closest('button')
    if (button) vscode.postMessage({ kind: button.dataset.kind, task: button.dataset.task })
})
const light = (index) => {
    for (const edge of document.querySelectorAll('.edges g')) {
        edge.classList.toggle('lit', index !== undefined && edge.dataset.ends.split(' ').includes(index))
    }
}
for (const task of document.querySelectorAll('.task')) {
    task.addEventListener('mouseenter', () => light(task.dataset.index))
    task.addEventListener('mouseleave', () => light(undefined))
}
</script>
</body>
</html>`
}
