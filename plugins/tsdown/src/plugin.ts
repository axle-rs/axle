import { readFileSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin } from '@axle-rs/plugin'
import {
    findConfig,
    outputsFrom,
    PACKAGE_FILES,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

const TOOLS = [
    { tool: 'tsdown', config: 'tsdown.config' },
    { tool: 'tsup', config: 'tsup.config' },
]

export default definePlugin({
    watch: [...TOOLS.map(({ config }) => `**/${config}.*`), ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'build')
        return projects.flatMap((project) => {
            const found = TOOLS.map(({ tool, config }) => ({
                tool,
                file: findConfig(root, project.folder, config),
            })).find(({ file }) => file)
            if (!found?.file) return []
            const config = readFileSync(join(root, project.folder, found.file), 'utf8')
            const output = outputsFrom(project.folder, config, 'outDir', 'dist')
            return toolTask(root, project, {
                name: build,
                command: found.tool,
                ...(output ? { settings: { outputs: output } } : {}),
            })
        })
    },
})
