import { spawnSync } from 'node:child_process'

export const REQUIRED = 'AXLE_TEST_TOOLCHAINS'

export function runIfInstalled(program: string, args: string[], env = process.env) {
    const result = spawnSync(program, args, { stdio: 'inherit' })
    if (result.error && 'code' in result.error && result.error.code === 'ENOENT') {
        if (env[REQUIRED]) {
            console.error(`${program} isn't installed, and ${REQUIRED} is set, so it has to be.`)
            return 1
        }
        console.log(`Skipped: ${program} isn't installed.`)
        return 0
    }
    return result.status ?? 1
}

if (import.meta.main) {
    const [program = '', ...args] = process.argv.slice(2)
    process.exit(runIfInstalled(program, args))
}
