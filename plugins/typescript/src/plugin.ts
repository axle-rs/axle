import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin, type Project } from '@axle-rs/plugin'
import {
    outputGlob,
    packageJson,
    PACKAGE_FILES,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

const BUILDS = ['tsc', 'tsc -p .', 'tsc --project .', 'tsc -p tsconfig.json']

const CHECKERS = ['svelte-check', 'vue-tsc', 'astro check', 'nuxt typecheck']

const words = (line: string) => line.trim().split(/\s+/).join(' ')

const checksItself = (root: string, project: Project) =>
    Object.values(packageJson(root, project.folder)?.scripts ?? {}).some(
        (script) =>
            typeof script === 'string' &&
            CHECKERS.some((checker) => words(script).includes(checker)),
    )

const builds = (root: string, project: Project, name: string) => {
    const script = packageJson(root, project.folder)?.scripts?.[name]
    return typeof script === 'string' && BUILDS.includes(words(script))
}

const outputs = (root: string, folder: string): string[] | undefined => {
    const config = readFileSync(join(root, folder, 'tsconfig.json'), 'utf8')
    const found = [...config.matchAll(/"outDir"\s*:\s*"([^"]+)"/g)].map((match) => match[1] ?? '')
    if (found.length !== 1 || !found[0]) return undefined
    const output = outputGlob(folder, found[0])
    return output ? [output, '*.tsbuildinfo'] : undefined
}

export default definePlugin({
    watch: ['**/tsconfig.json', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const typecheck = taskName(settings, 'typecheck', 'typecheck')
        const build = taskName(settings, 'build', 'build')
        return projects
            .filter((project) => existsSync(join(root, project.folder, 'tsconfig.json')))
            .filter((project) => !checksItself(root, project))
            .flatMap((project) => {
                const found =
                    build && builds(root, project, build)
                        ? outputs(root, project.folder)
                        : undefined
                return [
                    ...toolTask(root, project, {
                        name: typecheck,
                        command: 'tsc --noEmit',
                        scripts: ['tsc --noEmit -p .', 'tsc -p . --noEmit'],
                        settings: { inputs: ['default', '{root}/tsconfig*.json'], outputs: [] },
                    }),
                    ...(build && found
                        ? toolTask(root, project, {
                              name: build,
                              command: 'tsc',
                              scripts: BUILDS,
                              settings: {
                                  inputs: ['default', '{root}/tsconfig*.json'],
                                  outputs: found,
                              },
                          })
                        : []),
                ]
            })
    },
})
