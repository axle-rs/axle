import { NODE_HEIGHT, framed, links, nodeClass, panned, search, visible, zoomed } from './graph.ts'
import type { GraphData, State, View } from './graph.ts'

const SVG = 'http://www.w3.org/2000/svg'
const MARGIN = 24
const CLOSEST = 1.25

function find<T extends Element>(selector: string, type: new () => T): T {
    const found = document.querySelector(selector)
    if (!(found instanceof type)) {
        throw new TypeError(`the page has no ${selector}`)
    }
    return found
}

function shape(name: string, attributes: Record<string, string | number>): SVGElement {
    const element = document.createElementNS(SVG, name)
    for (const [key, value] of Object.entries(attributes)) {
        element.setAttribute(key, String(value))
    }
    return element
}

function start() {
    const data = JSON.parse(find('#graph-data', HTMLScriptElement).textContent) as GraphData
    const linked = links(data)
    const svg = find('#graph', SVGSVGElement)
    const query = find('#search', HTMLInputElement)
    const direction = find('#direction', HTMLSelectElement)
    const hideOthers = find('#hide-others', HTMLInputElement)
    const onlyAffected = find('#only-affected', HTMLInputElement)
    const status = find('#status', HTMLElement)
    find('#title', HTMLElement).textContent = data.title
    document.title = data.title
    find('#affected-option', HTMLElement).hidden = !data.affected

    const state: State = {
        focused: null,
        direction: 'both',
        hideOthers: false,
        onlyAffected: false,
    }
    const roomy = (box: View): View => {
        const page = svg.getBoundingClientRect()
        const width = Math.max(box.width, page.width / CLOSEST)
        const height = Math.max(box.height, page.height / CLOSEST)
        return {
            x: box.x - (width - box.width) / 2,
            y: box.y - (height - box.height) / 2,
            width,
            height,
        }
    }
    const whole = () => roomy({ x: 0, y: 0, width: data.width, height: data.height })
    let view = whole()

    const edges = data.edges.map(([from, to]) => {
        const source = data.nodes[from]
        const target = data.nodes[to]
        if (source === undefined || target === undefined) {
            return shape('path', {})
        }
        const x1 = source.x + source.width
        const y1 = source.y + NODE_HEIGHT / 2
        const x2 = target.x
        const y2 = target.y + NODE_HEIGHT / 2
        const bend = Math.max(x2 - x1, 0) / 2
        const path = shape('path', {
            class: 'edge',
            d: `M${x1},${y1} C${x1 + bend},${y1} ${x2 - bend},${y2} ${x2},${y2}`,
            'marker-end': 'url(#arrow)',
        })
        svg.append(path)
        return path
    })
    const nodes = data.nodes.map((node, index) => {
        const group = shape('g', { class: nodeClass(node), tabindex: 0 })
        const title = shape('title', {})
        title.textContent = node.id
        const label = shape('text', {
            x: node.x + 12,
            y: node.y + NODE_HEIGHT / 2,
            'dominant-baseline': 'middle',
        })
        label.textContent = node.id
        group.append(
            title,
            shape('rect', { x: node.x, y: node.y, width: node.width, height: NODE_HEIGHT, rx: 8 }),
            label,
        )
        group.addEventListener('click', (event) => {
            event.stopPropagation()
            focus(state.focused === index ? null : index)
        })
        group.addEventListener('keydown', (event) => {
            if (event instanceof KeyboardEvent && (event.key === 'Enter' || event.key === ' ')) {
                event.preventDefault()
                focus(index)
            }
        })
        svg.append(group)
        return group
    })

    function show() {
        svg.setAttribute('viewBox', `${view.x} ${view.y} ${view.width} ${view.height}`)
    }

    function draw() {
        const { shown, lit } = visible(data, linked, state)
        const matches = new Set(search(data, query.value))
        for (const [index, group] of nodes.entries()) {
            group.classList.toggle('hidden', !shown.has(index))
            group.classList.toggle('dim', !lit.has(index))
            group.classList.toggle('focused', state.focused === index)
            group.classList.toggle('match', matches.has(index))
        }
        for (const [index, [from, to]] of data.edges.entries()) {
            const edge = edges[index]
            edge?.classList.toggle('hidden', !shown.has(from) || !shown.has(to))
            edge?.classList.toggle('dim', !lit.has(from) || !lit.has(to))
        }
        const focused = state.focused === null ? undefined : data.nodes[state.focused]
        status.textContent =
            focused === undefined
                ? `Showing ${shown.size} of ${data.nodes.length}. Click one to see what it's connected to.`
                : `${focused.id} is connected to ${lit.size - 1}. Click it again or press Esc to go back.`
    }

    function focus(index: number | null) {
        state.focused = index
        draw()
        if (index !== null) {
            view = roomy(framed(data, visible(data, linked, state).lit, MARGIN))
            show()
        }
    }

    query.addEventListener('input', draw)
    query.addEventListener('keydown', (event) => {
        if (event.key === 'Enter') {
            const [first] = search(data, query.value)
            if (first !== undefined) focus(first)
        }
    })
    direction.addEventListener('change', () => {
        const chosen = direction.value
        state.direction = chosen === 'dependencies' || chosen === 'dependents' ? chosen : 'both'
        focus(state.focused)
    })
    hideOthers.addEventListener('change', () => {
        state.hideOthers = hideOthers.checked
        draw()
    })
    onlyAffected.addEventListener('change', () => {
        state.onlyAffected = onlyAffected.checked
        draw()
    })
    find('#reset', HTMLButtonElement).addEventListener('click', () => {
        query.value = ''
        view = whole()
        show()
        focus(null)
    })
    document.addEventListener('keydown', (event) => {
        if (event.key === 'Escape') focus(null)
    })
    let dragged = false
    svg.addEventListener('click', () => {
        if (!dragged) focus(null)
        dragged = false
    })

    function point(event: MouseEvent) {
        const screen = svg.getScreenCTM()
        if (screen === null) {
            return { x: view.x, y: view.y }
        }
        const found = new DOMPoint(event.clientX, event.clientY).matrixTransform(screen.inverse())
        return { x: found.x, y: found.y }
    }
    svg.addEventListener(
        'wheel',
        (event) => {
            event.preventDefault()
            view = zoomed(view, Math.exp(event.deltaY / 500), point(event))
            show()
        },
        { passive: false },
    )
    let dragging: { x: number; y: number } | null = null
    svg.addEventListener('pointerdown', (event) => {
        if (event.target === svg) {
            dragging = { x: event.clientX, y: event.clientY }
            dragged = false
            svg.setPointerCapture(event.pointerId)
        }
    })
    svg.addEventListener('pointermove', (event) => {
        if (dragging !== null) {
            const scale = 1 / (svg.getScreenCTM()?.a ?? 1)
            dragged = true
            view = panned(
                view,
                (event.clientX - dragging.x) * scale,
                (event.clientY - dragging.y) * scale,
            )
            dragging = { x: event.clientX, y: event.clientY }
            show()
        }
    })
    for (const released of ['pointerup', 'pointercancel']) {
        svg.addEventListener(released, () => {
            dragging = null
        })
    }

    show()
    draw()
}

start()
