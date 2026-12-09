import { start } from '@axle-rs/plugin/testing'
import { describe, expect, it } from 'vitest'

import { folder } from '../../testing.mts'
import plugin from '../src/plugin.ts'

const projects = [
    { name: '@acme/web', folder: 'apps/web' },
    { name: 'api', folder: 'services/api' },
    { name: 'docs', folder: 'apps/docs' },
]

const settings = {
    cache: false,
    dependsOn: ['build'],
    outputs: [],
    passThroughEnv: ['DOCKER_*', 'BUILDKIT_*'],
}

const tasks = async (files: Record<string, string>, given = {}) => {
    const axle = await start(plugin, { root: folder(files), settings: given })
    const found = await axle.tasks(projects)
    await axle.stop()
    return found
}

describe('the Docker plugin', () => {
    it('adds an image build for each Dockerfile, after the project is built', async () => {
        const root = folder({
            'apps/web/package.json': JSON.stringify({ name: '@acme/web', version: '1.2.0' }),
            'apps/web/Dockerfile': 'FROM nginx\n',
            'apps/web/Dockerfile.dockerignore': '',
            'services/api/Containerfile': 'FROM scratch\n',
            'services/api/worker.Dockerfile': 'FROM scratch\n',
            'services/api/Dockerfile.Debug': 'FROM scratch\n',
            'services/api/a.Dockerfile.b': 'FROM scratch\n',
            'services/api/Dockerfiles/README.md': '',
            'apps/docs/README.md': '',
        })
        const axle = await start(plugin, { root })
        expect(axle.initialized.capabilities).toEqual(['tasks'])
        expect(axle.initialized.watch).toEqual(
            expect.arrayContaining(['**/Dockerfile', '**/*.Dockerfile', '**/Containerfile.*']),
        )
        expect(await axle.tasks(projects)).toEqual([
            {
                project: '@acme/web',
                name: 'docker-build',
                command: 'docker build --file Dockerfile --tag acme/web:latest .',
                settings,
            },
            {
                project: 'api',
                name: 'docker-build',
                command: 'docker build --file Containerfile --tag api:latest .',
                settings,
            },
            {
                project: 'api',
                name: 'docker-build-Debug',
                command: 'docker build --file Dockerfile.Debug --tag api-debug:latest .',
                settings,
            },
            {
                project: 'api',
                name: 'docker-build-worker',
                command: 'docker build --file worker.Dockerfile --tag api-worker:latest .',
                settings,
            },
        ])
        await axle.stop()
    })

    it('builds a Dockerfile that runs axle prune from the repository root', async () => {
        const found = await tasks({
            'apps/web/Dockerfile':
                'FROM node:24-slim\nCOPY . .\nRUN npx --yes @axle-rs/axle@0.2.0 prune @acme/web --docker\n',
            'services/api/Dockerfile': 'FROM scratch\nRUN pnpm exec axle prune api\n',
            'apps/docs/Dockerfile': 'FROM scratch\n# axle pruned this once\n',
        })
        expect(found.map((task) => task.command)).toEqual([
            'docker build --file Dockerfile --tag acme/web:latest ../..',
            'docker build --file Dockerfile --tag api:latest ../..',
            'docker build --file Dockerfile --tag docs:latest .',
        ])
    })

    it('tags images as its settings say, with the package version when there is one', async () => {
        const found = await tasks(
            {
                'apps/web/package.json': JSON.stringify({ version: '1.2.0' }),
                'apps/web/Dockerfile': '',
                'services/api/Dockerfile': '',
            },
            { tags: ['ghcr.io/acme/{name}:{version}', 'ghcr.io/acme/{name}:edge'] },
        )
        expect(found.map((task) => task.command)).toEqual([
            'docker build --file Dockerfile --tag ghcr.io/acme/acme/web:1.2.0 --tag ghcr.io/acme/acme/web:edge .',
            'docker build --file Dockerfile --tag ghcr.io/acme/api:edge .',
        ])
    })

    it('writes the image to an archive and caches it when its settings say where', async () => {
        const [web] = await tasks(
            { 'apps/web/Dockerfile': '', 'apps/web/package.json': '{ "version": "2.0.0" }' },
            { archive: 'images/{name}-{version}.tar', build: 'image' },
        )
        expect(web).toEqual({
            project: '@acme/web',
            name: 'image',
            command:
                'docker build --file Dockerfile --tag acme/web:latest --output type=docker,dest=images/acme-web-2.0.0.tar .',
            settings: { ...settings, cache: true, outputs: ['images/acme-web-2.0.0.tar'] },
        })
    })

    it('quotes what the shell would split', async () => {
        const [web] = await tasks(
            { 'apps/web/Dockerfile': '' },
            { tags: ['{name}:latest'], archive: 'my images/{name}.tar' },
        )
        expect(web?.command).toBe(
            'docker build --file Dockerfile --tag acme/web:latest --output "type=docker,dest=my images/acme-web.tar" .',
        )
    })

    it('leaves the tasks out or refuses settings as its settings say', async () => {
        const files = { 'apps/web/Dockerfile': '' }
        expect(await tasks(files, { build: false })).toEqual([])
        await expect(tasks(files, { tags: 'latest' })).rejects.toThrow(
            'the setting tags has to be a list of image tags, not "latest"',
        )
    })

    it.each(['../image.tar', '/tmp/image.tar', '', 3])(
        'refuses the archive %j',
        async (archive) => {
            await expect(tasks({ 'apps/web/Dockerfile': '' }, { archive })).rejects.toThrow(
                'the setting archive has to be a file inside the project',
            )
        },
    )
})
