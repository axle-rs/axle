import { readdirSync, readFileSync } from 'node:fs'
import { join, posix, win32 } from 'node:path'

import { definePlugin, type Settings, type Task } from '@axle-rs/plugin'
import { packageJson, taskName } from '@axle-rs/plugin/javascript'

const DOCKERFILE = /^(?:(.+)\.)?(?:Dockerfile|Containerfile)(?:\.(.+))?$/
const PRUNES = /\baxle(?:@\S+)?\s+prune\b/

const image = (name: string) =>
    name
        .toLowerCase()
        .replace(/^@/, '')
        .replaceAll(/[^a-z0-9._/-]/g, '-')

const quoted = (text: string) => (/^[\w./:@=,-]+$/.test(text) ? text : `"${text}"`)

const dockerfiles = (root: string, folder: string) => {
    try {
        return readdirSync(join(root, folder), { withFileTypes: true })
            .filter((entry) => entry.isFile() && !entry.name.endsWith('.dockerignore'))
            .flatMap((entry) => {
                const match = DOCKERFILE.exec(entry.name)
                if (!match || (match[1] && match[2])) return []
                const text = readFileSync(join(root, folder, entry.name), 'utf8')
                return [
                    { file: entry.name, variant: match[1] ?? match[2], prunes: PRUNES.test(text) },
                ]
            })
            .toSorted(
                (a, b) =>
                    (a.variant ?? '').localeCompare(b.variant ?? '') ||
                    a.file.localeCompare(b.file),
            )
    } catch {
        return []
    }
}

const strings = (settings: Settings, key: string, fallback: string[]) => {
    const value = settings[key] ?? fallback
    if (Array.isArray(value) && value.every((entry) => typeof entry === 'string')) {
        return value
    }
    throw new Error(
        `the setting ${key} has to be a list of image tags, not ${JSON.stringify(value)}`,
    )
}

const archived = (settings: Settings) => {
    const archive = settings['archive']
    if (archive === undefined) return undefined
    if (
        typeof archive === 'string' &&
        archive.trim() !== '' &&
        !win32.isAbsolute(archive) &&
        !posix.normalize(archive.replaceAll('\\', '/')).startsWith('..')
    ) {
        return archive
    }
    throw new Error(
        `the setting archive has to be a file inside the project, not ${JSON.stringify(archive)}`,
    )
}

export default definePlugin({
    watch: [
        '**/Dockerfile',
        '**/Dockerfile.*',
        '**/*.Dockerfile',
        '**/Containerfile',
        '**/Containerfile.*',
        '**/*.Containerfile',
        '**/package.json',
    ],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'docker-build')
        const tags = strings(settings, 'tags', ['{name}:latest'])
        const archive = archived(settings)
        if (build === false) return []
        return projects.flatMap((project) => {
            const version = packageJson(root, project.folder)?.version
            const taken = new Set<string>()
            const top = posix.relative(`/${project.folder}`, '/') || '.'
            return dockerfiles(root, project.folder).flatMap(
                ({ file, variant, prunes }): Task[] => {
                    const name = variant ? `${build}-${variant}` : build
                    if (taken.has(name)) return []
                    taken.add(name)
                    const named = image(variant ? `${project.name}-${variant}` : project.name)
                    const fill = (text: string) =>
                        text.replaceAll('{name}', named).replaceAll('{version}', version ?? '')
                    const tagged = tags
                        .filter((tag) => version !== undefined || !tag.includes('{version}'))
                        .map((tag) => `--tag ${quoted(fill(tag))}`)
                    const output =
                        archive === undefined
                            ? undefined
                            : fill(archive.replaceAll('{name}', named.replaceAll('/', '-')))
                    return [
                        {
                            project: project.name,
                            name,
                            command: [
                                'docker build',
                                `--file ${quoted(file)}`,
                                ...tagged,
                                ...(output
                                    ? [`--output ${quoted(`type=docker,dest=${output}`)}`]
                                    : []),
                                prunes ? top : '.',
                            ].join(' '),
                            settings: {
                                cache: output !== undefined,
                                dependsOn: ['build'],
                                outputs: output ? [output] : [],
                                passThroughEnv: ['DOCKER_*', 'BUILDKIT_*'],
                            },
                        },
                    ]
                },
            )
        })
    },
})
