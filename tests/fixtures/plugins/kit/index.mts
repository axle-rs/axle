import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin } from '../../../../npm/plugin/src/index.ts'

interface Service {
    name: string
    dependsOn?: string[]
    tasks?: Record<string, string>
}

const services = (root: string) => {
    const folder = join(root, 'services')
    if (!existsSync(folder)) return []
    return readdirSync(folder)
        .filter((name) => existsSync(join(folder, name, 'service.json')))
        .map((name) => ({
            folder: `services/${name}`,
            ...(JSON.parse(readFileSync(join(folder, name, 'service.json'), 'utf8')) as Service),
        }))
}

await definePlugin({
    watch: ['services/*/service.json'],
    discover: (_, { root }) =>
        services(root).map(({ name, folder, dependsOn = [] }) => ({
            name,
            folder,
            dependencies: dependsOn,
        })),
    tasks: (_, { root }) =>
        services(root).flatMap(({ name, tasks = {} }) =>
            Object.entries(tasks).map(([task, command]) => ({
                project: name,
                name: task,
                command,
            })),
        ),
    hooks: {
        after: (run, { root }) => {
            mkdirSync(join(root, '.axle'), { recursive: true })
            writeFileSync(join(root, '.axle', 'kit-after.json'), JSON.stringify(run))
        },
    },
}).serve()
