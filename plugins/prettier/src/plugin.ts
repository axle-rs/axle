import { existsSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin, type Project } from '@axle-rs/plugin'
import {
    CONFIG_EXTENSIONS,
    packageJson,
    PACKAGE_FILES,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

const CONFIGS = [
    '.prettierrc',
    ...['json', 'json5', 'yaml', 'yml', 'toml', ...CONFIG_EXTENSIONS].map(
        (extension) => `.prettierrc.${extension}`,
    ),
    ...CONFIG_EXTENSIONS.map((extension) => `prettier.config.${extension}`),
]

const configured = (root: string, folder: string) =>
    CONFIGS.some((file) => existsSync(join(root, folder, file))) ||
    packageJson(root, folder)?.['prettier'] !== undefined

const isRoot = (project: Project) => project.folder === '.' || project.folder === ''

const ignored = (root: string, project: Project) =>
    existsSync(join(root, '.gitignore'))
        ? ` --ignore-path ${'../'.repeat(project.folder.split('/').length)}.gitignore --ignore-path .gitignore --ignore-path .prettierignore`
        : ''

export default definePlugin({
    watch: [...CONFIGS.map((file) => `**/${file}`), ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const format = taskName(settings, 'format', 'format')
        const check = taskName(settings, 'check', 'format:check')
        const shared = configured(root, '.')
        const formatted = projects.filter(
            (project) => !isRoot(project) && (shared || configured(root, project.folder)),
        )
        return formatted.flatMap((project) => [
            ...toolTask(root, project, {
                name: format,
                command: `prettier --write .${ignored(root, project)}`,
                scripts: ['prettier --write .', 'prettier . --write', 'prettier -w .'],
                settings: { cache: false },
            }),
            ...toolTask(root, project, {
                name: check,
                command: `prettier --check .${ignored(root, project)}`,
                scripts: ['prettier --check .', 'prettier . --check', 'prettier -c .'],
                settings: {
                    inputs: [
                        'default',
                        '{root}/.gitignore',
                        ...CONFIGS.map((file) => `{root}/${file}`),
                    ],
                    outputs: [],
                },
            }),
        ])
    },
})
