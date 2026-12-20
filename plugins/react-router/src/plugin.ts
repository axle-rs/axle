import { definePlugin } from '@axle-rs/plugin'
import { findConfig, PACKAGE_FILES, taskName, toolTask } from '@axle-rs/plugin/javascript'

export default definePlugin({
    watch: ['**/react-router.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'build')
        const dev = taskName(settings, 'dev', 'dev')
        const start = taskName(settings, 'start', 'start')
        const typecheck = taskName(settings, 'typecheck', 'typecheck')
        const apps = projects.filter((project) =>
            findConfig(root, project.folder, 'react-router.config'),
        )
        return apps.flatMap((project) => [
            ...toolTask(root, project, {
                name: build,
                command: 'react-router build',
                settings: { outputs: ['build/**'] },
            }),
            ...toolTask(root, project, {
                name: dev,
                command: 'react-router dev',
                settings: { persistent: true, ready: { log: 'Local' } },
            }),
            ...toolTask(root, project, {
                name: start,
                command: 'react-router-serve ./build/server/index.js',
                settings: {
                    persistent: true,
                    ready: { log: '[react-router-serve]' },
                    ...(build ? { dependsOn: [build] } : {}),
                },
            }),
            ...toolTask(root, project, {
                name: typecheck,
                command: ['react-router typegen', 'tsc'],
                settings: { outputs: ['.react-router/**'] },
            }),
        ])
    },
})
