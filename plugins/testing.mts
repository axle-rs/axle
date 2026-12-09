import { execSync, spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { delimiter, dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const repositoryRoot = fileURLToPath(new URL('..', import.meta.url))
const binary = join(
    repositoryRoot,
    'target/debug',
    process.platform === 'win32' ? 'axle.exe' : 'axle',
)

export type Files = Record<string, string>

export function build(plugin: string): string {
    if (!existsSync(binary)) throw new Error(`${binary} is missing; run cargo build first`)
    const { scripts } = JSON.parse(readFileSync(join(plugin, 'package.json'), 'utf8')) as {
        scripts: Record<string, string>
    }
    execSync(scripts['build'] ?? '', {
        cwd: plugin,
        stdio: 'pipe',
        env: {
            ...process.env,
            PATH: [join(plugin, 'node_modules/.bin'), process.env['PATH']].join(delimiter),
        },
    })
    return plugin.replaceAll('\\', '/')
}

export function write(root: string, files: Files): void {
    for (const [path, text] of Object.entries(files)) {
        mkdirSync(dirname(join(root, path)), { recursive: true })
        writeFileSync(join(root, path), text)
    }
}

export function folder(files: Files): string {
    const root = mkdtempSync(join(tmpdir(), 'axle-plugin-'))
    write(root, files)
    return root
}

export function tool(name: string, script: string): Files {
    return {
        [`tools/${name}/package.json`]: JSON.stringify({ name, version: '1.0.0', bin: 'cli.js' }),
        [`tools/${name}/cli.js`]: `#!/usr/bin/env node\n${script}`,
    }
}

export function repository(files: Files): string {
    const root = folder({
        'package.json': JSON.stringify({
            name: 'root',
            private: true,
            workspaces: ['packages/*'],
        }),
        '.gitignore': 'node_modules/\n.axle/\ndist/\n',
        ...files,
    })
    execSync('npm install --offline --no-audit --no-fund', { cwd: root, stdio: 'pipe' })
    return root
}

interface Ran {
    status: number | null
    stdout: string
    stderr: string
}

export function axle(root: string, args: string[], env: NodeJS.ProcessEnv = process.env): Ran {
    const kept = Object.fromEntries(
        Object.entries(env).filter(([name]) => !name.startsWith('AXLE_')),
    )
    return spawnSync(binary, args, {
        cwd: root,
        encoding: 'utf8',
        env: { ...kept, AXLE_CACHE: 'local:rw', AXLE_CACHE_DIR: join(root, '.axle/cache') },
    })
}

export function statuses({ stdout }: Ran): [unknown, unknown][] {
    return stdout
        .split('\n')
        .filter((line) => line.startsWith('{'))
        .map((line) => JSON.parse(line) as Record<string, unknown>)
        .filter((event) => event['event'] === 'task-finished')
        .map((event) => [event['task'], event['status']])
}

export function listed({ stdout }: Ran): Record<string, Record<string, unknown>> {
    const { packages } = JSON.parse(stdout) as {
        packages: { name: string; tasks: { name: string }[] }[]
    }
    return Object.fromEntries(
        packages.flatMap((found) =>
            found.tasks.map((task) => [`${found.name}#${task.name}`, task]),
        ),
    )
}
