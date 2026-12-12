import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'

import { describe, expect, it } from 'vitest'

import {
    exec,
    findConfig,
    hasDependency,
    majorVersion,
    outputGlob,
    outputsFrom,
    packageJson,
    packageManager,
    PACKAGE_FILES,
    readOption,
    taskName,
    toolTask,
    withVersions,
} from '../src/javascript.ts'

const repository = (files: Record<string, string>) => {
    const root = mkdtempSync(join(tmpdir(), 'axle-javascript-'))
    for (const [path, text] of Object.entries(files)) {
        mkdirSync(dirname(join(root, path)), { recursive: true })
        writeFileSync(join(root, path), text)
    }
    return root
}

const web = { name: 'web', folder: 'apps/web' }

describe('packageManager', () => {
    it.each([
        [{ 'package.json': '{ "packageManager": "yarn@4.19.0" }', 'pnpm-lock.yaml': '' }, 'yarn'],
        [
            {
                'package.json':
                    '{ "devEngines": { "packageManager": { "name": "bun" } }, "packageManager": "npm@11.6.2" }',
            },
            'bun',
        ],
        [
            { 'package.json': '{ "devEngines": { "packageManager": [{ "name": "pnpm" }] } }' },
            'pnpm',
        ],
        [{ 'package.json': '{}', 'bun.lock': '', 'yarn.lock': '' }, 'bun'],
        [{ 'package.json': '{ "packageManager": "deno@2.5.0" }', 'yarn.lock': '' }, 'yarn'],
        [{ 'package-lock.json': '' }, 'npm'],
        [{ 'pnpm-workspace.yaml': 'packages: []\n' }, 'pnpm'],
        [{ 'aube-workspace.yaml': 'packages: []\n' }, 'aube'],
        [{ 'aube-lock.yaml': '', 'pnpm-lock.yaml': '' }, 'aube'],
        [{ 'package.json': '{ "packageManager": "nub" }', 'pnpm-lock.yaml': '' }, 'nub'],
        [{}, 'npm'],
    ])('reads the package manager the way Axle does from %j', (files, manager) => {
        expect(packageManager(repository(files))).toBe(manager)
    })

    it('watches the files the package manager is read from', () => {
        expect(PACKAGE_FILES).toContain('**/package.json')
        expect(PACKAGE_FILES).toContain('pnpm-workspace.yaml')
        expect(PACKAGE_FILES).toContain('bun.lockb')
    })
})

describe('exec', () => {
    it.each([
        ['pnpm-lock.yaml', 'pnpm exec vite build'],
        ['package-lock.json', 'npx --no -- vite build'],
        ['yarn.lock', 'yarn vite build'],
        ['bun.lock', 'bunx vite build'],
        ['aube-lock.yaml', 'aube exec vite build'],
        ['nub.lock', 'nubx vite build'],
    ])('runs a tool from node_modules with the package manager of %s', (lockfile, command) => {
        expect(exec(repository({ [lockfile]: '' }), 'vite build')).toBe(command)
    })

    it.each([
        [
            { 'package.json': '{ "packageManager": "yarn@4.15.0" }' },
            'apps/web',
            'yarn run -T eslint .',
        ],
        [{ 'yarn.lock': '', '.yarnrc.yml': '' }, 'apps/web', 'yarn run -T eslint .'],
        [{ 'package.json': '{ "packageManager": "yarn@4.15.0" }' }, '.', 'yarn eslint .'],
        [{ 'package.json': '{ "packageManager": "yarn@1.22.22" }' }, 'apps/web', 'yarn eslint .'],
        [{ 'yarn.lock': '' }, 'apps/web', 'yarn eslint .'],
        [
            {
                'package.json': '{ "packageManager": "yarn@4.15.0" }',
                'apps/web/node_modules/.bin/eslint': '',
            },
            'apps/web',
            'yarn eslint .',
        ],
        [
            {
                'package.json': '{ "packageManager": "yarn@4.15.0" }',
                'apps/web/package.json': '{ "devDependencies": { "eslint": "^10.0.0" } }',
                'node_modules/.bin/eslint': '',
            },
            'apps/web',
            'yarn eslint .',
        ],
        [
            {
                'package.json': '{ "packageManager": "yarn@4.15.0" }',
                'apps/web/package.json': '{ "devDependencies": { "@acme/lint": "^1.0.0" } }',
                'node_modules/@acme/lint/package.json': '{ "bin": { "eslint": "bin/eslint.js" } }',
            },
            'apps/web',
            'yarn eslint .',
        ],
    ])(
        'runs a tool from the root with Yarn 2 or later when the package has none of its own, in %j',
        (files, folder, command) => {
            expect(exec(repository(files), 'eslint .', folder)).toBe(command)
        },
    )
})

