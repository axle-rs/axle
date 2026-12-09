import { sep } from 'node:path'

import { describe, expect, it } from 'vitest'

import { hosted, inside, listed, request, runArguments, tooOld } from '../src/generators.ts'

const page = `<!doctype html>
<html><head>
<meta
    http-equiv="Content-Security-Policy"
    content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'"
/>
</head><body>
<script id="form-data" type="application/json">{}</script>
<!-- HOST -->
<script type="module">start()</script>
</body></html>`

describe('the Generate form', () => {
    it('lets every script run only with the nonce, and adds the bridge to the extension', () => {
        const shown = hosted(page, 'abc', 'vscode-resource:')
        expect(shown).toContain(
            `content="default-src 'none'; style-src 'unsafe-inline' vscode-resource:; script-src 'nonce-abc';"`,
        )
        expect(shown).not.toContain("'unsafe-inline'\"")
        expect(shown).toContain('<script nonce="abc" id="form-data"')
        expect(shown).toContain('<script nonce="abc" type="module">start()</script>')
        expect(shown).toContain(
            'window.axleHost = { post: (message) => vscode.postMessage(message) }',
        )
        expect(shown).not.toContain('<!-- HOST -->')
    })

    it('runs only axle generate, with JSON, and as a dry run when asked', () => {
        const run = request({ kind: 'run', id: 3, dryRun: true, args: ['generate', 'ci'] })
        expect(run).toEqual({ kind: 'run', id: 3, dryRun: true, args: ['generate', 'ci'] })
        expect(run?.kind === 'run' && runArguments(run)).toEqual([
            'generate',
            'ci',
            '--dry-run',
            '--json',
        ])
        expect(
            runArguments({ kind: 'run', id: 4, dryRun: false, args: ['generate', 'ci'] }),
        ).toEqual(['generate', 'ci', '--json'])
        expect(
            request({ kind: 'run', id: 1, dryRun: true, args: ['run', 'build'] }),
        ).toBeUndefined()
        expect(request({ kind: 'run', id: 1, dryRun: true, args: ['generate', 3] })).toBeUndefined()
        expect(request({ kind: 'run', id: '1', dryRun: true, args: ['generate'] })).toBeUndefined()
        expect(request('generate')).toBeUndefined()
    })

    it('opens only files inside the repository', () => {
        expect(request({ kind: 'open', file: 'apps/web/a.ts' })).toEqual({
            kind: 'open',
            file: 'apps/web/a.ts',
        })
        expect(inside('apps/web/../a.ts')).toBe('apps' + sep + 'a.ts')
        expect(inside('../secret')).toBeUndefined()
        expect(inside('apps/../../secret')).toBeUndefined()
    })
})

describe('listed', () => {
    it('turns axle generate --json into a message for the form', () => {
        const generators = [{ name: 'vue:app' }]
        expect(listed({ generators, formatVersion: 1 })).toEqual({ kind: 'generators', generators })
    })

    it('ignores anything else', () => {
        expect(listed({ generators: 'none' })).toBeUndefined()
        expect(listed(null)).toBeUndefined()
    })
})

describe('adding a plugin', () => {
    it('takes only a plugin name', () => {
        expect(request({ kind: 'add', id: 4, plugin: 'react-router' })).toEqual({
            kind: 'add',
            id: 4,
            plugin: 'react-router',
        })
        expect(request({ kind: 'add', id: 4, plugin: '--name=x' })).toBeUndefined()
        expect(request({ kind: 'add', id: 4, plugin: '../evil' })).toBeUndefined()
        expect(request({ kind: 'add', plugin: 'vue' })).toBeUndefined()
    })
})

describe('tooOld', () => {
    it('spots an Axle without the Generate form', () => {
        expect(tooOld("Axle couldn't run: error: unexpected argument '--html' found")).toBe(true)
        expect(tooOld("Axle couldn't run: generator web:app wasn't found")).toBe(false)
    })
})
