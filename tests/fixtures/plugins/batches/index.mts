import { appendFileSync, existsSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin } from '../../../../npm/plugin/src/index.ts'

await definePlugin({
    tasks: (projects) =>
        projects
            .filter((project) => project.folder.startsWith('packages/'))
            .map((project) => ({
                project: project.name,
                name: 'check',
                command: 'check --strict',
                settings: { batch: true },
            })),
    batch: (jobs, print, { root }) => {
        mkdirSync(join(root, '.axle'), { recursive: true })
        appendFileSync(
            join(root, '.axle', 'batches.log'),
            `${jobs.map((job) => job.task).join(' ')}\n`,
        )
        return jobs.map((job) => {
            print(job.task, `${[job.command, ...job.arguments].join(' ')} in ${job.folder}`)
            const broken = existsSync(join(root, job.folder, 'broken'))
            if (broken) print(job.task, `${job.project} is broken`, 'stderr')
            return { task: job.task, exitCode: broken ? 1 : 0 }
        })
    },
}).serve()
