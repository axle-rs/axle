import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import {
    availableParallelism,
    type CpuInfo,
    cpus,
    release,
    tmpdir,
    totalmem,
    version,
} from 'node:os'
import { dirname, join } from 'node:path'
import { performance } from 'node:perf_hooks'
import { parseArgs } from 'node:util'

import {
    dependents,
    packageFolder,
    planPackages,
    repositoryFiles,
    sourceFile,
    writeFiles,
    type PlannedPackage,
} from './generate.ts'
import { summarise } from './stats.ts'
import { TOOLS, type TaskCounts, type Tool } from './tools.ts'

const HERE = import.meta.dirname
const ROOT = join(HERE, '..')
const WINDOWS = process.platform === 'win32'
const TIME = '/usr/bin/time'

type Scenario = 'version' | 'cold' | 'hit' | 'leaf' | 'root' | 'affected'

const SCENARIOS: Scenario[] = ['version', 'cold', 'hit', 'leaf', 'root', 'affected']

function toolNamed(name: string): Tool {
    const tool = (TOOLS as Record<string, Tool | undefined>)[name]
    if (!tool) throw new Error(`there's no tool named ${name}`)
    return tool
}

export function sampleCount(scenario: Scenario, packages: number, runs?: number) {
    if (runs) return runs
    if (scenario === 'version') return 20
    return packages >= 1000 ? 5 : 10
}

export function expectedTasks(
    scenario: Scenario,
    packages: number,
    rootDependents: number,
): TaskCounts | undefined {
    const expected: Record<Scenario, TaskCounts | undefined> = {
        version: undefined,
        cold: { ran: packages, cached: 0 },
        hit: { ran: 0, cached: packages },
        leaf: { ran: 1, cached: packages - 1 },
        root: { ran: rootDependents + 1, cached: packages - rootDependents - 1 },
        affected: { ran: 0, cached: 0 },
    }
    return expected[scenario]
}

export function platformName(platform: string = process.platform) {
    return ({ win32: 'windows', darwin: 'macos' } as Record<string, string>)[platform] ?? platform
}

function cleanEnvironment(extra: Record<string, string> = {}) {
    const environment = Object.fromEntries(
        Object.entries(process.env).filter(
            ([name]) => !/^(AXLE_|TURBO_|NX_|CI$|CONTINUOUS_INTEGRATION$)/i.test(name),
        ),
    )
    return { ...environment, ...extra }
}

function execute(
    command: string,
    args: string[],
    cwd: string,
    environment = cleanEnvironment(),
): string {
    const viaShell = WINDOWS && command === 'pnpm'
    const result = spawnSync(
        viaShell ? [command, ...args].join(' ') : command,
        viaShell ? [] : args,
        {
            cwd,
            env: environment,
            encoding: 'utf8',
            maxBuffer: 1 << 30,
            shell: viaShell,
            windowsHide: true,
        },
    )
    if (result.error) throw new Error(`couldn't run ${command} in ${cwd}`, { cause: result.error })
    const output = `${result.stdout}${result.stderr}`
    if (result.status !== 0) {
        throw new Error(`${command} ${args.join(' ')} failed in ${cwd}:\n${output}`)
    }
    return output
}

function machine() {
    const wsl =
        existsSync('/proc/version') && /microsoft/i.test(readFileSync('/proc/version', 'utf8'))
    return {
        os: platformName(),
        osVersion: `${version()} ${release()}${wsl ? ' (WSL 2)' : ''}`,
        cpu: cpus()[0]?.model.trim() ?? 'unknown',
        threads: availableParallelism(),
        memoryBytes: totalmem(),
    }
}

export function busyPercent(before: CpuInfo[], after: CpuInfo[]) {
    let busy = 0
    let total = 0
    for (const [index, cpu] of after.entries()) {
        const earlier = before[index]?.times
        if (!earlier) continue
        const keys = Object.keys(cpu.times) as (keyof CpuInfo['times'])[]
        const spent = keys.reduce((sum, key) => sum + cpu.times[key] - earlier[key], 0)
        total += spent
        busy += spent - (cpu.times.idle - earlier.idle)
    }
    return total ? Math.round((busy / total) * 100) : 0
}

function backgroundLoad() {
    const before = cpus()
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 3000)
    return busyPercent(before, cpus())
}

