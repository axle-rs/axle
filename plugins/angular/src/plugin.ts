import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin, type TaskSettings } from '@axle-rs/plugin'
import { outputGlob, PACKAGE_FILES, taskName, toolTask } from '@axle-rs/plugin/javascript'

interface Target {
    options?: { outputPath?: unknown }
}

interface Workspace {
    projects?: Record<
        string,
        { architect?: Record<string, Target>; targets?: Record<string, Target> }
    >
}

const outputPath = (name: string, target: Target | undefined) => {
    const path = target?.options?.outputPath ?? `dist/${name}`
    if (typeof path === 'string') return path
    const base = (path as { base?: unknown } | null)?.base
    return typeof base === 'string' ? base : undefined
}

const parsed = (text: string): Workspace | undefined => {
    try {
        return JSON.parse(text) as Workspace
    } catch {
        return undefined
    }
}

const outputs = (folder: string, workspace: Workspace | undefined): string[] | undefined => {
    if (workspace === undefined) return undefined
    const found = Object.entries(workspace.projects ?? {}).map(([name, project]) => {
        const path = outputPath(name, (project.architect ?? project.targets)?.['build'])
        return path === undefined ? undefined : outputGlob(folder, path)
    })
    return found.length > 0 && found.every((output) => output !== undefined)
        ? [...new Set(found)]
        : undefined
}

export default definePlugin({
    watch: ['**/angular.json', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'build')
        const dev = taskName(settings, 'dev', 'dev')
        const test = taskName(settings, 'test', 'test')
        return projects.flatMap((project) => {
            const file = join(root, project.folder, 'angular.json')
            if (!existsSync(file)) return []
            const workspace = parsed(readFileSync(file, 'utf8'))
            if (workspace !== undefined && typeof workspace.projects !== 'object') return []
            const found = outputs(project.folder, workspace)
            const tested = Object.values(workspace?.projects ?? {}).some(
                (entry) => (entry.architect ?? entry.targets)?.['test'] !== undefined,
            )
            const served: TaskSettings = { persistent: true, ready: { log: 'Local:' } }
            return [
                ...toolTask(root, project, {
                    name: build,
                    command: 'ng build',
                    ...(found ? { settings: { outputs: found } } : {}),
                }),
                ...toolTask(root, project, { name: dev, command: 'ng serve', settings: served }),
                ...(tested
                    ? toolTask(root, project, {
                          name: test,
                          command: 'ng test --watch=false',
                          settings: { outputs: ['coverage/**'] },
                      })
                    : []),
            ]
        })
    },
})
