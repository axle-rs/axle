import { existsSync, globSync, readFileSync } from 'node:fs'
import { basename, dirname, join } from 'node:path'

import { definePlugin } from '@axle-rs/plugin'

const SKIPPED = new Set(['.git', 'node_modules'])

const targets = (makefile: string) =>
    [...readFileSync(makefile, 'utf8').matchAll(/^([A-Za-z][\w-]*):(?!=)/gm)].flatMap(
        ([, target]) => (target ? [target] : []),
    )

export default definePlugin({
    watch: ['**/Makefile'],
    discover: (known, { root }) => {
        const taken = new Set(known.map((project) => project.folder))
        return globSync('**/Makefile', {
            cwd: root,
            exclude: (path) => SKIPPED.has(basename(path)),
        })
            .map((file) => dirname(file).replaceAll('\\', '/'))
            .filter((folder) => folder !== '.' && !taken.has(folder))
            .map((folder) => ({ name: basename(folder), folder }))
    },
    tasks: (projects, { root }) =>
        projects.flatMap((project) => {
            const makefile = join(root, project.folder, 'Makefile')
            if (!existsSync(makefile)) return []
            return targets(makefile).map((target) => ({
                project: project.name,
                name: target,
                command: `make ${target}`,
            }))
        }),
})