function prepareRepository(
    folder: string,
    plan: PlannedPackage[],
    name: string,
    packageManager: string,
) {
    const tool = toolNamed(name)
    rmSync(folder, { recursive: true, force: true })
    mkdirSync(folder, { recursive: true })
    writeFiles(
        folder,
        repositoryFiles(plan, {
            packageManager,
            devDependencies: tool.devDependencies,
            allowBuilds: tool.allowBuilds,
            files: tool.files,
        }),
    )
    execute('pnpm', ['install'], folder)
    execute('git', ['init', '--quiet'], folder)
    const settings: [string, string][] = [
        ['core.autocrlf', 'false'],
        ['user.name', 'Benchmark'],
        ['user.email', 'benchmark@example.invalid'],
    ]
    for (const [key, value] of settings) {
        execute('git', ['config', key, value], folder)
    }
    execute('git', ['add', '--all'], folder)
    execute('git', ['commit', '--quiet', '--message', 'Generated repository'], folder)
}

function createSubject(
    name: string,
    folder: string,
    plan: PlannedPackage[],
    axle: string,
    concurrency: number,
) {
    const tool = toolNamed(name)
    const [command = '', ...prefix] = tool.executable(folder, axle)
    const revisions = plan.map(() => 'r0')
    let counter = 0
    const run = (args: string[]) => execute(command, [...prefix, ...args], folder)
    const edit = (index: number, revision: string) => {
        revisions[index] = revision
        const entry = plan[index]
        if (!entry) throw new Error(`the plan has no package ${index}`)
        writeFileSync(
            join(folder, packageFolder(index), 'src', 'index.js'),
            sourceFile(entry, revision),
        )
    }
    return {
        name,
        tool,
        folder,
        invocation: [command, ...prefix],
        run,
        argumentsFor(scenario: Scenario): { args: string[]; environment: Record<string, string> } {
            if (scenario === 'version') return { args: ['--version'], environment: {} }
            if (scenario === 'affected') {
                return { args: tool.affected(concurrency), environment: tool.affectedEnv }
            }
            return { args: tool.run(concurrency), environment: {} }
        },
        prepare(scenario: Scenario) {
            if (scenario === 'cold') {
                tool.clearCache(folder, run)
                for (const entry of plan) {
                    rmSync(join(folder, packageFolder(entry.index), 'dist'), {
                        recursive: true,
                        force: true,
                    })
                }
            } else if (scenario === 'leaf') {
                edit(plan.length - 1, `r${++counter}`)
            } else if (scenario === 'root') {
                edit(0, `r${++counter}`)
            } else if (scenario === 'affected') {
                edit(0, 'r0')
                edit(plan.length - 1, 'r0')
            }
        },
        checkOutputs() {
            for (const entry of plan) {
                const file = join(folder, packageFolder(entry.index), 'dist', 'index.js')
                const output = existsSync(file) ? readFileSync(file, 'utf8') : ''
                if (!output.includes(`'${revisions[entry.index]}'`)) {
                    throw new Error(
                        `${name}: ${file} doesn't hold revision ${revisions[entry.index]} after the run`,
                    )
                }
            }
        },
    }
}

type Subject = ReturnType<typeof createSubject>

type Measured = ReturnType<typeof summarise> & {
    tasks: TaskCounts | null
    peakMemoryBytes: number | null
}

function measure(
    subject: Subject,
    scenario: Scenario,
    expected: TaskCounts | undefined,
    memory: string | undefined,
) {
    const { args, environment } = subject.argumentsFor(scenario)
    const prefix = memory ? [TIME, '-f', '%M', '-o', memory] : []
    const [command = '', ...rest] = [...prefix, ...subject.invocation, ...args]
    const started = performance.now()
    const output = execute(command, rest, subject.folder, cleanEnvironment(environment))
    const elapsed = performance.now() - started
    if (expected) {
        const tasks = subject.tool.tasks(output)
        if (!tasks || tasks.ran !== expected.ran || tasks.cached !== expected.cached) {
            throw new Error(
                `${subject.name} ${scenario}: expected ${JSON.stringify(expected)} but its output says ${JSON.stringify(tasks)}:\n${output}`,
            )
        }
        if (scenario !== 'affected') subject.checkOutputs()
    }
    return { elapsed, output }
}

