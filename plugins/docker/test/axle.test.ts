import { chmodSync, readFileSync, rmSync } from 'node:fs'
import { delimiter, join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, build, folder, repository, statuses, write } from '../../testing.mts'

const DOCKER = `const { readFileSync, writeFileSync } = require('node:fs')
const args = process.argv.slice(2)
const output = args.includes('--output') && args[args.indexOf('--output') + 1]
const image = readFileSync('dist/app.txt', 'utf8') + ' as ' + args[args.indexOf('--tag') + 1]
if (output) writeFileSync(output.split('dest=')[1], image)
console.log(image)
`

const docker = () => {
    const bin = folder({
        'docker.js': DOCKER,
        'docker.cmd': '@node "%~dp0docker.js" %*\r\n',
        docker: '#!/bin/sh\nexec node "$(dirname "$0")/docker.js" "$@"\n',
    })
    chmodSync(join(bin, 'docker'), 0o755)
    const path = Object.keys(process.env).find((name) => name.toUpperCase() === 'PATH') ?? 'PATH'
    return { ...process.env, [path]: [bin, process.env[path]].join(delimiter) }
}

it('builds the image after the package, and caches it only as an archive', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const settings = (extra: string) => `[plugins.docker]\nsource = "${plugin}"\n${extra}`
    const root = repository({
        '.gitignore': 'node_modules/\n.axle/\ndist/\n*.tar\n',
        'axle.toml': settings('archive = "{name}.tar"\n'),
        'packages/web/package.json': JSON.stringify({
            name: 'web',
            scripts: { build: 'node build.js' },
        }),
        'packages/web/build.js':
            "require('node:fs').mkdirSync('dist', { recursive: true })\nrequire('node:fs').writeFileSync('dist/app.txt', 'app')\n",
        'packages/web/Dockerfile': 'FROM scratch\nCOPY dist /\n',
    })
    const env = docker()
    const run = () => axle(root, ['run', 'docker-build', '--json'], env)
    const first = run()
    expect(first.status).toBe(0)
    expect(statuses(first)).toEqual([
        ['web#build', 'passed'],
        ['web#docker-build', 'passed'],
    ])
    const archive = join(root, 'packages/web/web.tar')
    expect(readFileSync(archive, 'utf8')).toBe('app as web:latest')
    rmSync(archive)
    expect(statuses(run())).toEqual([
        ['web#build', 'cached'],
        ['web#docker-build', 'cached'],
    ])
    expect(readFileSync(archive, 'utf8')).toBe('app as web:latest')
    write(root, { 'axle.toml': settings('') })
    for (let time = 0; time < 2; time += 1) {
        expect(statuses(run())).toContainEqual(['web#docker-build', 'passed'])
    }
}, 120_000)

it('writes a Dockerfile that prunes the repository and builds with its package manager', () => {
    const plugin = build(fileURLToPath(new URL('..', import.meta.url)))
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true }),
        'pnpm-workspace.yaml': 'packages:\n  - apps/*\n',
        'pnpm-lock.yaml': "lockfileVersion: '9.0'\n",
        'axle.toml': `[plugins.docker]\nsource = "${plugin}"\n`,
        'apps/web/package.json': JSON.stringify({
            name: 'web',
            scripts: { start: 'node server.js' },
        }),
    })
    const generate = (serve: string) => {
        rmSync(join(root, 'apps/web/Dockerfile'), { force: true })
        rmSync(join(root, 'apps/web/Dockerfile.dockerignore'), { force: true })
        const generated = axle(root, [
            'generate',
            'docker:dockerfile',
            '--set',
            'package=web',
            '--set',
            `serve=${serve}`,
            '--no-install',
        ])
        expect(generated.stderr).toBe('')
        return readFileSync(join(root, 'apps/web/Dockerfile'), 'utf8')
    }
    const { version } = JSON.parse(
        readFileSync(new URL('../../../npm/axle/package.json', import.meta.url), 'utf8'),
    ) as { version: string }
    const built = `FROM node:24-slim AS base
RUN corepack enable

FROM base AS prune
WORKDIR /repo
COPY . .
RUN pnpm dlx @axle-rs/axle@${version} prune web --docker

FROM base AS build
WORKDIR /repo
COPY --from=prune /repo/out/json/ .
RUN pnpm install --frozen-lockfile
COPY --from=prune /repo/out/full/ .
RUN pnpm exec axle run build --filter web

`
    expect(generate('node')).toBe(
        `${built}FROM build\nWORKDIR /repo/apps/web\nENV NODE_ENV=production PORT=3000\nEXPOSE 3000\nCMD ["pnpm", "start"]\n`,
    )
    expect(readFileSync(join(root, 'apps/web/Dockerfile.dockerignore'), 'utf8')).toBe(
        '**/node_modules\n.axle\n.git\nout\n',
    )
    expect(generate('static')).toBe(
        `${built}FROM nginx:alpine\nCOPY --from=build /repo/apps/web/dist /usr/share/nginx/html\nEXPOSE 80\n`,
    )
}, 120_000)
