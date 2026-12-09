import { definePlugin, type TaskSettings } from '@axle-rs/plugin'
import {
    findConfig,
    hasDependency,
    PACKAGE_FILES,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

const READY: TaskSettings = { persistent: true, ready: { log: 'Local' } }
const CHECK = ['svelte-kit sync', 'svelte-check --tsconfig ./tsconfig.json']

export default definePlugin({
    watch: ['**/svelte.config.*', '**/vite.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'build')
        const dev = taskName(settings, 'dev', 'dev')
        const preview = taskName(settings, 'preview', 'preview')
        const check = taskName(settings, 'typecheck', 'typecheck')
        const apps = projects.filter(
            (project) =>
                hasDependency(root, project.folder, '@sveltejs/kit') &&
                (findConfig(root, project.folder, 'svelte.config') !== undefined ||
                    findConfig(root, project.folder, 'vite.config') !== undefined),
        )
        return apps.flatMap((project) => [
            ...toolTask(root, project, {
                name: build,
                command: 'vite build',
                settings: { outputs: ['.svelte-kit/output/**', 'build/**'] },
            }),
            ...toolTask(root, project, {
                name: dev,
                command: 'vite dev',
                scripts: ['vite'],
                settings: READY,
            }),
            ...toolTask(root, project, {
                name: preview,
                command: 'vite preview',
                settings: build ? { ...READY, dependsOn: [build] } : READY,
            }),
            ...toolTask(root, project, {
                name: check,
                command: CHECK,
                scripts: ['svelte-check', 'svelte-check --tsconfig ./tsconfig.json'],
                settings: { outputs: [] },
            }),
        ])
    },
})
