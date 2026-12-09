import { describe, expect, it } from 'vitest'

import type { Project, Repository, Task } from '../src/model.ts'
import { definedAt, lenses, owner, taskNames } from '../src/places.ts'

const task = (name: string, file: string | null, line = 1): Task => ({
    name,
    command: `run ${name}`,
    description: null,
    persistent: false,
    cache: true,
    definedAt: file ? { file, line } : null,
})

const project = (name: string, path: string, tasks: Task[]): Project => ({
    name,
    path,
    kind: 'package',
    scripts: tasks.map((entry) => entry.name),
    dependencies: [],
    tasks,
})

const repository: Repository = {
    packageManager: 'pnpm',
    packages: [
        project('root', '.', [task('lint', 'package.json', 4)]),
        project('web', 'apps/web', [
            task('build', 'apps/web/package.json', 5),
            task('dev', 'apps/web/package.json', 6),
            task('test#unit', 'apps/web/package.json', 7),
        ]),
        project('web-e2e', 'apps/web-e2e', [task('test', 'apps/web-e2e/axle.toml', 3)]),
        project('docs', 'apps/web/docs', [task('build', null)]),
    ],
}

describe('owner', () => {
    it('picks the deepest project around a file', () => {
        expect(owner(repository, 'apps/web/src/main.ts')?.name).toBe('web')
        expect(owner(repository, 'apps/web/docs/index.md')?.name).toBe('docs')
    })

    it("doesn't take a folder that only starts with the same letters", () => {
        expect(owner(repository, 'apps/web-e2e/test.ts')?.name).toBe('web-e2e')
    })

    it('falls back to the project at the root', () => {
        expect(owner(repository, 'scripts/release.mjs')?.name).toBe('root')
        expect(owner({ packageManager: 'npm', packages: [] }, 'anything.ts')).toBeUndefined()
    })
})

describe('lenses', () => {
    it('puts one above each script a file defines, counting lines from zero', () => {
        expect(lenses(repository, 'apps/web/package.json')).toEqual([
            { line: 4, task: 'web#build' },
            { line: 5, task: 'web#dev' },
            { line: 6, task: 'web#test#unit' },
        ])
        expect(lenses(repository, 'apps/docs/package.json')).toEqual([])
    })
})

describe('taskNames', () => {
    it('lists each task name once, sorted', () => {
        expect(taskNames(repository)).toEqual(['build', 'dev', 'lint', 'test', 'test#unit'])
    })
})

describe('definedAt', () => {
    it('splits a task id at its first #, since task names may hold one', () => {
        expect(definedAt(repository, 'web#test#unit')).toEqual({
            file: 'apps/web/package.json',
            line: 7,
        })
        expect(definedAt(repository, 'web#build')).toEqual({
            file: 'apps/web/package.json',
            line: 5,
        })
    })

    it('finds nothing for a task without a place or a name without a package', () => {
        expect(definedAt(repository, 'docs#build')).toBeUndefined()
        expect(definedAt(repository, 'build')).toBeUndefined()
        expect(definedAt(repository, 'web#missing')).toBeUndefined()
    })
})
