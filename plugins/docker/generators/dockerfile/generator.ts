import { readFileSync } from 'node:fs'
import { join } from 'node:path'

import type { GeneratorInput } from '@axle-rs/plugin/generators'

const MANAGERS = {
    npm: {
        image: 'node:24-slim',
        setup: [],
        dlx: 'npx --yes',
        install: 'npm ci',
        axle: 'npx --no axle',
        start: ['npm', 'start'],
    },
    pnpm: {
        image: 'node:24-slim',
        setup: ['RUN corepack enable'],
        dlx: 'pnpm dlx',
        install: 'pnpm install --frozen-lockfile',
        axle: 'pnpm exec axle',
        start: ['pnpm', 'start'],
    },
    yarn: {
        image: 'node:24-slim',
        setup: ['RUN corepack enable'],
        dlx: 'yarn dlx',
        install: 'yarn install --immutable',
        axle: 'yarn axle',
        start: ['yarn', 'start'],
    },
    bun: {
        image: 'oven/bun:1',
        setup: [],
        dlx: 'bunx',
        install: 'bun install --frozen-lockfile',
        axle: 'bunx axle',
        start: ['bun', 'run', 'start'],
    },
    nub: {
        image: 'node:24-slim',
        setup: ['RUN npm install --global @nubjs/nub'],
        dlx: 'nub dlx',
        install: 'nub ci',
        axle: 'nubx axle',
        start: ['nub', 'run', 'start'],
    },
    aube: {
        image: 'node:24-slim',
        setup: ['RUN npm install --global --ignore-scripts=false @endevco/aube'],
        dlx: 'aube dlx',
        install: 'aube ci',
        axle: 'aube exec axle',
        start: ['aube', 'run', 'start'],
    },
}

const startScript = (root: string, folder: string) => {
    try {
        const manifest: unknown = JSON.parse(
            readFileSync(join(root, folder, 'package.json'), 'utf8'),
        )
        return (manifest as { scripts?: Record<string, string> }).scripts?.['start']
    } catch {
        return undefined
    }
}

export default function generate({
    variables,
    projects,
    root,
    packageManager,
    axleVersion,
}: GeneratorInput<{ package: string; serve: 'node' | 'static'; output: string }>) {
    const { package: name, output } = variables
    const manager = MANAGERS[packageManager]
    const folder = projects.find((project) => project.name === name)?.path ?? '.'
    const serve =
        variables.serve === 'node' && startScript(root, folder) === undefined
            ? 'static'
            : variables.serve
    const built = [
        `FROM ${manager.image} AS base`,
        ...manager.setup,
        '',
        'FROM base AS prune',
        'WORKDIR /repo',
        'COPY . .',
        `RUN ${manager.dlx} @axle-rs/axle@${axleVersion} prune ${name} --docker`,
        '',
        'FROM base AS build',
        'WORKDIR /repo',
        'COPY --from=prune /repo/out/json/ .',
        `RUN ${manager.install}`,
        'COPY --from=prune /repo/out/full/ .',
        `RUN ${manager.axle} run build --filter ${name}`,
        '',
    ]
    const served =
        serve === 'static'
            ? [
                  'FROM nginx:alpine',
                  `COPY --from=build /repo/${folder}/${output} /usr/share/nginx/html`,
                  'EXPOSE 80',
              ]
            : [
                  'FROM build',
                  `WORKDIR /repo/${folder}`,
                  'ENV NODE_ENV=production PORT=3000',
                  'EXPOSE 3000',
                  `CMD ${JSON.stringify(manager.start).replaceAll(',', ', ')}`,
              ]
    return {
        Dockerfile: [...built, ...served, ''].join('\n'),
        'Dockerfile.dockerignore': ['**/node_modules', '.axle', '.git', 'out', ''].join('\n'),
    }
}
