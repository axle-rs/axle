import { mkdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'

const SCOPE = '@bench'
const MODULES = 3
const FUNCTIONS = 12

export interface PlannedPackage {
    index: number
    name: string
    dependencies: number[]
}

interface RepositorySettings {
    packageManager: string
    devDependencies: Record<string, string>
    allowBuilds: string[]
    files: Record<string, string>
}

const BUILD_SCRIPT = `import { createHash } from 'node:crypto'
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const manifest = JSON.parse(readFileSync('package.json', 'utf8'))
const sources = readdirSync('src')
    .toSorted()
    .map((file) => readFileSync(join('src', file), 'utf8'))
const dependencies = Object.keys(manifest.dependencies ?? {}).map((name) =>
    readFileSync(join('node_modules', name, 'dist', 'index.js'), 'utf8'),
)
const code = sources
    .join('\\n')
    .replace(/\\/\\/.*$/gm, '')
    .replace(/\\s+/g, ' ')
let digest = code + dependencies.map((output) => output.slice(0, 80)).join('')
for (let round = 0; round < 5000; round++) {
    digest = createHash('sha256').update(digest).digest('hex')
}
mkdirSync('dist', { recursive: true })
writeFileSync('dist/index.js', \`/* \${manifest.name} \${digest} */\\n\${code}\\n\`)
console.log(\`built \${manifest.name} from \${sources.length} files and \${dependencies.length} dependencies\`)
`

function random(seed: number) {
    let state = seed >>> 0
    return () => {
        state = (state + 0x6d2b79f5) >>> 0
        let value = state
        value = Math.imul(value ^ (value >>> 15), value | 1)
        value ^= value + Math.imul(value ^ (value >>> 7), value | 61)
        return ((value ^ (value >>> 14)) >>> 0) / 4294967296
    }
}

const id = (index: number) => `pkg-${String(index).padStart(4, '0')}`

export function packageName(index: number) {
    return `${SCOPE}/${id(index)}`
}

export function packageFolder(index: number) {
    return `packages/${id(index)}`
}

export function planPackages(count: number, seed = 1): PlannedPackage[] {
    const next = random(seed)
    const core = Math.max(1, Math.round(count * 0.05))
    const window = Math.max(4, Math.round(count * 0.1))
    return Array.from({ length: count }, (_, index) => {
        const wanted = index < core ? Math.min(index, 1) : 1 + Math.floor(next() * 4)
        const dependencies = new Set<number>()
        for (let attempt = 0; dependencies.size < wanted && attempt < 20; attempt++) {
            const [low, high] =
                index >= core && next() < 0.5 ? [0, core] : [Math.max(0, index - window), index]
            dependencies.add(low + Math.floor(next() * (high - low)))
        }
        return {
            index,
            name: packageName(index),
            dependencies: [...dependencies].toSorted((a, b) => a - b),
        }
    })
}

export function dependents(plan: PlannedPackage[], index: number) {
    const reverse = plan.map((): number[] => [])
    for (const entry of plan) {
        for (const dependency of entry.dependencies) reverse[dependency]?.push(entry.index)
    }
    const found = new Set<number>()
    const pending = [index]
    while (pending.length) {
        for (const dependent of reverse[pending.pop() ?? 0] ?? []) {
            if (!found.has(dependent)) {
                found.add(dependent)
                pending.push(dependent)
            }
        }
    }
    return found.size
}

export function sourceFile(entry: PlannedPackage, revision: string) {
    const imports = entry.dependencies
        .map(
            (dependency) =>
                `import { value as dependency${dependency} } from '${packageName(dependency)}'`,
        )
        .join('\n')
    const sum = ['0', ...entry.dependencies.map((dependency) => `dependency${dependency}`)].join(
        ' + ',
    )
    return `${imports}
${Array.from({ length: MODULES }, (_, module) => `import { total${module} } from './module-${module}.js'`).join('\n')}

export const revision = '${revision}'
export const value = ${sum} + ${Array.from({ length: MODULES }, (_, module) => `total${module}`).join(' + ')} + ${entry.index}
`
}

function moduleFile(entry: PlannedPackage, module: number) {
    const functions = Array.from(
        { length: FUNCTIONS },
        (_, index) => `export function step${index}(input) {
    const items = Array.from({ length: ${index + 4} }, (_, offset) => input * ${entry.index + 1} + offset)
    return items.reduce((sum, item) => (sum + item * ${module + 3}) % 1000003, ${index})
}`,
    ).join('\n\n')
    const total = Array.from({ length: FUNCTIONS }, (_, index) => `step${index}(${index})`).join(
        ' + ',
    )
    return `${functions}\n\nexport const total${module} = ${total}\n`
}

export function packageFiles(entry: PlannedPackage, revision = 'r0'): Record<string, string> {
    const manifest = {
        name: entry.name,
        version: '1.0.0',
        private: true,
        type: 'module',
        main: 'dist/index.js',
        scripts: { build: 'node ../../build.mjs' },
        dependencies: Object.fromEntries(
            entry.dependencies.map((dependency) => [packageName(dependency), 'workspace:*']),
        ),
    }
    const folder = packageFolder(entry.index)
    return {
        [`${folder}/package.json`]: `${JSON.stringify(manifest, null, 4)}\n`,
        [`${folder}/src/index.js`]: sourceFile(entry, revision),
        ...Object.fromEntries(
            Array.from({ length: MODULES }, (_, module) => [
                `${folder}/src/module-${module}.js`,
                moduleFile(entry, module),
            ]),
        ),
    }
}

export function repositoryFiles(
    plan: PlannedPackage[],
    { packageManager, devDependencies, allowBuilds, files }: RepositorySettings,
): Record<string, string> {
    const root = {
        name: 'bench',
        private: true,
        packageManager,
        devDependencies,
    }
    return {
        'package.json': `${JSON.stringify(root, null, 4)}\n`,
        'pnpm-workspace.yaml': [
            'packages:\n    - packages/*\n',
            ...(allowBuilds.length
                ? ['allowBuilds:\n', ...allowBuilds.map((name) => `    ${name}: true\n`)]
                : []),
        ].join(''),
        '.gitignore': 'node_modules/\ndist/\n.axle/\n.turbo/\n.nx/\n',
        'build.mjs': BUILD_SCRIPT,
        ...files,
        ...Object.fromEntries(plan.flatMap((entry) => Object.entries(packageFiles(entry)))),
    }
}

export function writeFiles(root: string, files: Record<string, string>) {
    for (const [path, content] of Object.entries(files)) {
        const full = join(root, path)
        mkdirSync(dirname(full), { recursive: true })
        writeFileSync(full, content)
    }
}
