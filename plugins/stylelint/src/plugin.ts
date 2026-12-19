import { existsSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin } from '@axle-rs/plugin'
import {
    CONFIG_EXTENSIONS,
    packageJson,
    PACKAGE_FILES,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

const CONFIGS = [
    '.stylelintrc',
    ...['json', 'yaml', 'yml', ...CONFIG_EXTENSIONS].map(
        (extension) => `.stylelintrc.${extension}`,
    ),
    ...CONFIG_EXTENSIONS.map((extension) => `stylelint.config.${extension}`),
]

export default definePlugin({
    watch: [...CONFIGS.map((file) => `**/${file}`), ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const lint = taskName(settings, 'lint', 'lint:css')
        return projects
            .filter(
                (project) =>
                    CONFIGS.some((file) => existsSync(join(root, project.folder, file))) ||
                    packageJson(root, project.folder)?.['stylelint'] !== undefined,
            )
            .flatMap((project) =>
                toolTask(root, project, {
                    name: lint,
                    command: 'stylelint "**/*.css" --allow-empty-input',
                    scripts: [
                        'stylelint "**/*.css"',
                        "stylelint '**/*.css'",
                        'stylelint **/*.css',
                        "stylelint '**/*.css' --allow-empty-input",
                        'stylelint **/*.css --allow-empty-input',
                    ],
                    settings: {
                        inputs: ['default', ...CONFIGS.map((file) => `{root}/${file}`)],
                        outputs: [],
                    },
                }),
            )
    },
})
