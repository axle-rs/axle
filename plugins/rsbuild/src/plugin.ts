import { readFileSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin, type TaskSettings } from '@axle-rs/plugin'
import {
    findConfig,
    outputGlob,
    PACKAGE_FILES,
    readOption,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

const READY: TaskSettings = { persistent: true, ready: { log: 'Local' } }

const DIST_ROOT = /distPath\s*:\s*\{\s*root\s*:\s*(['"])([^'"`$\\]+)\1\s*[,}]/g

const outputs = (folder: string, config: string): string[] | undefined => {
    const roots = [...config.matchAll(DIST_ROOT)].map((match) => match[2] ?? '')
    const mentioned = /(?<![\w$.])distPath\s*:/g
    const named = [...config.matchAll(mentioned)].length
    let dist = 'dist'
    if (named > 0) {
        if (roots.length !== named || new Set(roots).size !== 1) return undefined
        dist = roots[0] ?? 'dist'
    } else if (readOption(config, 'root') !== undefined) {
        return undefined
    }
    const output = outputGlob(folder, dist)
    return output ? [output] : undefined
}

export default definePlugin({
    watch: ['**/rsbuild.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'build')
        const dev = taskName(settings, 'dev', 'dev')
        const preview = taskName(settings, 'preview', 'preview')
        return projects.flatMap((project) => {
            const file = findConfig(root, project.folder, 'rsbuild.config')
            if (!file) return []
            const found = outputs(
                project.folder,
                readFileSync(join(root, project.folder, file), 'utf8'),
            )
            return [
                ...toolTask(root, project, {
                    name: build,
                    command: 'rsbuild build',
                    ...(found ? { settings: { outputs: found } } : {}),
                }),
                ...toolTask(root, project, {
                    name: dev,
                    command: 'rsbuild dev',
                    scripts: ['rsbuild'],
                    settings: READY,
                }),
                ...toolTask(root, project, {
                    name: preview,
                    command: 'rsbuild preview',
                    settings: build ? { ...READY, dependsOn: [build] } : READY,
                }),
            ]
        })
    },
})
