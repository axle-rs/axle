import assert from 'node:assert/strict'

import { test } from 'vitest'

import { details, duration, rows, shown, totals } from '../src/inspector.ts'
import type { Inputs, Report } from '../src/inspector.ts'

const inputs: Inputs = {
    command: 'vite build',
    variant: null,
    files: { 'src/main.ts': 'a1', 'index.html': 'b2' },
    env: ['NODE_ENV'],
    dependencies: { 'ui#build': 'def' },
    arguments: ['--mode', 'production'],
}

const report: Report = {
    title: 'axle run build',
    version: '1.0.0',
    startedAt: 1_000,
    finishedAt: 5_000,
    tasks: [
        {
            task: 'web#build',
            folder: 'apps/web',
            hash: 'abc',
            status: 'passed',
            durationMs: 3_000,
            savedMs: null,
            startMs: 1_000,
            endMs: 4_000,
            inputs,
        },
        {
            task: 'ui#build',
            folder: 'packages/ui',
            hash: 'def',
            status: 'cached',
            durationMs: 20,
            savedMs: 61_000,
            startMs: 0,
            endMs: 20,
            inputs: null,
        },
        {
            task: 'docs#build',
            folder: 'apps/docs',
            hash: null,
            status: null,
            durationMs: null,
            savedMs: null,
            startMs: null,
            endMs: null,
            inputs: null,
        },
    ],
}

test('writes durations the way people read them', () => {
    assert.equal(duration(null), '')
    assert.equal(duration(850), '850 ms')
    assert.equal(duration(2_400), '2.4 s')
    assert.equal(duration(65_000), '1 min 5 s')
})

test('orders tasks by when they started, with bars as parts of the run', () => {
    const found = rows(report)
    assert.deepEqual(
        found.map((row) => [row.task.task, row.status, row.left, row.width]),
        [
            ['ui#build', 'cached', 0, 0.5],
            ['web#build', 'passed', 25, 75],
            ['docs#build', 'skipped', 0, 0],
        ],
    )
})

test('sums up the run', () => {
    assert.equal(totals(report), '1 passed · 1 cached · 1 skipped · took 4.0 s · saved 1 min 1 s')
})

test('filters by name and status', () => {
    const [ui, web] = rows(report)
    assert.ok(ui && web)
    assert.equal(shown(ui, ' UI', ''), true)
    assert.equal(shown(ui, '', 'cached'), true)
    assert.equal(shown(web, '', 'cached'), false)
    assert.equal(shown(web, 'docs', ''), false)
})

test('describes what went into a task', () => {
    const [web, , docs] = report.tasks
    assert.ok(web && docs)
    assert.deepEqual(details(web), [
        ['Folder', 'apps/web'],
        ['Hash', 'abc'],
        ['Command', 'vite build --mode production'],
        ['Input files', '2 files: src/main.ts, index.html'],
        ['Environment variables', 'NODE_ENV'],
        ['Waits for', 'ui#build'],
    ])
    assert.deepEqual(details(docs), [
        ['Folder', 'apps/docs'],
        ['Hash', 'none'],
    ])
})
