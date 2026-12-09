import { execSync, spawn, spawnSync } from 'node:child_process'
import { once } from 'node:events'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { delimiter, join } from 'node:path'
import { createInterface } from 'node:readline'
import { fileURLToPath } from 'node:url'

import { afterAll, beforeAll, describe, expect, it } from 'vitest'

const packageRoot = fileURLToPath(new URL('../', import.meta.url))
const manifest = JSON.parse(readFileSync(join(packageRoot, 'package.json'), 'utf8'))
const bin = join(packageRoot, manifest.bin['create-axle-plugin'])
const kit = join(packageRoot, '../plugin')
const created = join(packageRoot, '.created')
const AGENT = 'npm_config_user_agent'

const create = (args: string[], agent = 'pnpm/12.26.0 node/v26.14.0') =>
    spawnSync(process.execPath, [bin, ...args], {
        cwd: created,
        encoding: 'utf8',
        env: {
            ...Object.fromEntries(
                Object.entries(process.env).filter(([key]) => key.toLowerCase() !== AGENT),
            ),
            ...(agent ? { [AGENT]: agent } : {}),
        },
    })

const repository = join(packageRoot, '../..')
const read = (file: string) => readFileSync(file, 'utf8')
const actions = (text: string) => [...text.matchAll(/uses: (\S+)@(\S+ # \S+)/g)]
const catalogSection =
    read(join(repository, 'pnpm-workspace.yaml')).match(/^catalog:\n((?: {4}.*\n)*)/m)?.[1] ?? ''
const catalog = Object.fromEntries(
    [...catalogSection.matchAll(/^ {4}'?([^':\s]+)'?: (\S+)$/gm)].map(([, name, version]) => [
        name,
        version,
    ]),
)

const script = (folder: string, name: string) => {
    const scripts = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8')).scripts
    execSync(scripts[name], {
        cwd: folder,
        stdio: 'pipe',
        env: {
            ...process.env,
            PATH: [join(packageRoot, 'node_modules/.bin'), process.env['PATH']].join(delimiter),
        },
    })
}

describe('create-axle-plugin', () => {
    beforeAll(() => {
        rmSync(created, { recursive: true, force: true })
        mkdirSync(created, { recursive: true })
    })

    afterAll(() => {
        rmSync(created, { recursive: true, force: true })
    })

    it('prints its version and how to use it', () => {
        const version = create(['--version'])
        expect(version.status).toBe(0)
        expect(version.stdout.trim()).toBe(`create-axle-plugin ${manifest.version}`)
        const help = create(['--help'])
        expect(help.status).toBe(0)
        for (const command of [
            'pnpm create axle-plugin',
            'npm create axle-plugin@latest',
            'yarn create axle-plugin',
            'bun create axle-plugin',
        ]) {
            expect(help.stdout).toContain(command)
        }
    })

    it('refuses what it cannot use', () => {
        expect(create(['--nope']).stderr).toContain("unknown argument '--nope'")
        expect(create(['one', 'two']).stderr).toContain('give one folder, not 2')
        expect(create(['Not A Name']).stderr).toContain("Not A Name can't be a plugin's name")
        expect(create([]).stderr).toContain('give the folder to create the plugin in')
        mkdirSync(join(created, 'taken'))
        writeFileSync(join(created, 'taken', 'notes.md'), 'mine\n')
        const taken = create(['taken'])
        expect(taken.status).toBe(1)
        expect(taken.stderr).toContain('taken already has files in it')
        expect(readFileSync(join(created, 'taken', 'notes.md'), 'utf8')).toBe('mine\n')
        expect(create(['taken/notes.md']).stderr).toContain('taken/notes.md is a file')
    })

    it.each([
        ['npm/11.6.2 node/v26.14.0', 'npm@11.6.2', 'npm ci', 'npm run', 'package-lock.json'],
        ['', 'npm@latest', 'npm ci', 'npm run', 'package-lock.json'],
        [
            'pnpm/12.26.0 node/v26.14.0',
            'pnpm@12.26.0',
            'pnpm install --frozen-lockfile',
            'pnpm run',
            'pnpm-lock.yaml',
        ],
        [
            'yarn/1.22.22 npm/? node/v26.14.0',
            'yarn@1.22.22',
            'yarn install --frozen-lockfile',
            'yarn run',
            'yarn.lock',
        ],
        [
            'yarn/4.19.0 npm/? node/v26.14.0',
            '--force @yarnpkg/cli-dist@4.19.0',
            'yarn install --immutable',
            'yarn run',
            'yarn.lock',
        ],
        [
            'bun/1.4.5 npm/? node/v26.14.0',
            'bun@1.4.5',
            'bun install --frozen-lockfile',
            'bun run',
            'bun.lock',
        ],
        ['nub/0.11.4 npm/? node/v26.14.0', '@nubjs/nub@0.11.4', 'nub ci', 'nub run', 'nub.lock'],
        [
            'aube/2.11.3 npm/? node/v26.14.0',
            '--ignore-scripts=false @endevco/aube@2.11.3',
            'aube ci',
            'aube run',
            'aube-lock.yaml',
        ],
        ['deno/2.5.0 node/v26.14.0', 'npm@latest', 'npm ci', 'npm run', 'package-lock.json'],
        [
            'pnpm/next node/v26.14.0',
            'pnpm@latest',
            'pnpm install --frozen-lockfile',
            'pnpm run',
            'pnpm-lock.yaml',
        ],
    ])('writes workflows for %s', (agent, tool, install, run, lockfile) => {
        const folder = `for-${(agent || 'nothing').replace(/ .*/, '').replace('/', '-')}`
        expect(create([folder], agent).status).toBe(0)
        const workflows = join(created, folder, '.github/workflows')
        for (const name of ['ci.yml', 'release.yml']) {
            const workflow = read(join(workflows, name))
            expect(workflow).toContain(`- run: npm install --global ${tool}\n`)
            expect(workflow).toContain(`- run: ${install}\n`)
            expect(workflow).toContain(`- run: ${run} test\n`)
            expect(workflow).not.toMatch(/\{\{\w+\}\}/)
            expect(workflow).not.toContain("'{")
        }
        expect(read(join(workflows, 'ci.yml'))).toContain('group: ci-${{ github.ref }}\n')
        expect(read(join(workflows, 'ci.yml'))).toContain(`- run: ${run} build\n`)
        const readme = read(join(created, folder, 'README.md'))
        expect(readme).toContain(`${run} test`)
        expect(readme).toContain(`commit \`${lockfile}\``)
        expect(readme).not.toContain('{{')
        expect(existsSync(join(created, folder, '.yarnrc.yml'))).toBe(tool.includes('@yarnpkg/'))
    })

    it('pins the actions and versions the repository itself uses', () => {
        const pinned = new Map(
            actions(read(join(repository, '.github/workflows/ci.yml'))).map(([, action, pin]) => [
                action,
                pin,
            ]),
        )
        for (const name of ['ci.yml', 'release.yml']) {
            const used = actions(read(join(packageRoot, 'template/.github/workflows', name)))
            expect(used.length).toBeGreaterThan(0)
            for (const [, action, pin] of used) expect(pin).toBe(pinned.get(action))
        }
        const template = JSON.parse(read(join(packageRoot, 'template/package.json')))
        const { '@axle-rs/plugin': plugin, ...tools } = template.devDependencies
        expect(plugin).toBe('^{{version}}')
        for (const [name, version] of Object.entries(tools)) {
            expect(version).toBe(`^${catalog[name]}`)
        }
    })

    it('quotes a folder with spaces in its next steps', () => {
        const result = create(['my plugins/axle-docs'])
        expect(result.status).toBe(0)
        expect(result.stdout).toContain(`  cd "${join('my plugins', 'axle-docs')}"`)
    })

    it('ships an example generator when asked', () => {
        const result = create(['axle-kit', '--generator'])
        expect(result.status).toBe(0)
        expect(result.stdout).toContain('run it with axle generate axle-kit:project')
        const folder = join(created, 'axle-kit')
        expect(read(join(folder, 'axle-plugin.toml'))).toContain('generators = "generators"\n')
        expect(JSON.parse(read(join(folder, 'package.json'))).files).toContain('generators')
        expect(existsSync(join(folder, 'generators/project/generator.toml'))).toBe(true)
        const plain = create(['axle-plain'])
        expect(plain.status).toBe(0)
        expect(existsSync(join(created, 'axle-plain', 'generators'))).toBe(false)
    })

    it('creates a plugin that passes its own tests and speaks to Axle once built', async () => {
        const result = create(['tools/axle-make'])
        expect(result.status).toBe(0)
        expect(result.stdout).toContain('Created the Axle plugin axle-make in tools')
        expect(result.stdout).toContain('pnpm install')
        expect(result.stdout).toContain('pnpm run test')
        const folder = join(created, 'tools/axle-make')
        expect(existsSync(join(folder, '.gitignore'))).toBe(true)
        expect(existsSync(join(folder, 'gitignore'))).toBe(false)
        expect(existsSync(join(folder, '.github/workflows/release.yml'))).toBe(true)
        const plugin = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8'))
        expect(plugin.name).toBe('axle-make')
        expect(plugin.devDependencies['@axle-rs/plugin']).toBe(`^${manifest.version}`)
        expect(readFileSync(join(folder, 'axle-plugin.toml'), 'utf8')).toContain(
            'name = "axle-make"',
        )
        script(kit, 'build')
        script(folder, 'typecheck')
        script(folder, 'test')
        script(folder, 'build')

        const root = mkdtempSync(join(created, 'repository-'))
        mkdirSync(join(root, 'tools/docs'), { recursive: true })
        writeFileSync(join(root, 'tools/docs/Makefile'), 'build:\n\techo docs\n')
        const child = spawn(process.execPath, ['dist/plugin.js'], { cwd: folder })
        const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]()
        const ask = async (id: number, method: string, params: unknown) => {
            child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`)
            const { value } = await lines.next()
            return JSON.parse(String(value)).result
        }
        expect(
            await ask(1, 'initialize', { protocol: 1, axle: '0.0.0', root, settings: {} }),
        ).toEqual({ protocol: 1, capabilities: ['discover', 'tasks'], watch: ['**/Makefile'] })
        expect(await ask(2, 'discover', { projects: [] })).toEqual({
            projects: [{ name: 'docs', folder: 'tools/docs' }],
        })
        expect(
            await ask(3, 'tasks', { projects: [{ name: 'docs', folder: 'tools/docs' }] }),
        ).toEqual({ tasks: [{ project: 'docs', name: 'build', command: 'make build' }] })
        await ask(4, 'shutdown', null)
        child.stdin.end(`${JSON.stringify({ jsonrpc: '2.0', method: 'exit' })}\n`)
        expect((await once(child, 'exit'))[0]).toBe(0)
    }, 120_000)
})
