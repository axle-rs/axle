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
:root { --page: hsl(240, 6%, 7%); --dots: hsl(240, 4%, 16%); --card: hsl(240, 5%, 11%); --raised: hsl(240, 5%, 15%); --line: hsl(240, 4%, 15%); --border: hsl(240, 4%, 22%); --edge: hsl(240, 4%, 34%); --text: hsl(240, 10%, 97%); --muted: hsl(240, 4%, 58%); --accent: hsl(256, 88%, 70%); --ring: hsla(256, 88%, 66%, 0.3); --shadow: 0 1px 2px hsla(0, 0%, 0%, 0.4); }
body.vscode-light, body.vscode-high-contrast-light { --page: hsl(240, 11%, 98.5%); --dots: hsl(240, 6%, 86%); --card: hsl(0, 0%, 100%); --raised: hsl(240, 8%, 95%); --line: hsl(240, 6%, 91%); --border: hsl(240, 6%, 85%); --edge: hsl(240, 5%, 72%); --text: hsl(240, 12%, 9%); --muted: hsl(240, 5%, 44%); --accent: hsl(258, 72%, 54%); --ring: hsla(258, 72%, 54%, 0.2); --shadow: 0 1px 3px hsla(240, 10%, 10%, 0.08); }
body { margin: 0; min-height: 100vh; background: var(--page) radial-gradient(var(--dots) 1px, transparent 1px) 0 0 / 20px 20px; color: var(--text); font: 13px/1.5 'Segoe UI Variable Text', 'Segoe UI', -apple-system, BlinkMacSystemFont, Inter, Roboto, sans-serif; -webkit-font-smoothing: antialiased; }
header { display: flex; align-items: center; gap: 10px; height: 48px; padding: 0 16px; border-bottom: 1px solid var(--line); background: var(--page); }
header svg { width: 16px; height: 16px; fill: none; stroke: var(--accent); stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
h1 { margin: 0; font-size: 13px; font-weight: 600; }
.slash { color: var(--border); }
.name { color: var(--muted); }
.count { margin-left: auto; font-size: 12px; color: var(--muted); }
.graph { position: relative; width: ${width}px; height: ${height}px; margin: 32px; }
.edges { position: absolute; inset: 0; overflow: visible; }
.edges path { fill: none; stroke: var(--edge); stroke-width: 1.5; stroke-linecap: round; stroke-linejoin: round; transition: stroke 0.12s; }
.edges g.lit path { stroke: var(--accent); stroke-width: 2; }
.task { position: absolute; width: ${WIDTH}px; height: ${HEIGHT}px; box-sizing: border-box; display: flex; align-items: center; border: 1px solid var(--border); border-radius: 8px; background: var(--card); box-shadow: var(--shadow); transition: border-color 0.12s, box-shadow 0.12s; }
.task:hover { border-color: var(--accent); box-shadow: 0 0 0 3px var(--ring); }
.task.persistent { border-style: dashed; }
button { border: 0; background: none; color: inherit; font: inherit; cursor: pointer; }
button:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
.open { flex: 1; min-width: 0; height: 100%; padding: 0 4px 0 14px; text-align: left; border-radius: 7px 0 0 7px; }
.open strong, .open span { display: block; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.open strong { font-weight: 600; }
.open span { font: 11.5px/1.5 'Cascadia Code', 'JetBrains Mono', ui-monospace, Menlo, Consolas, monospace; color: var(--muted); }
.run { display: grid; place-items: center; flex: none; width: 28px; height: 28px; margin-right: 10px; border-radius: 6px; color: var(--muted); }
.run svg { width: 14px; height: 14px; fill: currentColor; }
.task:hover .run { color: var(--accent); }
.run:hover { background: var(--raised); }
${positions}
</style>
</head>
<body>
<header>
<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="5" cy="6" r="2.5"/><circle cx="5" cy="18" r="2.5"/><circle cx="19" cy="12" r="2.5"/><path d="M7.5 6c5 0 4 6 9 6M7.5 18c5 0 4-6 9-6"/></svg>
<h1>Task graph</h1><span class="slash" aria-hidden="true">/</span><span class="name">${escape(name)}</span>
<span class="count">${String(graph.placed.length)} ${graph.placed.length === 1 ? 'task' : 'tasks'}</span>
</header>
<div class="graph">
<svg class="edges" width="${width}" height="${height}" aria-hidden="true">${lines}</svg>
${tasks}
</div>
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
