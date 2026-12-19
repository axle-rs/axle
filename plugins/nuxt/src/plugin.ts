import { definePlugin, type TaskSettings } from '@axle-rs/plugin'
import { findConfig, PACKAGE_FILES, taskName, toolTask } from '@axle-rs/plugin/javascript'

const PERSISTENT: TaskSettings = { persistent: true }

export default definePlugin({
    watch: ['**/nuxt.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'build')
        const dev = taskName(settings, 'dev', 'dev')
        const preview = taskName(settings, 'preview', 'preview')
        return projects.flatMap((project) =>
            !findConfig(root, project.folder, 'nuxt.config')
                ? []
                : [
                      ...toolTask(root, project, {
                          name: build,
                          command: 'nuxt build',
                          scripts: ['nuxi build'],
                          settings: { outputs: ['.output/**', '.nuxt/**'] },
                      }),
                      ...toolTask(root, project, {
                          name: dev,
                          command: 'nuxt dev',
                          scripts: ['nuxi dev'],
                          settings: { ...PERSISTENT, ready: { log: 'Ready in' } },
                      }),
                      ...toolTask(root, project, {
                          name: preview,
                          command: 'nuxt preview',
                          scripts: ['nuxi preview'],
                          settings: build ? { ...PERSISTENT, dependsOn: [build] } : PERSISTENT,
                      }),
                  ],
        )
    },
})
