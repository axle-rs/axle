import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createInterface } from 'node:readline'
import { pathToFileURL } from 'node:url'

import { describe, expect, it } from 'vitest'

import { definePlugin, PROTOCOL, type RunEvent } from '../src/index.ts'
import { start } from '../src/testing.ts'

const projects = [{ name: 'web', folder: 'apps/web' }]

describe('definePlugin', () => {
    it('says what it can do and which files it reads', async () => {
        const plugin = definePlugin<{ manifest: string }>({
            watch: ({ settings }) => [`**/${settings.manifest}`],
            discover: () => [],
            hooks: {},
        })
        expect(plugin.capabilities).toEqual(['discover', 'hooks'])
        const axle = await start(plugin, { settings: { manifest: 'service.json' } })
        expect(axle.initialized).toEqual({
            protocol: PROTOCOL,
            capabilities: ['discover', 'hooks'],
            watch: ['**/service.json'],
        })
        await axle.stop()
    })

    it('answers with projects, tasks and dependencies', async () => {
        const plugin = definePlugin({
            watch: ['services/*/service.json'],
            discover: (known, { root }) => [
                {
                    name: 'api',
                    folder: 'services/api',
                    dependencies: known.map((project) => project.name),
                    lockfile: [{ name: 'root', version: root }],
                },
            ],
            tasks: (all) =>
                all.map((project) => ({ project: project.name, name: 'build', command: 'make' })),
            dependencies: () => [{ from: 'web', to: 'api' }],
        })
        const axle = await start(plugin, { root: '/repo' })
        expect(axle.initialized.watch).toEqual(['services/*/service.json'])
        expect((await axle.discover(projects)).projects).toEqual([
            {
                name: 'api',
                folder: 'services/api',
                dependencies: ['web'],
                lockfile: [{ name: 'root', version: '/repo' }],
            },
        ])
        expect(await axle.tasks(projects)).toEqual([
            { project: 'web', name: 'build', command: 'make' },
        ])
        expect(await axle.dependencies(projects)).toEqual([{ from: 'web', to: 'api' }])
        await axle.stop()
    })

    it('names the lockfiles whose versions it reported', async () => {
        const plugin = definePlugin({
            discover: () => ({
                projects: [{ name: 'api', folder: 'python/api' }],
                lockfiles: ['python/uv.lock'],
            }),
        })
        const axle = await start(plugin)
        expect(await axle.discover()).toEqual({
            projects: [{ name: 'api', folder: 'python/api' }],
            lockfiles: ['python/uv.lock'],
        })
        await axle.stop()
    })

    it('hears every event of a run before it writes its report', async () => {
        const heard: string[] = []
        const plugin = definePlugin({
            report: {
                event: (event) => {
                    heard.push(event.event)
                },
                finish: () => [`reports/${heard.length}.json`],
            },
        })
        const axle = await start(plugin)
        const events: RunEvent[] = [
            { run: 1, event: 'run-started', protocol: 1, tasks: 1, concurrency: 4 },
            { run: 1, event: 'task-started', task: 'web#build' },
            {
                run: 1,
                event: 'task-finished',
                task: 'web#build',
                status: 'passed',
                exitCode: 0,
                durationMs: 12,
            },
        ]
        for (const event of events) axle.event(event)
        expect(await axle.finish()).toEqual(['reports/3.json'])
        expect(heard).toEqual(['run-started', 'task-started', 'task-finished'])
        await axle.stop()
    })

    it('runs hooks and stops a run with the error a hook throws', async () => {
        const runs: string[] = []
        const plugin = definePlugin<{ closed: boolean }>({
            hooks: {
                before: (tasks, { settings }) => {
                    if (settings.closed) throw new Error('the deploy window is closed')
                    runs.push(...tasks)
                },
                after: ({ status, results }) => {
                    runs.push(`${status} ${results.length}`)
                },
            },
        })
        const open = await start(plugin, { settings: { closed: false } })
        await open.before(['web#build'])
        await open.after({
            tasks: ['web#build'],
            status: 'passed',
            results: [{ task: 'web#build', status: 'passed', durationMs: 3 }],
        })
        await open.stop()
        expect(runs).toEqual(['web#build', 'passed 1'])
        const closed = await start(plugin, { settings: { closed: true } })
        await expect(closed.before(['web#build'])).rejects.toThrow('the deploy window is closed')
        await closed.stop()
    })

    it('runs a batch of tasks and prints the output of each', async () => {
        const plugin = definePlugin({
            batch: (jobs, print) =>
                jobs.map((job) => {
                    print(job.task, `${job.command} ${job.arguments.join(' ')} in ${job.folder}`)
                    if (job.env['FAIL']) print(job.task, 'it broke', 'stderr')
                    return { task: job.task, exitCode: job.env['FAIL'] ? 1 : 0 }
                }),
        })
        expect(plugin.capabilities).toEqual(['batch'])
        const axle = await start(plugin)
        const job = { project: 'web', folder: 'apps/web', command: 'vitest', arguments: ['run'] }
        expect(
            await axle.run([
                { ...job, task: 'web#test', env: {} },
                { ...job, task: 'web#test:ci', env: { FAIL: '1' } },
            ]),
        ).toEqual({
            results: [
                { task: 'web#test', exitCode: 0 },
                { task: 'web#test:ci', exitCode: 1 },
            ],
            output: [
                { task: 'web#test', stream: 'stdout', line: 'vitest run in apps/web' },
                { task: 'web#test:ci', stream: 'stdout', line: 'vitest run in apps/web' },
                { task: 'web#test:ci', stream: 'stderr', line: 'it broke' },
            ],
        })
        await axle.stop()
    })

    it('migrates its own settings', async () => {
        const plugin = definePlugin({
            migrate: ({ python, ...rest }) =>
                python === undefined
                    ? { settings: rest, changes: [] }
                    : {
                          settings: { ...rest, version: python },
                          changes: ['python is now version'],
                      },
        })
        expect(plugin.capabilities).toEqual(['migrate'])
        const axle = await start(plugin, { settings: { python: '3.13', uv: true } })
        expect(await axle.migrate()).toEqual({
            settings: { uv: true, version: '3.13' },
            changes: ['python is now version'],
        })
        expect(await axle.migrate({ version: '3.13' })).toEqual({
            settings: { version: '3.13' },
            changes: [],
        })
        await axle.stop()
    })

    it('publishes released packages to other registries', async () => {
        const plugin = definePlugin({
            publish: (packages, dryRun) =>
                packages
                    .filter((found) => !found.private)
                    .map(
                        (found) =>
                            `${dryRun ? 'would push' : 'pushed'} ${found.name}@${found.version}`,
                    ),
        })
        expect(plugin.capabilities).toEqual(['publish'])
        const axle = await start(plugin)
        const packages = [
            { name: 'api', version: '1.2.0', folder: 'services/api', private: false },
            { name: 'docs', version: '1.2.0', folder: 'docs', private: true },
        ]
        expect(await axle.publish(packages)).toEqual(['pushed api@1.2.0'])
        expect(await axle.publish(packages, true)).toEqual(['would push api@1.2.0'])
        await axle.stop()
    })

    it('syncs files and checks rules over the projects with their tags', async () => {
        const plugin = definePlugin<{ owner: string }>({
            sync: (all, { settings }) => [
                {
                    path: 'OWNERS',
                    contents: all
                        .map((project) => `${project.folder} ${settings.owner}\n`)
                        .join(''),
                },
            ],
            check: (all) =>
                all
                    .filter((project) => project.tags.includes('type:app'))
                    .map((project) => ({
                        rule: 'apps',
                        message: 'is an app',
                        project: project.name,
                        severity: 'warning' as const,
                    })),
        })
        expect(plugin.capabilities).toEqual(['sync', 'check'])
        const axle = await start(plugin, { settings: { owner: '@web-team' } })
        const described = [
            {
                name: 'web',
                folder: 'apps/web',
                kind: 'package' as const,
                tags: ['type:app'],
                dependencies: [],
            },
        ]
        expect(await axle.sync(described)).toEqual([
            { path: 'OWNERS', contents: 'apps/web @web-team\n' },
        ])
        expect(await axle.check(described)).toEqual([
            { rule: 'apps', message: 'is an app', project: 'web', severity: 'warning' },
        ])
        expect(await axle.check()).toEqual([])
        await axle.stop()
    })

    it('refuses a question it has no answer for', async () => {
        const axle = await start(definePlugin({ discover: () => [] }))
        await expect(axle.tasks(projects)).rejects.toThrow("the plugin can't answer tasks")
        await axle.stop()
    })

    it('keeps standard output for Axle and exits when told to', async () => {
        const folder = mkdtempSync(join(tmpdir(), 'axle-plugin-'))
        const kit = pathToFileURL(join(import.meta.dirname, '../src/index.ts')).href
        const main = join(folder, 'main.ts')
        writeFileSync(
            main,
            [
                `import { definePlugin } from '${kit}'`,
                `await definePlugin({ discover: () => { console.log('looking'); return [] } }).serve()`,
            ].join('\n'),
        )
        const child = spawn(process.execPath, [main], { stdio: ['pipe', 'pipe', 'pipe'] })
        let errors = ''
        child.stderr.on('data', (chunk: Buffer) => {
            errors += chunk.toString()
        })
        const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]()
        const ask = async (id: number, method: string, params: unknown) => {
            child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`)
            const { value } = await lines.next()
            return JSON.parse(value as string) as { id: number; result: unknown }
        }
        const initialized = await ask(1, 'initialize', {
            protocol: 1,
            axle: '0.0.0',
            root: folder,
            settings: {},
        })
        expect(initialized.result).toEqual({ protocol: 1, capabilities: ['discover'], watch: [] })
        expect(await ask(2, 'discover', { projects })).toEqual({
            jsonrpc: '2.0',
            id: 2,
            result: { projects: [] },
        })
        await ask(3, 'shutdown', null)
        child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', method: 'exit' })}\n`)
        child.stdin.end()
        const [code] = await once(child, 'exit')
        expect(code).toBe(0)
        expect(errors).toContain('looking')
    })
})
