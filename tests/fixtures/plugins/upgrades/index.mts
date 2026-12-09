import { readFileSync } from 'node:fs'
import { join, posix } from 'node:path'

import { definePlugin } from '../../../../npm/plugin/src/index.ts'
import { majorVersion, withVersions } from '../../../../npm/plugin/src/javascript.ts'

const read = (root: string, path: string) => {
    try {
        return readFileSync(join(root, path), 'utf8')
    } catch {
        return undefined
    }
}

await definePlugin({
    upgrade: (projects, { root }) => {
        const files = []
        const changes = []
        for (const project of projects) {
            const manifest = posix.join(project.folder, 'package.json')
            const before = read(root, manifest) ?? '{}'
            const version = JSON.parse(before).dependencies?.tool
            if (version === undefined || (majorVersion(version) ?? 2) >= 2) continue
            files.push({ path: manifest, contents: withVersions(before, { tool: '^2.0.0' }) })
            changes.push(`${project.name}: tool ${version} is now ^2.0.0`)
            const code = posix.join(project.folder, 'index.js')
            const source = read(root, code)
            if (source?.includes('start(')) {
                files.push({ path: code, contents: source.replaceAll('start(', 'run(') })
                changes.push(`${project.name}: start() is now run()`)
            }
        }
        return { files, changes }
    },
}).serve()
