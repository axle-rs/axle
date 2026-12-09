import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

export const bootstrapSteps = () => [
    { label: 'Rust toolchain from rust-toolchain.toml', command: 'rustup toolchain install' },
    { label: 'Rust crates', command: 'cargo fetch --locked' },
    { label: 'npm packages', command: 'pnpm install --frozen-lockfile' },
    { label: 'Git hook that runs pnpm check', command: 'git config core.hooksPath .githooks' },
]

export const missingTools = (has: (tool: string) => boolean) =>
    ['rustup', 'cargo', 'pnpm', 'git'].filter((tool) => !has(tool))

const has = (tool: string) =>
    spawnSync(`${tool} --version`, { shell: true, stdio: 'ignore' }).status === 0

if (import.meta.main) {
    const root = fileURLToPath(new URL('..', import.meta.url))
    const missing = missingTools(has)
    if (missing.length) {
        console.error(`bootstrap: install these first: ${missing.join(', ')}`)
        process.exit(1)
    }
    for (const { label, command } of bootstrapSteps()) {
        console.log(`\n> ${label}: ${command}`)
        const result = spawnSync(command, { cwd: root, shell: true, stdio: 'inherit' })
        if (result.status !== 0) {
            console.error(`bootstrap: "${command}" failed`)
            process.exit(result.status ?? 1)
        }
    }
    console.log('\nBootstrap done. Run pnpm build, then pnpm test.')
}
