import { details, duration, rows, shown, totals } from './inspector.ts'
import type { Report, Row } from './inspector.ts'

function find<T extends Element>(selector: string, type: new () => T): T {
    const found = document.querySelector(selector)
    if (!(found instanceof type)) {
        throw new TypeError(`the page has no ${selector}`)
    }
    return found
}

function element(name: string, text: string, className = ''): HTMLElement {
    const made = document.createElement(name)
    made.textContent = text
    if (className) made.className = className
    return made
}

function start() {
    const report = JSON.parse(find('#run-data', HTMLScriptElement).textContent) as Report
    const body = find('#tasks', HTMLTableSectionElement)
    const query = find('#search', HTMLInputElement)
    const status = find('#status', HTMLSelectElement)
    const panel = find('#details', HTMLElement)
    const all = rows(report)
    find('#title', HTMLElement).textContent = report.title
    find('#totals', HTMLElement).textContent = totals(report)
    document.title = `${report.title} · Axle`

    const choose = (row: Row) => {
        for (const line of body.rows) line.setAttribute('aria-selected', 'false')
        panel.replaceChildren(element('h2', row.task.task))
        const list = document.createElement('dl')
        for (const [name, value] of details(row.task)) {
            list.append(element('dt', name), element('dd', value))
        }
        panel.append(list)
        panel.hidden = false
    }

    const draw = () => {
        body.replaceChildren()
        for (const row of all.filter((candidate) => shown(candidate, query.value, status.value))) {
            const line = document.createElement('tr')
            line.setAttribute('aria-selected', 'false')
            line.tabIndex = 0
            const track = element('div', '', 'track')
            const bar = element('div', '', `bar ${row.status}`)
            bar.style.left = `${row.left}%`
            bar.style.width = `${row.width}%`
            bar.title = `${row.task.task}: ${duration(row.task.durationMs)}`
            track.append(bar)
            const timeline = document.createElement('td')
            timeline.append(track)
            line.append(
                element('td', row.task.task, 'task'),
                element('td', row.status, `status ${row.status}`),
                element('td', duration(row.task.durationMs)),
                element('td', duration(row.task.savedMs)),
                timeline,
            )
            const pick = () => {
                choose(row)
                line.setAttribute('aria-selected', 'true')
            }
            line.addEventListener('click', pick)
            line.addEventListener('keydown', (event) => {
                if (event.key === 'Enter') pick()
            })
            body.append(line)
        }
    }

    query.addEventListener('input', draw)
    status.addEventListener('change', draw)
    draw()
}

start()
