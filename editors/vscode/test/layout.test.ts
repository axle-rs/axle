import { describe, expect, it } from 'vitest'

import { layout } from '../src/layout.ts'
import type { Planned } from '../src/model.ts'
import { page } from '../src/page.ts'

const planned = (task: string, waitsFor: string[] = []): Planned => ({
    task,
    package: task.split('#')[0] ?? task,
    script: task.split('#')[1] ?? task,
    folder: '.',
    persistent: false,
    waitsFor,
})

const tasks = [
    planned('core#build'),
    planned('ui#build', ['core#build']),
    planned('api#build', ['core#build']),
    planned('web#build', ['ui#build', 'core#build']),
]

describe('layout', () => {
    it('puts each task one column after the longest chain it waits for', () => {
        const placed = layout(tasks).placed.map(({ task, column, row }) => [task.task, column, row])
        expect(placed).toEqual([
            ['core#build', 0, 0],
            ['ui#build', 1, 0],
            ['api#build', 1, 1],
            ['web#build', 2, 0],
        ])
    })

    it('draws a line for each task waited for, and sizes the grid', () => {
        const graph = layout(tasks)
        expect(graph.lines.map(({ from, to }) => `${from.task.task} -> ${to.task.task}`)).toEqual([
            'core#build -> ui#build',
            'core#build -> api#build',
            'ui#build -> web#build',
            'core#build -> web#build',
        ])
        expect([graph.columns, graph.rows]).toEqual([3, 2])
    })

    it('ignores tasks outside the graph and never loops', () => {
        const graph = layout([planned('a#x', ['b#x', 'gone#x']), planned('b#x', ['a#x'])])
        expect(graph.placed.map(({ column }) => column)).toEqual([1, 0])
        expect(layout([]).columns).toBe(0)
    })
})

describe('page', () => {
    it('escapes task names and allows only its own script and styles', () => {
        const html = page('<build>', layout([planned('"evil"#<b>')]), 'n0nce', 'vscode-resource:')
        expect(html).not.toContain('<b>')
        expect(html).toContain('&#60;b&#62;')
        expect(html).toContain('&#34;evil&#34;')
        expect(html).toContain("default-src 'none'")
        expect(html).toContain("script-src 'nonce-n0nce'")
        expect(html.match(/<script /g)).toHaveLength(1)
    })

    it('places tasks from its stylesheet, since the policy blocks style attributes', () => {
        const html = page('build', layout(tasks), 'n0nce', 'vscode-resource:')
        expect(html).not.toContain('style=')
        expect(html).toContain('#task-0 { left: 0px; top: 0px; }')
        expect(html).toContain('#task-2 { left: 304px; top: 68px; }')
        expect(html).toContain('<div id="task-2" class="task" data-index="2"')
    })
})
