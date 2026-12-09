import { definePlugin } from '@axle-rs/plugin'
import {
    CONFIG_EXTENSIONS,
    findConfig,
    PACKAGE_FILES,
    packageJson,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

const configured = (root: string, folder: string) =>
    findConfig(root, folder, 'jest.config', [...CONFIG_EXTENSIONS, 'json']) !== undefined ||
    packageJson(root, folder)?.['jest'] !== undefined

export default definePlugin({
    watch: ['**/jest.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const test = taskName(settings, 'test', 'test')
        return projects
            .filter((project) => configured(root, project.folder))
            .flatMap((project) =>
                toolTask(root, project, {
                    name: test,
                    command: 'jest',
                    settings: {
                        outputs: ['coverage/**'],
                        arguments: ['--runTestsByPath', '{testFiles}'],
                        fallbackArguments: [],
                    },
                }),
            )
    },
})