export function main(argv = process.argv.slice(2)) {
    const { values } = parseArgs({
        args: argv,
        options: {
            sizes: { type: 'string', default: '10,100,1000' },
            tools: { type: 'string', default: Object.keys(TOOLS).join(',') },
            runs: { type: 'string' },
            axle: {
                type: 'string',
                default: join(ROOT, 'target', 'release', WINDOWS ? 'axle.exe' : 'axle'),
            },
            work: { type: 'string', default: join(tmpdir(), 'axle-comparison') },
            out: { type: 'string', default: join(HERE, 'results', `${platformName()}.json`) },
            commit: { type: 'string' },
        },
    })
    if (!existsSync(values.axle)) {
        throw new Error(
            `${values.axle} doesn't exist: build it with cargo build --release -p axle-cli`,
        )
    }
    const sizes = values.sizes.split(',').map(Number)
    const names = values.tools.split(',')
    const runs = values.runs ? Number(values.runs) : undefined
    const concurrency = availableParallelism()
    const pnpm = execute('pnpm', ['--version'], HERE).trim()
    const measureMemory = !WINDOWS && existsSync(TIME)
    const versions: Record<string, string> = {}
    const results: {
        packages: number
        rootDependents: number
        backgroundCpuPercent: number
        scenarios: Record<string, Record<string, Measured>>
    }[] = []

    for (const packages of sizes) {
        const plan = planPackages(packages)
        const rootDependents = dependents(plan, 0)
        const subjects = names.map((name) => {
            const folder = join(values.work, `${packages}`, name)
            console.log(`Setting up ${packages} packages for ${toolNamed(name).label}...`)
            prepareRepository(folder, plan, name, `pnpm@${pnpm}`)
            return createSubject(name, folder, plan, values.axle, concurrency)
        })
        const backgroundCpuPercent = backgroundLoad()
        console.log(`Before the runs, the system was ${backgroundCpuPercent}% busy.`)
        const scenarios: Record<string, Record<string, Measured>> = {}
        for (const scenario of SCENARIOS) {
            const expected = expectedTasks(scenario, packages, rootDependents)
            const count = sampleCount(scenario, packages, runs)
            const samples = new Map<Subject, number[]>()
            for (const subject of subjects) samples.set(subject, [])
            const tasks = new Map<Subject, TaskCounts | undefined>()
            for (let sample = 0; sample <= count; sample++) {
                for (const [subject, times] of samples) {
                    subject.prepare(scenario)
                    const { elapsed, output } = measure(subject, scenario, expected, undefined)
                    if (sample > 0) times.push(elapsed)
                    if (scenario === 'version')
                        versions[subject.name] = subject.tool.version(output)
                    else tasks.set(subject, subject.tool.tasks(output))
                }
            }
            const peakMemory = (subject: Subject) => {
                if (!measureMemory || (expected && expected.ran > 0)) return null
                const file = join(values.work, 'memory.txt')
                subject.prepare(scenario)
                measure(subject, scenario, expected, file)
                return Number(readFileSync(file, 'utf8').trim()) * 1024
            }
            scenarios[scenario] = Object.fromEntries(
                [...samples].map(([subject, times]) => [
                    subject.name,
                    {
                        ...summarise(times),
                        tasks: tasks.get(subject) ?? null,
                        peakMemoryBytes: peakMemory(subject),
                    },
                ]),
            )
            const medians = subjects
                .map(
                    (subject) =>
                        `${subject.tool.label} ${scenarios[scenario]?.[subject.name]?.median} ms`,
                )
                .join(', ')
            console.log(`${packages} packages, ${scenario}: ${medians}`)
        }
        for (const subject of subjects) {
            if (subject.tool.stop) subject.run(subject.tool.stop)
        }
        results.push({ packages, rootDependents, backgroundCpuPercent, scenarios })
    }

    const report = {
        formatVersion: 1,
        date: new Date().toISOString(),
        machine: machine(),
        node: process.version.slice(1),
        pnpm,
        git: execute('git', ['--version'], HERE).trim().split(' ')[2],
        axleCommit: values.commit ?? execute('git', ['rev-parse', '--short', 'HEAD'], ROOT).trim(),
        concurrency,
        tools: Object.fromEntries(
            names.map((name) => [name, { label: toolNamed(name).label, version: versions[name] }]),
        ),
        sizes: results,
    }
    mkdirSync(dirname(values.out), { recursive: true })
    writeFileSync(values.out, `${JSON.stringify(report, null, 4)}\n`)
    console.log(`Wrote ${values.out}`)
}

if (import.meta.main) main()