describe('packageJson and findConfig', () => {
    it('reads a package.json and finds a config by its extensions', () => {
        const root = repository({
            'apps/web/package.json': '{ "name": "web", "version": "1.2.0" }',
            'apps/web/vite.config.mjs': '',
            'apps/docs/package.json': '[]',
            'apps/api/package.json': '{ not json',
        })
        expect(packageJson(root, 'apps/web')).toEqual({ name: 'web', version: '1.2.0' })
        expect(packageJson(root, 'apps/docs')).toBeUndefined()
        expect(packageJson(root, 'apps/api')).toBeUndefined()
        expect(packageJson(root, 'apps/none')).toBeUndefined()
        expect(findConfig(root, 'apps/web', 'vite.config')).toBe('vite.config.mjs')
        expect(findConfig(root, 'apps/web', 'vite.config', ['ts'])).toBeUndefined()
    })
})

describe('readOption', () => {
    it('reads an option written as a string', () => {
        expect(readOption("build: { outDir: 'build' },", 'outDir')).toBe('build')
        expect(readOption('{ outDir: "out"\n}', 'outDir')).toBe('out')
        expect(readOption("a: { outDir: 'x' }, b: { outDir: 'x' }", 'outDir')).toBe('x')
        expect(readOption("{ path: resolve(import.meta.dirname, 'rsout') },", 'path')).toBe('rsout')
        expect(readOption('{ path: path.resolve(__dirname, "build") }\n', 'path')).toBe('build')
    })

    it('tells an option it cannot read from one that is not there', () => {
        expect(readOption("build: { minify: false, myoutDir: 'x' }", 'outDir')).toBeUndefined()
        expect(readOption('build: { outDir: resolve(here, "out") }', 'outDir')).toBeNull()
        expect(readOption("{ outDir: 'a' + suffix }", 'outDir')).toBeNull()
        expect(readOption('{ outDir: `${base}/out` }', 'outDir')).toBeNull()
        expect(readOption("a: { outDir: 'x' }, b: { outDir: 'y' }", 'outDir')).toBeNull()
        expect(readOption("{ outDir: '' }", 'outDir')).toBeNull()
    })
})

describe('outputsFrom', () => {
    it('makes the folder an option names the outputs, or the fallback when it is not set', () => {
        expect(outputsFrom('apps/web', "{ outDir: 'build' }", 'outDir', 'dist')).toEqual([
            'build/**',
        ])
        expect(outputsFrom('apps/web', '{}', 'outDir', 'dist')).toEqual(['dist/**'])
    })

    it('gives nothing for a folder it cannot read or store', () => {
        expect(
            outputsFrom('apps/web', '{ outDir: resolve("out") }', 'outDir', 'dist'),
        ).toBeUndefined()
        expect(outputsFrom('apps/web', "{ outDir: '/tmp/out' }", 'outDir', 'dist')).toBeUndefined()
    })
})

describe('outputGlob', () => {
    it('makes a folder an output pattern of the project or the repository', () => {
        expect(outputGlob('apps/web', 'dist')).toBe('dist/**')
        expect(outputGlob('apps/web', './build/client/')).toBe('build/client/**')
        expect(outputGlob('apps/web', '..\\..\\dist\\web')).toBe('{root}/dist/web/**')
        expect(outputGlob('.', 'dist')).toBe('dist/**')
    })

    it('refuses a folder it cannot store', () => {
        for (const path of ['.', '..', '../../..', '/tmp/out', 'C:\\out']) {
            expect(outputGlob('apps/web', path)).toBeUndefined()
        }
    })
})

describe('taskName', () => {
    it('reads a task name or false from the settings', () => {
        expect(taskName({}, 'build', 'build')).toBe('build')
        expect(taskName({ build: 'bundle' }, 'build', 'build')).toBe('bundle')
        expect(taskName({ build: false }, 'build', 'build')).toBe(false)
        expect(() => taskName({ build: 3 }, 'build', 'build')).toThrow(
            'the setting build has to be a task name or false, not 3',
        )
        expect(() => taskName({ build: ' ' }, 'build', 'build')).toThrow('not " "')
    })
})

