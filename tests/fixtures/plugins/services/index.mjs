import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

import { serve } from '../serve.mjs'

const services = (root) => {
    const folder = join(root, 'services')
    if (!existsSync(folder)) return []
    return readdirSync(folder)
        .filter((name) => existsSync(join(folder, name, 'service.json')))
        .map((name) => ({
            folder: `services/${name}`,
            ...JSON.parse(readFileSync(join(folder, name, 'service.json'), 'utf8')),
        }))
}

serve({
    initialize: () => ({
        protocol: 1,
        capabilities: ['discover', 'tasks', 'dependencies'],
        watch: ['services/*/service.json'],
    }),
    discover: (_, root) => ({
        projects: services(root).map(({ name, folder, dependsOn = [], lockfile = [] }) => ({
            name,
            folder,
            dependencies: dependsOn,
            lockfile,
        })),
    }),
    tasks: (_, root) => ({
        tasks: services(root).flatMap(({ name, tasks = {} }) =>
            Object.entries(tasks).map(([task, command]) => ({
                project: name,
                name: task,
                command,
                settings: { outputs: ['out/**'] },
            })),
        ),
    }),
    dependencies: (_, root) => ({
        dependencies: services(root).flatMap(({ name, usedBy = [] }) =>
            usedBy.map((user) => ({ from: user, to: name })),
        ),
    }),
})
