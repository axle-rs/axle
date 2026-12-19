import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

import { definePlugin, type DescribedProject, type Severity, type Violation } from '@axle-rs/plugin'

type Level = Severity | 'off'

type Rule = {
    severity?: Level
    tags?: string[]
    scripts?: string[]
    packages?: string[]
    files?: string[]
}

export type Settings = Record<string, boolean | Rule | Rule[]>

const MANIFEST = 'package.json'
const LEVELS = new Set<unknown>(['error', 'warning', 'off'])
const DECLARING = ['dependencies', 'devDependencies', 'peerDependencies', 'optionalDependencies']

interface Project extends DescribedProject {
    root: string
}

interface Manifest {
    path: string
    text: string
    json: Record<string, unknown>
}

type Found = Omit<Violation, 'rule' | 'project' | 'severity'>

interface Check {
    needs?: keyof Rule
    manifest?: boolean
    run: (project: Project, rule: Rule, manifest: Manifest) => Found[]
}

const inside = (folder: string, file: string) => (folder === '' ? file : `${folder}/${file}`)

const line = (text: string, key: string) => {
    const index = text.split('\n').findIndex((found) => found.includes(`${JSON.stringify(key)}:`))
    return index === -1 ? {} : { line: index + 1 }
}

const NONE: Manifest = { path: '', text: '', json: {} }

const parsed = (text: string): unknown => {
    try {
        return JSON.parse(text)
    } catch {
        return undefined
    }
}

const read = (project: Project): Manifest | undefined => {
    const path = inside(project.folder, MANIFEST)
    const file = join(project.root, path)
    if (!existsSync(file)) return undefined
    const text = readFileSync(file, 'utf8')
    const json = parsed(text)
    return typeof json === 'object' && json !== null && !Array.isArray(json)
        ? { path, text, json: json as Record<string, unknown> }
        : { path, text, json: {} }
}

const CHECKS: Record<string, Check> = {
    readme: {
        run: (project) =>
            readdirSync(join(project.root, project.folder)).some((name) =>
                /^readme(\.|$)/i.test(name),
            )
                ? []
                : [
                      {
                          message: 'has no README',
                          ...(project.folder ? { file: project.folder } : {}),
                          hint: `Add a README.md to ${project.folder || 'the root'} that says what ${project.name} is for.`,
                      },
                  ],
    },
    license: {
        manifest: true,
        run: (_, __, { path, text, json }) =>
            typeof json['license'] === 'string' && json['license'].trim() !== ''
                ? []
                : [
                      {
                          message: 'has no license',
                          file: path,
                          ...line(text, 'license'),
                          hint: `Add "license" to ${path}, such as "MIT".`,
                      },
                  ],
    },
    repository: {
        manifest: true,
        run: (project, _, { path, text, json }) => {
            const { repository } = json
            const directory =
                typeof repository === 'object' && repository !== null
                    ? (repository as Record<string, unknown>)['directory']
                    : undefined
            if (directory === project.folder) return []
            return [
                {
                    message:
                        typeof directory === 'string'
                            ? `has repository.directory ${JSON.stringify(directory)}, but the package is in ${project.folder}`
                            : 'has no repository.directory',
                    file: path,
                    ...line(text, typeof directory === 'string' ? 'directory' : 'repository'),
                    hint: `Set "repository" in ${path} to an object with "type", "url" and "directory": "${project.folder}".`,
                },
            ]
        },
    },
    scripts: {
        needs: 'scripts',
        manifest: true,
        run: (_, rule, { path, text, json }) => {
            const scripts =
                typeof json['scripts'] === 'object' && json['scripts'] !== null
                    ? json['scripts']
                    : {}
            return (rule.scripts ?? [])
                .filter((name) => !Object.hasOwn(scripts, name))
                .map((name) => ({
                    message: `has no ${name} script`,
                    file: path,
                    ...line(text, 'scripts'),
                    hint: `Add a ${name} script to ${path}.`,
                }))
        },
    },
    banned: {
        needs: 'packages',
        manifest: true,
        run: (_, rule, { path, text, json }) =>
            (rule.packages ?? []).flatMap((name) =>
                DECLARING.some((field) => {
                    const listed = json[field]
                    return (
                        typeof listed === 'object' && listed !== null && Object.hasOwn(listed, name)
                    )
                })
                    ? [
                          {
                              message: `depends on ${name}, which the repository doesn't allow`,
                              file: path,
                              ...line(text, name),
                              hint: `Remove ${name} from ${path}, and use what the repository chose instead.`,
                          },
                      ]
                    : [],
            ),
    },
    files: {
        needs: 'files',
        run: (project, rule) =>
            (rule.files ?? [])
                .map((file) => inside(project.folder, file))
                .filter((file) => !existsSync(join(project.root, file)))
                .map((file) => ({ message: 'is missing', file, hint: `Add ${file}.` })),
    },
}

const strings = (value: unknown, where: string) => {
    if (
        !Array.isArray(value) ||
        !value.every((found) => typeof found === 'string' && found !== '')
    ) {
        throw new Error(`${where} must be a list of names`)
    }
}

export function rules(settings: Settings): [string, Rule][] {
    return Object.entries(settings).flatMap(([name, value]) => {
        const check = CHECKS[name]
        if (!check) {
            throw new Error(
                `${name} isn't a rule of the conformance plugin: the rules are ${Object.keys(CHECKS).join(', ')}`,
            )
        }
        if (value === false) return []
        const listed = value === true ? [{}] : [value].flat()
        return listed.map((rule): [string, Rule] => {
            if (typeof rule !== 'object') {
                throw new TypeError(`${name} must be true, false or a table of the rule's settings`)
            }
            if (rule.severity !== undefined && !LEVELS.has(rule.severity)) {
                throw new Error(`${name}.severity must be error, warning or off`)
            }
            if (rule.tags !== undefined) strings(rule.tags, `${name}.tags`)
            if (check.needs) strings(rule[check.needs], `${name}.${check.needs}`)
            return [name, rule]
        })
    })
}

export function violations(
    projects: DescribedProject[],
    root: string,
    settings: Settings,
): Violation[] {
    const chosen = rules(settings)
    return projects.flatMap((described) => {
        const project = { ...described, root }
        const manifest = read(project)
        return chosen.flatMap(([name, rule]) => {
            const severity = rule.severity ?? 'error'
            const { manifest: needsManifest, run } = CHECKS[name] as Check
            if (
                severity === 'off' ||
                (rule.tags && !rule.tags.some((tag) => project.tags.includes(tag))) ||
                (needsManifest && !manifest)
            ) {
                return []
            }
            return run(project, rule, manifest ?? NONE).map((found) => ({
                rule: name,
                project: project.name,
                severity,
                ...found,
            }))
        })
    })
}

export default definePlugin<Settings>({
    check: (projects, { root, settings }) => violations(projects, root, settings),
})
