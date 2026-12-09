import { describe, expect, it } from 'vitest'

import { packageManager, needsSetup, readManifest, steps } from '../src/setup.ts'

describe('readManifest', () => {
    it('keeps the fields it understands', () => {
        expect(
            readManifest('{ "packageManager": "pnpm@10.0.0", "devDependencies": { "vite": "7" } }'),
        ).toEqual({ packageManager: 'pnpm@10.0.0', devDependencies: { vite: '7' } })
    })

    it('leaves out fields of the wrong shape, so a strange package.json cannot break set up', () => {
        const manifest = readManifest('{ "packageManager": 4, "dependencies": ["vite"] }')
        expect(manifest).toEqual({})
        expect(packageManager(manifest ?? {}, ['yarn.lock'])).toBe('yarn')
        expect(readManifest('null')).toBeUndefined()
        expect(readManifest('[]')).toBeUndefined()
    })
})

describe('manager', () => {
    it('takes the packageManager field first', () => {
        expect(packageManager({ packageManager: 'yarn@4.9.0' }, ['pnpm-lock.yaml'])).toBe('yarn')
    })

    it('otherwise goes by the lockfile, and defaults to npm', () => {
        expect(packageManager({}, ['pnpm-lock.yaml'])).toBe('pnpm')
        expect(packageManager({}, ['bun.lock'])).toBe('bun')
        expect(packageManager({}, ['yarn.lock'])).toBe('yarn')
        expect(packageManager({ packageManager: 'deno@2' }, [])).toBe('npm')
    })
})

describe('needsSetup', () => {
    it('is true for a JavaScript repository without Axle', () => {
        expect(needsSetup({ devDependencies: { vite: '7' } }, ['package.json'])).toBe(true)
    })

    it('is false once Axle is a dependency or has an axle.toml', () => {
        expect(needsSetup({ devDependencies: { '@axle-rs/axle': '1' } }, ['package.json'])).toBe(
            false,
        )
        expect(needsSetup({}, ['package.json', 'axle.toml'])).toBe(false)
    })

    it('is false without a package.json', () => {
        expect(needsSetup(undefined, [])).toBe(false)
    })
})

describe('steps', () => {
    it('runs the installed Axle, then installs', () => {
        expect(steps('pnpm', '/repo/axle')).toEqual([
            { command: '/repo/axle', args: ['init'] },
            { command: 'pnpm', args: ['install'] },
        ])
    })

    it("runs Axle through the package manager's one-off runner when it isn't installed", () => {
        expect(steps('npm', undefined)[0]).toEqual({
            command: 'npx',
            args: ['--yes', '@axle-rs/axle', 'init'],
        })
        expect(steps('pnpm', undefined)[0]).toEqual({
            command: 'pnpm',
            args: ['dlx', '@axle-rs/axle', 'init'],
        })
        expect(steps('yarn', undefined)[0]).toEqual({
            command: 'yarn',
            args: ['dlx', '@axle-rs/axle', 'init'],
        })
        expect(steps('bun', undefined)[0]).toEqual({
            command: 'bunx',
            args: ['@axle-rs/axle', 'init'],
        })
    })
})