describe('toolTask', () => {
    const tool = { name: 'build', command: 'vite build', settings: { outputs: ['dist/**'] } }

    it('adds the task through the package manager', () => {
        const root = repository({ 'pnpm-lock.yaml': '', 'apps/web/package.json': '{}' })
        expect(toolTask(root, web, tool)).toEqual([
            {
                project: 'web',
                name: 'build',
                command: 'pnpm exec vite build',
                settings: { outputs: ['dist/**'] },
            },
        ])
        expect(toolTask(root, web, { name: 'build', command: 'vite build' })).toEqual([
            { project: 'web', name: 'build', command: 'pnpm exec vite build' },
        ])
    })

    it.each([
        ['  vite   build ', 1],
        ['vite', 1],
        ['tsc && vite build', 0],
    ])('takes over a script only when it runs the same command: %j', (build, count) => {
        const root = repository({ 'apps/web/package.json': JSON.stringify({ scripts: { build } }) })
        expect(toolTask(root, web, { ...tool, scripts: ['vite'] })).toHaveLength(count)
    })

    it('leaves the task out when its name is false', () => {
        expect(toolTask(repository({}), web, { ...tool, name: false })).toEqual([])
    })

    it('runs a list of commands in turn and takes over a script that runs them', () => {
        const steps = { name: 'check', command: ['svelte-kit sync', 'svelte-check'] }
        const root = repository({
            'pnpm-lock.yaml': '',
            'apps/web/package.json': JSON.stringify({
                scripts: { check: 'svelte-kit sync  &&  svelte-check' },
            }),
        })
        expect(toolTask(root, web, steps)).toEqual([
            {
                project: 'web',
                name: 'check',
                command: 'pnpm exec svelte-kit sync && pnpm exec svelte-check',
            },
        ])
    })
})

describe('hasDependency', () => {
    it('finds a package among any kind of dependency', () => {
        const root = repository({
            'apps/web/package.json': JSON.stringify({
                dependencies: { react: '^19.0.0' },
                peerDependencies: { '@sveltejs/kit': '^2.0.0' },
            }),
        })
        expect(hasDependency(root, 'apps/web', '@sveltejs/kit')).toBe(true)
        expect(hasDependency(root, 'apps/web', 'react')).toBe(true)
        expect(hasDependency(root, 'apps/web', 'vue')).toBe(false)
        expect(hasDependency(root, 'apps/docs', 'react')).toBe(false)
    })
})

describe('majorVersion', () => {
    it('reads the major version a range asks for', () => {
        expect(majorVersion('^15.2.0')).toBe(15)
        expect(majorVersion('~14.1')).toBe(14)
        expect(majorVersion('16')).toBe(16)
        expect(majorVersion('v15.0.0')).toBe(15)
    })

    it('has none for tags, links and other protocols', () => {
        expect(majorVersion('latest')).toBeUndefined()
        expect(majorVersion('workspace:*')).toBeUndefined()
        expect(majorVersion('catalog:')).toBeUndefined()
        expect(majorVersion('file:../next')).toBeUndefined()
    })
})

describe('withVersions', () => {
    it('sets the versions wherever the dependencies are listed, keeping the formatting', () => {
        const text =
            '{\n    "name": "web",\n    "dependencies": { "next": "^15.1.0" },\n    "devDependencies": { "eslint-config-next": "15.1.0", "react": "^19.0.0" }\n}\n'
        const written = withVersions(text, { next: '^16.0.0', 'eslint-config-next': '^16.0.0' })
        expect(JSON.parse(written)).toEqual({
            name: 'web',
            dependencies: { next: '^16.0.0' },
            devDependencies: { 'eslint-config-next': '^16.0.0', react: '^19.0.0' },
        })
        expect(written).toMatch(/^ {4}"name"/m)
        expect(written.endsWith('}\n')).toBe(true)
    })

    it('keeps the text when nothing changes, and leaves links and workspace ranges alone', () => {
        const text = '{"dependencies":{"next":"workspace:*","react":"^19.0.0"}}'
        expect(withVersions(text, { next: '^16.0.0', vite: '^7.0.0' })).toBe(text)
    })

    it('keeps Windows line endings', () => {
        const text = '{\r\n  "dependencies": {\r\n    "next": "^15.0.0"\r\n  }\r\n}\r\n'
        expect(withVersions(text, { next: '^16.0.0' })).toBe(
            '{\r\n  "dependencies": {\r\n    "next": "^16.0.0"\r\n  }\r\n}\r\n',
        )
    })
})
