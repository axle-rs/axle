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

const SEPARATE_BUILD = 'tsc -p tsconfig.build.json'

const SEPARATE = [SEPARATE_BUILD, 'tsc --project tsconfig.build.json']

const BUILDS = ['tsc', 'tsc -p .', 'tsc --project .', 'tsc -p tsconfig.json', ...SEPARATE]

const CHECKERS = ['svelte-check', 'vue-tsc', 'astro check', 'nuxt typecheck']

const words = (line: string) => line.trim().split(/\s+/).join(' ')

const checksItself = (root: string, project: Project) =>
    Object.values(packageJson(root, project.folder)?.scripts ?? {}).some(
        (script) =>
            typeof script === 'string' &&
            CHECKERS.some((checker) => words(script).includes(checker)),
    )

const script = (root: string, project: Project, name: string) => {
    const found = packageJson(root, project.folder)?.scripts?.[name]
    return typeof found === 'string' ? words(found) : undefined
}

const config = (root: string, folder: string) =>
    readFileSync(join(root, folder, 'tsconfig.json'), 'utf8')

const referencesOthers = (root: string, folder: string) =>
    /"references"\s*:/.test(config(root, folder))

const outputs = (root: string, folder: string): string[] | undefined => {
    const found = [...config(root, folder).matchAll(/"outDir"\s*:\s*"([^"]+)"/g)].map(
        (match) => match[1] ?? '',
    )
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
                const built = build ? script(root, project, build) : undefined
                const found =
                    built && BUILDS.includes(built) ? outputs(root, project.folder) : undefined
                return [
                    ...toolTask(root, project, {
                        name: typecheck,
                        command: referencesOthers(root, project.folder)
                            ? 'tsc -b --noEmit'
                            : 'tsc --noEmit',
                        scripts: [
                            'tsc --noEmit -p .',
                            'tsc -p . --noEmit',
                            'tsc -b --noEmit',
                            'tsc --noEmit -b',
                        ],
                        settings: { inputs: ['default', '{root}/tsconfig*.json'], outputs: [] },
                    }),
                    ...(build && found
                        ? toolTask(root, project, {
                              name: build,
                              command: built && SEPARATE.includes(built) ? SEPARATE_BUILD : 'tsc',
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
