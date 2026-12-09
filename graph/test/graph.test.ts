import assert from 'node:assert/strict'

import { test } from 'vitest'

import {
    around,
    framed,
    links,
    nodeClass,
    panned,
    reach,
    search,
    visible,
    zoomed,
} from '../src/graph.ts'
import type { GraphData } from '../src/graph.ts'

const data: GraphData = {
    title: 'test',
    width: 600,
    height: 200,
    affected: true,
    nodes: [
        {
            id: '@acme/core',
            kind: 'package',
            affected: true,
            x: 24,
            y: 24,
            width: 100,
        },
        {
            id: '@acme/ui',
            kind: 'package',
            affected: true,
            x: 220,
            y: 24,
            width: 100,
        },
        {
            id: '@acme/web',
            kind: 'package',
            affected: false,
            x: 416,
            y: 24,
            width: 100,
        },
        { id: 'docs', kind: 'project', affected: false, x: 24, y: 72, width: 80 },
    ],
    edges: [
        [0, 1],
        [1, 2],
    ],
}

test('finds what each node depends on and what depends on it', () => {
    const linked = links(data)
    assert.deepEqual(linked.before, [[], [0], [1], []])
    assert.deepEqual(linked.after, [[1], [2], [], []])
    assert.deepEqual(
        [...reach(2, linked.before)].toSorted((left, right) => left - right),
        [0, 1, 2],
    )
})

test('focuses on dependencies, dependents or both', () => {
    const linked = links(data)
    assert.deepEqual(
        [...around(linked, 1, 'both')].toSorted((left, right) => left - right),
        [0, 1, 2],
    )
    assert.deepEqual(
        [...around(linked, 1, 'dependencies')].toSorted((left, right) => left - right),
        [0, 1],
    )
    assert.deepEqual(
        [...around(linked, 1, 'dependents')].toSorted((left, right) => left - right),
        [1, 2],
    )
    assert.deepEqual([...around(linked, 3, 'both')], [3])
})

test('searches names without regard to case', () => {
    assert.deepEqual(search(data, 'ACME'), [0, 1, 2])
    assert.deepEqual(search(data, ' web '), [2])
    assert.deepEqual(search(data, ''), [])
})

test('hides the rest and shows only affected nodes when asked', () => {
    const linked = links(data)
    const state = {
        focused: 0,
        direction: 'dependents' as const,
        hideOthers: false,
        onlyAffected: false,
    }
    assert.equal(visible(data, linked, state).shown.size, 4)
    assert.deepEqual([...visible(data, linked, { ...state, hideOthers: true }).shown], [0, 1, 2])
    assert.deepEqual(
        [...visible(data, linked, { ...state, focused: null, onlyAffected: true }).shown],
        [0, 1],
    )
})

test('zooms around a point, pans and frames nodes', () => {
    const view = { x: 0, y: 0, width: 100, height: 50 }
    assert.deepEqual(zoomed(view, 0.5, { x: 50, y: 25 }), { x: 25, y: 12.5, width: 50, height: 25 })
    assert.deepEqual(panned(view, 10, -5), { x: -10, y: 5, width: 100, height: 50 })
    assert.deepEqual(framed(data, new Set([1, 2]), 10), { x: 210, y: 14, width: 316, height: 52 })
    assert.deepEqual(framed(data, new Set(), 10), { x: 0, y: 0, width: 600, height: 200 })
})

test('marks affected nodes and tasks that keep running', () => {
    const node = { id: 'web#dev', affected: false, x: 0, y: 0, width: 80 }
    assert.equal(nodeClass({ ...node, kind: 'task' }), 'node')
    assert.equal(nodeClass({ ...node, kind: 'persistentTask' }), 'node persistent')
    assert.equal(nodeClass({ ...node, kind: 'task', affected: true }), 'node affected')
})
