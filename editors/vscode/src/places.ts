import { relative, sep } from 'node:path'

import type { Location, Project, Repository, Task } from './model.ts'

export const fileIn = (root: string, path: string) => relative(root, path).split(sep).join('/')

export const taskId = (project: Project, task: Task) => `${project.name}#${task.name}`

const inside = (folder: string, file: string) =>
    folder === '.' || file === folder || file.startsWith(`${folder}/`)

export function owner(repository: Repository, file: string): Project | undefined {
    let deepest: Project | undefined
    for (const project of repository.packages) {
        if (!inside(project.path, file)) continue
        if (!deepest || project.path.length > deepest.path.length) deepest = project
    }
    return deepest
}

type Lens = { line: number; task: string }

export function lenses(repository: Repository, file: string): Lens[] {
    return repository.packages.flatMap((project) =>
        project.tasks
            .filter((task) => task.definedAt?.file === file)
            .map((task) => ({
                line: (task.definedAt?.line ?? 1) - 1,
                task: taskId(project, task),
            })),
    )
}

export const taskNames = (repository: Repository): string[] =>
    [
        ...new Set(
            repository.packages.flatMap((project) => project.tasks.map((task) => task.name)),
        ),
    ].toSorted()

export function definedAt(repository: Repository, name: string): Location | undefined {
    const split = name.indexOf('#')
    if (split < 0) return undefined
    return (
        repository.packages
            .find((project) => project.name === name.slice(0, split))
            ?.tasks.find((task) => task.name === name.slice(split + 1))?.definedAt ?? undefined
    )
}
