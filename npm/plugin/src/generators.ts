export type PackageManager = 'npm' | 'pnpm' | 'yarn' | 'bun' | 'nub' | 'aube'

export interface GeneratorProject {
    name: string
    path: string
    dependencies: string[]
    type: 'module' | 'commonjs'
}

export interface GeneratorInput<V extends object = Record<string, string>> {
    variables: V
    projects: GeneratorProject[]
    root: string
    packageManager: PackageManager
    axleVersion: string
}

export type GeneratedFile = string | { json: unknown } | { missing: string } | { update: string }

export type GeneratedFiles = Record<string, GeneratedFile>
