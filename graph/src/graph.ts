export const NODE_HEIGHT = 32

interface GraphNode {
    id: string
    kind: 'package' | 'project' | 'task' | 'persistentTask'
    affected: boolean
    x: number
    y: number
    width: number
}

export interface GraphData {
    title: string
    nodes: GraphNode[]
    edges: [number, number][]
    width: number
    height: number
    affected: boolean
}

type Direction = 'both' | 'dependencies' | 'dependents'

export interface View {
    x: number
    y: number
    width: number
    height: number
}

export interface Links {
    before: number[][]
    after: number[][]
}

export function links(data: GraphData): Links {
    const before: number[][] = data.nodes.map(() => [])
    const after: number[][] = data.nodes.map(() => [])
    for (const [from, to] of data.edges) {
        before[to]?.push(from)
        after[from]?.push(to)
    }
    return { before, after }
}

export function reach(start: number, next: number[][]): Set<number> {
    const seen = new Set([start])
    const waiting = [start]
    for (let node = waiting.pop(); node !== undefined; node = waiting.pop()) {
        for (const other of next[node] ?? []) {
            if (!seen.has(other)) {
                seen.add(other)
                waiting.push(other)
            }
        }
    }
    return seen
}

export function around(linked: Links, node: number, direction: Direction): Set<number> {
    const found = new Set([node])
    if (direction !== 'dependents') {
        for (const other of reach(node, linked.before)) {
            found.add(other)
        }
    }
    if (direction !== 'dependencies') {
        for (const other of reach(node, linked.after)) {
            found.add(other)
        }
    }
    return found
}

export function search(data: GraphData, text: string): number[] {
    const wanted = text.trim().toLowerCase()
    if (wanted === '') {
        return []
    }
    return data.nodes.flatMap((node, index) =>
        node.id.toLowerCase().includes(wanted) ? [index] : [],
    )
}

export interface State {
    focused: number | null
    direction: Direction
    hideOthers: boolean
    onlyAffected: boolean
}

export function visible(
    data: GraphData,
    linked: Links,
    state: State,
): { shown: Set<number>; lit: Set<number> } {
    const all = data.nodes.map((_, index) => index)
    const lit =
        state.focused === null ? new Set(all) : around(linked, state.focused, state.direction)
    const kept = all.filter(
        (index) =>
            (!state.hideOthers || lit.has(index)) &&
            (!state.onlyAffected || data.nodes[index]?.affected),
    )
    return { shown: new Set(kept), lit }
}

export function zoomed(view: View, factor: number, point: { x: number; y: number }): View {
    const scale = Math.min(Math.max(factor, 0.1), 10)
    return {
        x: point.x - (point.x - view.x) * scale,
        y: point.y - (point.y - view.y) * scale,
        width: view.width * scale,
        height: view.height * scale,
    }
}

export function panned(view: View, dx: number, dy: number): View {
    return { ...view, x: view.x - dx, y: view.y - dy }
}

export function framed(data: GraphData, nodes: Set<number>, margin: number): View {
    const placed = [...nodes].flatMap((index) => {
        const node = data.nodes[index]
        return node === undefined ? [] : [node]
    })
    if (placed.length === 0) {
        return { x: 0, y: 0, width: data.width, height: data.height }
    }
    const left = Math.min(...placed.map((node) => node.x)) - margin
    const top = Math.min(...placed.map((node) => node.y)) - margin
    const right = Math.max(...placed.map((node) => node.x + node.width)) + margin
    const bottom = Math.max(...placed.map((node) => node.y)) + NODE_HEIGHT + margin
    return { x: left, y: top, width: right - left, height: bottom - top }
}

export function nodeClass(node: GraphNode): string {
    return [
        'node',
        node.affected ? 'affected' : '',
        node.kind === 'persistentTask' ? 'persistent' : '',
    ]
        .filter(Boolean)
        .join(' ')
}
