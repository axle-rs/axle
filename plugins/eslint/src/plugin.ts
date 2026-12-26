import { definePlugin } from '@axle-rs/plugin'
import {
    findConfig,
    PACKAGE_FILES,
    packageJson,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

const ALONGSIDE = 'lint:eslint'

export default definePlugin({
    watch: ['**/eslint.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const lint = taskName(settings, 'lint', 'lint')
        return projects
            .filter((project) => findConfig(root, project.folder, 'eslint.config'))
            .flatMap((project) => {
                const task = (name: string | false) =>
                    toolTask(root, project, {
                        name,
                        command: 'eslint .',
                        scripts: ['eslint'],
                        settings: { inputs: ['default', '{root}/eslint.config.*'], outputs: [] },
                    })
                const found = task(lint)
                if (found.length > 0 || lint !== 'lint') return found
                const script = packageJson(root, project.folder)?.scripts?.['lint']
                return typeof script === 'string' && !script.includes('eslint')
                    ? task(ALONGSIDE)
                    : found
            })
    },
})
