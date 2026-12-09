import { readFileSync, realpathSync, rmSync } from 'node:fs'
import { createRequire } from 'node:module'
import { join } from 'node:path'
import { stripVTControlCharacters } from 'node:util'

export interface TaskCounts {
    ran: number
    cached: number
}

export interface Tool {
    label: string
    devDependencies: Record<string, string>
    allowBuilds: string[]
    files: Record<string, string>
    executable(repo: string, axle: string): string[]
    version(output: string): string
    run(concurrency: number): string[]
    affected(concurrency: number): string[]
    affectedEnv: Record<string, string>
    clearCache(repo: string, run: (args: string[]) => string): void
    stop: string[] | undefined
    tasks(output: string): TaskCounts | undefined
}

const json = (value: unknown) => `${JSON.stringify(value, null, 4)}\n`

const lastWord = (output: string) => output.trim().split(/\s+/).at(-1) ?? ''

const removeFolder = (...parts: string[]) =>
    rmSync(join(...parts), { recursive: true, force: true })

const turboPlatformPackage = () => {
    const system: string | undefined = (
        { win32: 'windows', linux: 'linux', darwin: 'darwin' } as Record<string, string>
    )[process.platform]
    const arch: string | undefined = ({ x64: '64', arm64: 'arm64' } as Record<string, string>)[
        process.arch
    ]
    return `@turbo/${system}-${arch}`
}

export const TOOLS = {
    axle: {
        label: 'Axle',
        devDependencies: {},
        allowBuilds: [],
        files: {
            'axle.toml':
                '[tasks.build]\ndependsOn = ["^build"]\noutputs = ["dist/**"]\n\n[cache]\ndir = ".axle/cache"\n',
        },
        executable: (_repo, axle) => [axle],
        version: lastWord,
        run: (concurrency) => ['run', 'build', '--concurrency', String(concurrency)],
        affected: (concurrency) => [
            'run',
            'build',
            '--affected',
            '--base',
            'HEAD',
            '--concurrency',
            String(concurrency),
        ],
        affectedEnv: {},
        clearCache: (repo) => removeFolder(repo, '.axle'),
        stop: undefined,
        tasks: (output) => {
            const text = stripVTControlCharacters(output)
            if (/^Nothing to run\.$/m.test(text)) return { ran: 0, cached: 0 }
            const summary = text.match(
                /^(\d+) tasks? passed in [^,\n]+(?:, (?:all )?(\d+) from the cache)?/m,
            )
            if (!summary) return undefined
            const cached = Number(summary[2] ?? 0)
            return { ran: Number(summary[1]) - cached, cached }
        },
    },
    turbo: {
        label: 'Turborepo',
        devDependencies: { turbo: 'latest' },
        allowBuilds: [],
        files: {
            'turbo.json': json({
                $schema: 'https://turborepo.com/schema.json',
                tasks: { build: { dependsOn: ['^build'], outputs: ['dist/**'] } },
            }),
        },
        executable(repo) {
            const require = createRequire(
                realpathSync(join(repo, 'node_modules', 'turbo', 'package.json')),
            )
            const folder = join(require.resolve(`${turboPlatformPackage()}/package.json`), '..')
            return [join(folder, 'bin', process.platform === 'win32' ? 'turbo.exe' : 'turbo')]
        },
        version: lastWord,
        run: (concurrency) => ['run', 'build', '--concurrency', String(concurrency)],
        affected: (concurrency) => [
            'run',
            'build',
            '--affected',
            '--concurrency',
            String(concurrency),
        ],
        affectedEnv: { TURBO_SCM_BASE: 'HEAD' },
        clearCache: (repo) => removeFolder(repo, '.turbo', 'cache'),
        stop: undefined,
        tasks: (output) => {
            const text = stripVTControlCharacters(output)
            const total = text.match(/Tasks:\s+(\d+) successful, (\d+) total/)
            const cached = text.match(/Cached:\s+(\d+) cached/)
            if (!total || !cached || total[1] !== total[2]) return undefined
            return { ran: Number(total[2]) - Number(cached[1]), cached: Number(cached[1]) }
        },
    },
    nx: {
        label: 'Nx',
        devDependencies: { nx: 'latest' },
        allowBuilds: ['nx'],
        files: {
            'nx.json': json({
                $schema: './node_modules/nx/schemas/nx-schema.json',
                targetDefaults: {
                    build: { dependsOn: ['^build'], outputs: ['{projectRoot}/dist'], cache: true },
                },
            }),
        },
        executable(repo) {
            const folder = join(repo, 'node_modules', 'nx')
            const manifest = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8')) as {
                bin: { nx: string }
            }
            return [process.execPath, join(folder, manifest.bin.nx)]
        },
        version: (output) => output.match(/Local:\s+v?(\S+)/)?.[1] ?? lastWord(output),
        run: (concurrency) => ['run-many', '-t', 'build', `--parallel=${concurrency}`],
        affected: (concurrency) => [
            'affected',
            '-t',
            'build',
            '--base=HEAD',
            `--parallel=${concurrency}`,
        ],
        affectedEnv: {},
        clearCache: (_repo, run) => {
            run(['reset', '--only-cache'])
        },
        stop: ['daemon', '--stop'],
        tasks: (output) => {
            const text = stripVTControlCharacters(output)
            if (/NX\s+No tasks were run/.test(text)) return { ran: 0, cached: 0 }
            const summary = text.match(/NX\s+(\d+) tasks?: (\d+) succeeded(?:, (\d+) cached)?/)
            if (summary) {
                if (summary[1] !== summary[2]) return undefined
                const cached = Number(summary[3] ?? 0)
                return { ran: Number(summary[1]) - cached, cached }
            }
            const cache = text.match(/Cache:\s+(\d+)\/(\d+) hit/)
            if (!/NX\s+Successfully ran target/.test(text) || !cache) return undefined
            return { ran: Number(cache[2]) - Number(cache[1]), cached: Number(cache[1]) }
        },
    },
} satisfies Record<string, Tool>
