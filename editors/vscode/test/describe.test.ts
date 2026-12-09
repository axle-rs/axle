import { describe as group, expect, it } from 'vitest'

import {
    ago,
    cacheState,
    description,
    escapeMarkdown,
    seconds,
    summary,
    tooltip,
} from '../src/describe.ts'
import type { Rehearsed, Report } from '../src/model.ts'

const NOW = 1_800_000_000_000
const MINUTE = 60_000

const rehearsed = (cache: Rehearsed['cache'], lastRun: Rehearsed['lastRun'] = null): Rehearsed => ({
    task: 'web#build',
    package: 'web',
    script: 'build',
    folder: 'apps/web',
    persistent: false,
    waitsFor: [],
    command: ['pnpm', 'run', 'build'],
    hash: 'a'.repeat(64),
    cache,
    lastRun,
})

group('seconds', () => {
    it('matches how Axle prints a duration', () => {
        expect(seconds(3100)).toBe('3.1s')
        expect(seconds(65_000)).toBe('1m 5s')
    })
})

group('ago', () => {
    it('rounds down to the largest whole unit', () => {
        expect(ago(NOW - 10_000, NOW)).toBe('just now')
        expect(ago(NOW - 5 * MINUTE, NOW)).toBe('5 min ago')
        expect(ago(NOW - 150 * MINUTE, NOW)).toBe('2 h ago')
        expect(ago(NOW - 30 * 60 * MINUTE, NOW)).toBe('yesterday')
        expect(ago(NOW - 72 * 60 * MINUTE, NOW)).toBe('3 days ago')
    })

    it('treats a time in the future as now', () => {
        expect(ago(NOW + MINUTE, NOW)).toBe('just now')
    })
})

group('description', () => {
    const last = { at: NOW - 2 * 60 * MINUTE, durationMs: 3100, hash: 'a'.repeat(64) }

    it('says a task is cached and when it last ran', () => {
        expect(cacheState(rehearsed('hit', last))).toBe('cached')
        expect(description(rehearsed('hit', last), NOW)).toBe('cached · 3.1s, 2 h ago')
    })

    it('says only when a task that would run last ran', () => {
        expect(cacheState(rehearsed('miss', last))).toBe('changed')
        expect(description(rehearsed('miss', last), NOW)).toBe('3.1s, 2 h ago')
        expect(description(rehearsed('miss'), NOW)).toBe('')
    })

    it("knows nothing about a task Axle didn't plan", () => {
        expect(cacheState(undefined)).toBe('unknown')
        expect(cacheState(rehearsed('after-dependencies'))).toBe('waiting')
        expect(cacheState(rehearsed('off'))).toBe('uncached')
    })
})

const report = (...tasks: Report['tasks']): Report => ({ finishedAt: NOW, tasks })

group('summary', () => {
    it('counts tasks, cache hits and the time saved', () => {
        expect(
            summary(
                report(
                    { task: 'ui#build', status: 'cached', durationMs: 5, savedMs: 30_000 },
                    { task: 'web#build', status: 'cached', durationMs: 5, savedMs: 11_200 },
                    { task: 'api#build', status: 'passed', durationMs: 900, savedMs: null },
                ),
            ),
        ).toBe('$(check) 3 tasks, 2 cached, saved 41.2s')
    })

    it('names the task that failed', () => {
        expect(
            summary(
                report(
                    { task: 'ui#build', status: 'passed', durationMs: 5, savedMs: null },
                    { task: 'web#build', status: 'failed', durationMs: 5, savedMs: null },
                ),
            ),
        ).toBe('$(error) web#build failed')
    })

    it('says when the run was stopped, and leaves out tasks that never ran', () => {
        expect(
            summary(
                report(
                    { task: 'web#dev', status: 'stopped', durationMs: 5, savedMs: null },
                    { task: 'web#build', status: null, durationMs: null, savedMs: null },
                ),
            ),
        ).toBe('$(debug-stop) run stopped')
        expect(
            summary(report({ task: 'web#build', status: 'passed', durationMs: 5, savedMs: null })),
        ).toBe('$(check) 1 task')
    })
})

group('escapeMarkdown', () => {
    it('keeps names from turning into Markdown, links or HTML', () => {
        expect(escapeMarkdown('@acme/web#build')).toBe(String.raw`\@acme\/web\#build`)
        expect(escapeMarkdown('[run](command:x) <img src=x> *bold* `code`')).toBe(
            String.raw`\[run\]\(command\:x\) \<img src\=x\> \*bold\* \`code\``,
        )
        expect(escapeMarkdown('plain words 42')).toBe('plain words 42')
    })
})

group('tooltip', () => {
    it("starts with the task's name and description, then its command", () => {
        expect(
            tooltip(
                'web#build',
                { command: 'vite build', description: 'Builds the *site*' },
                'It is never cached.',
            ),
        ).toBe(
            String.raw`**web\#build**

Builds the \*site\*

` + '```sh\nvite build\n```\n\nIt is never cached.',
        )
        expect(tooltip('web#build', { command: null, description: null }, '')).toBe(
            String.raw`**web\#build**`,
        )
    })
})
