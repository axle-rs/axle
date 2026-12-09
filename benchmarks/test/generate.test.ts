import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import { afterEach, beforeEach, describe, expect, it } from 'vitest'

import {
    dependents,
    packageFiles,
    packageFolder,
    packageName,
    planPackages,
    repositoryFiles,
    writeFiles,
} from '../generate.ts'

let root: string

beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'axle-comparison-'))
})

afterEach(() => {
    rmSync(root, { recursive: true, force: true })
})

const build = (index: number) =>
    spawnSync(process.execPath, ['../../build.mjs'], {
        cwd: join(root, packageFolder(index)),
        encoding: 'utf8',
    })

describe('planPackages', () => {
    it('plans the same repository for the same seed', () => {
        expect(planPackages(50, 7)).toEqual(planPackages(50, 7))
        expect(planPackages(50, 7)).not.toEqual(planPackages(50, 8))
    })

    it('only depends on earlier packages, so the graph has no cycles', () => {
        for (const entry of planPackages(1000)) {
            for (const dependency of entry.dependencies)
                expect(dependency).toBeLessThan(entry.index)
            expect(new Set(entry.dependencies).size).toBe(entry.dependencies.length)
        }
    })

    it('gives every package but the first between one and four dependencies', () => {
        const [first, ...rest] = planPackages(1000)
        expect(first?.dependencies).toEqual([])
        for (const entry of rest) {
            expect(entry.dependencies.length).toBeGreaterThanOrEqual(1)
            expect(entry.dependencies.length).toBeLessThanOrEqual(4)
        }
    })

    it('makes the first package a shared core that most packages build on', () => {
        const plan = planPackages(1000)
        expect(dependents(plan, 0)).toBeGreaterThan(500)
        expect(dependents(plan, plan.length - 1)).toBe(0)
    })
})

describe('dependents', () => {
    it('counts the packages that depend on one, directly or through others', () => {
        const plan = [
            { index: 0, name: 'a', dependencies: [] },
            { index: 1, name: 'b', dependencies: [0] },
            { index: 2, name: 'c', dependencies: [1] },
            { index: 3, name: 'd', dependencies: [0, 1] },
        ]
        expect(dependents(plan, 0)).toBe(3)
        expect(dependents(plan, 1)).toBe(2)
        expect(dependents(plan, 3)).toBe(0)
    })
})

describe('packageFiles', () => {
    it('writes a package that depends on its workspace dependencies and builds with the shared script', () => {
        const files = packageFiles({ index: 3, name: packageName(3), dependencies: [0, 2] }, 'r5')
        const manifest = JSON.parse(files['packages/pkg-0003/package.json'] ?? '')
        expect(manifest.name).toBe('@bench/pkg-0003')
        expect(manifest.scripts.build).toBe('node ../../build.mjs')
        expect(manifest.dependencies).toEqual({
            '@bench/pkg-0000': 'workspace:*',
            '@bench/pkg-0002': 'workspace:*',
        })
        expect(files['packages/pkg-0003/src/index.js']).toContain("export const revision = 'r5'")
        expect(Object.keys(files)).toHaveLength(5)
    })
})

describe('repositoryFiles', () => {
    it('writes a pnpm workspace with the tool, its settings and the builds it may run', () => {
        const files = repositoryFiles(planPackages(2), {
            packageManager: 'pnpm@12.0.0',
            devDependencies: { tool: 'latest' },
            allowBuilds: ['tool'],
            files: { 'tool.json': '{}' },
        })
        expect(JSON.parse(files['package.json'] ?? '')).toMatchObject({
            packageManager: 'pnpm@12.0.0',
            devDependencies: { tool: 'latest' },
        })
        expect(files['pnpm-workspace.yaml']).toBe(
            'packages:\n    - packages/*\nallowBuilds:\n    tool: true\n',
        )
        expect(files['.gitignore']).toContain('dist/')
        expect(files['tool.json']).toBe('{}')
        expect(files['packages/pkg-0001/package.json']).toBeDefined()
    })
})

describe('the build script', () => {
    beforeEach(() => {
        const plan = planPackages(2)
        writeFiles(
            root,
            repositoryFiles(plan, {
                packageManager: 'pnpm@12.0.0',
                devDependencies: {},
                allowBuilds: [],
                files: {},
            }),
        )
        const scope = join(root, packageFolder(1), 'node_modules', '@bench')
        mkdirSync(scope, { recursive: true })
        symlinkSync(join(root, packageFolder(0)), join(scope, 'pkg-0000'), 'junction')
    })

    it('builds a package after its dependencies, keeping its revision in the output', () => {
        expect(build(0).status).toBe(0)
        const result = build(1)
        expect(result.status).toBe(0)
        expect(result.stdout).toBe('built @bench/pkg-0001 from 4 files and 1 dependencies\n')
        expect(readFileSync(join(root, packageFolder(1), 'dist', 'index.js'), 'utf8')).toContain(
            "'r0'",
        )
    })

    it('fails when a dependency has not been built yet', () => {
        expect(build(1).status).not.toBe(0)
    })
})
