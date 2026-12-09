import { existsSync, readdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'

const LICENSE_FILE = /^(licen[cs]e|copying|notice)([.-].*)?$/i

interface Manifest {
    name: string
    version: string
    license?: string
    dependencies?: Record<string, string>
}

const manifestOf = (folder: string) =>
    JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8')) as Manifest

interface Bundled {
    name: string
    version: string
    license: string
    texts: string[]
}

function located(from: string, name: string): string {
    for (let folder = from; ; folder = dirname(folder)) {
        if (!folder.endsWith('node_modules')) {
            const candidate = join(folder, 'node_modules', name)
            if (existsSync(join(candidate, 'package.json'))) {
                return realpathSync(candidate)
            }
        }
        if (dirname(folder) === folder) {
            throw new Error(`${name}, needed by ${from}, isn't installed`)
        }
    }
}

export function bundled(folder: string): Bundled[] {
    const found = new Map<string, Bundled>()
    const visit = (from: string) => {
        const manifest = manifestOf(from)
        for (const name of Object.keys(manifest.dependencies ?? {})) {
            const location = located(from, name)
            if (found.has(location)) {
                continue
            }
            const dependency = manifestOf(location)
            const texts = readdirSync(location)
                .filter((file) => LICENSE_FILE.test(file))
                .toSorted()
                .map((file) => readFileSync(join(location, file), 'utf8').trim())
            if (texts.length === 0) {
                throw new Error(`${dependency.name} ${dependency.version} has no license file`)
            }
            found.set(location, {
                name: dependency.name,
                version: dependency.version,
                license: dependency.license ?? 'unknown',
                texts,
            })
            visit(location)
        }
    }
    visit(realpathSync(resolve(folder)))
    return [...found.values()].toSorted(
        (left, right) =>
            left.name.localeCompare(right.name) || left.version.localeCompare(right.version),
    )
}

export const notice = (packages: Bundled[]) =>
    [
        '# Third-party licenses',
        "This package bundles these npm packages. Each one's license follows.",
        ...packages.map(({ name, version, license, texts }) =>
            [
                `## ${name} ${version}`,
                `License: ${license}`,
                ...texts.map((text) => '```text\n' + text + '\n```'),
            ].join('\n\n'),
        ),
    ].join('\n\n') + '\n'

if (import.meta.main) {
    const folder = process.argv[2] ?? '.'
    writeFileSync(join(folder, 'THIRD-PARTY-LICENSES.md'), notice(bundled(folder)))
}
