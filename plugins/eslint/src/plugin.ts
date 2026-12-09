import { definePlugin } from '@axle-rs/plugin'
import { findConfig, PACKAGE_FILES, taskName, toolTask } from '@axle-rs/plugin/javascript'

export default definePlugin({
    watch: ['**/eslint.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const lint = taskName(settings, 'lint', 'lint')
        return projects
            .filter((project) => findConfig(root, project.folder, 'eslint.config'))
            .flatMap((project) =>
                toolTask(root, project, {
                    name: lint,
                    command: 'eslint .',
                    scripts: ['eslint'],
                    settings: { inputs: ['default', '{root}/eslint.config.*'], outputs: [] },
                }),
            )
    },
})
