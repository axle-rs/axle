import { readFileSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin, type Task } from '@axle-rs/plugin'
import {
    findConfig,
    outputGlob,
    PACKAGE_FILES,
    packageJson,
    packageManager,
    readOption,
    taskName,
    toolTask,
} from '@axle-rs/plugin/javascript'

const EXTENSIONS = ['js', 'mjs', 'cjs', 'ts', 'mts']

type Found = string | null | undefined

const outputs = (folder: string, outdir: Found, outfile: Found): string[] | undefined => {
    if (outdir === null || outfile === null || (outdir === undefined && outfile === undefined)) {
        return undefined
    }
    const found = [
        outdir === undefined ? undefined : outputGlob(folder, outdir),
        outfile === undefined ? undefined : outputGlob(folder, outfile)?.replace(/\/\*\*$/, ''),
    ].filter((output) => output !== undefined)
    return found.length > 0 ? found : undefined
}

const flag = (words: string[], name: string): Found => {
    const values = words.flatMap((word, index) => {
        if (word.startsWith(`--${name}=`)) return [word.slice(name.length + 3)]
        if (word === `--${name}`) return [words[index + 1] ?? '']
        return []
    })
    if (values.length === 0) return undefined
    const [value] = values
    return values.length === 1 && value && !/["'$`]/.test(value) ? value : null
}

const words = (line: string) => line.trim().split(/\s+/)

const CLI = /^esbuild\s/

export default definePlugin({
    watch: ['**/esbuild.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const build = taskName(settings, 'build', 'build')
        if (build === false) return []
        return projects.flatMap((project): Task[] => {
            const script = packageJson(root, project.folder)?.scripts?.[build]
            const file = findConfig(root, project.folder, 'esbuild.config', EXTENSIONS)
            if (file) {
                const command = `node ${file}`
                if (typeof script === 'string' && words(script).join(' ') !== command) return []
                const config = readFileSync(join(root, project.folder, file), 'utf8')
                const found = outputs(
                    project.folder,
                    readOption(config, 'outdir'),
                    readOption(config, 'outfile'),
                )
                return [
                    {
                        project: project.name,
                        name: build,
                        command: packageManager(root) === 'yarn' ? `yarn ${command}` : command,
                        ...(found ? { settings: { outputs: found } } : {}),
                    },
                ]
            }
            if (typeof script !== 'string' || !CLI.test(script.trim()) || /[;&|<>]/.test(script)) {
                return []
            }
            const used = words(script)
            const found = outputs(project.folder, flag(used, 'outdir'), flag(used, 'outfile'))
            return toolTask(root, project, {
                name: build,
                command: used.join(' '),
                ...(found ? { settings: { outputs: found } } : {}),
            })
        })
    },
})
