export type Action = 'add' | 'exec' | 'create' | 'dlx' | 'install' | 'run'

export const MANAGERS = [
    ['pnpm', 'pnpm'],
    ['npm', 'npm'],
    ['Yarn', 'yarn'],
    ['Bun', 'bun'],
] as const

type Manager = (typeof MANAGERS)[number][1]

const COMMANDS: Record<Action, Record<Manager, string>> = {
    add: {
        pnpm: 'pnpm add -D',
        npm: 'npm install -D',
        yarn: 'yarn add -D',
        bun: 'bun add --dev',
    },
    exec: {
        pnpm: 'pnpm exec',
        npm: 'npx',
        yarn: 'yarn',
        bun: 'bunx',
    },
    create: {
        pnpm: 'pnpm create',
        npm: 'npm create',
        yarn: 'yarn create',
        bun: 'bun create',
    },
    dlx: {
        pnpm: 'pnpm dlx',
        npm: 'npx',
        yarn: 'yarn dlx',
        bun: 'bunx',
    },
    install: {
        pnpm: 'pnpm install',
        npm: 'npm install',
        yarn: 'yarn install',
        bun: 'bun install',
    },
    run: {
        pnpm: 'pnpm run',
        npm: 'npm run',
        yarn: 'yarn run',
        bun: 'bun run',
    },
}

export function command(manager: Manager, action: Action, name?: string, args?: string): string {
    const program = COMMANDS[action][manager]
    const named = action === 'create' && manager === 'npm' ? `${name}@latest` : name
    return [program, named, args].filter(Boolean).join(' ')
}
