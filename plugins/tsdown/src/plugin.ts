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
    { tool: 'tsdown', config: 'tsdown.config', built: 'Rebuilt in' },
    { tool: 'tsup', config: 'tsup.config', built: 'Build success in' },
]

export default definePlugin({
    watch: [...TOOLS.map(({ config }) => `**/${config}.*`), ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'build')
        const dev = taskName(settings, 'dev', 'dev')
        return projects.flatMap((project) => {
            const found = TOOLS.map((tool) => ({
                ...tool,
                file: findConfig(root, project.folder, tool.config),
            })).find(({ file }) => file)
            if (!found?.file) return []
            const config = readFileSync(join(root, project.folder, found.file), 'utf8')
            const output = outputsFrom(project.folder, config, 'outDir', 'dist')
            return [
                ...toolTask(root, project, {
                    name: build,
                    command: found.tool,
                    ...(output ? { settings: { outputs: output } } : {}),
                }),
                ...toolTask(root, project, {
                    name: dev,
                    command: `${found.tool} --watch`,
                    scripts: [`${found.tool} -w`],
                    settings: { persistent: true, ready: { log: found.built } },
                }),
            ]
        })
    },
})
