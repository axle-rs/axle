import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

import { describe, expect, it } from 'vitest'

const ROOT = join(import.meta.dirname, '..', '..')
const DESCRIPTION = 'The build tool for monorepos. Fast, cached builds. One binary, zero config.'
const HOMEPAGE = 'https://axlers.dev'
const REPOSITORY = 'https://github.com/axle-rs/axle'
const KEYWORDS = [
    'monorepo',
    'build-tool',
    'task-runner',
    'build-cache',
    'remote-cache',
    'cli',
    'rust',
    'javascript',
    'typescript',
]

interface Manifest {
    name: string
    description?: string
    keywords?: string[]
    homepage?: string
    private?: boolean
    engines?: { node?: string }
}

const read = (path: string) => readFileSync(join(ROOT, path), 'utf8')
const manifest = (path: string) => JSON.parse(read(path)) as Manifest
const tomlArray = (text: string, key: string) =>
    JSON.parse(new RegExp(`^${key} = (\\[.*\\])$`, 'm').exec(text)?.[1] ?? '[]') as string[]
const tomlString = (text: string, key: string) =>
    new RegExp(`^${key} = "(.*)"$`, 'm').exec(text)?.[1]

describe('Axle', () => {
    it('describes itself the same way everywhere', () => {
        expect(manifest('npm/axle/package.json').description).toBe(DESCRIPTION)
        expect(manifest('editors/vscode/package.json').description).toBe(DESCRIPTION)
        expect(tomlString(read('crates/axle-cli/Cargo.toml'), 'description')).toBe(DESCRIPTION)
        expect(read('website/astro.config.ts')).toContain(`'${DESCRIPTION}'`)
        expect(read('website/src/route-data.ts')).toContain(`'${DESCRIPTION}'`)
    })

    it.each([
        'README.md',
        'npm/axle/README.md',
        'editors/vscode/README.md',
        'editors/jetbrains/README.md',
        'editors/jetbrains/src/main/resources/META-INF/plugin.xml',
    ])('%s has the slogan', (path) => {
        expect(read(path).toLowerCase()).toContain('the build tool for monorepos')
        expect(read(path)).toContain('Fast, cached builds. One binary, zero config.')
    })

    it('uses the same keywords everywhere', () => {
        expect(manifest('npm/axle/package.json').keywords).toEqual(KEYWORDS.toSorted())
        expect(manifest('editors/vscode/package.json').keywords).toEqual(KEYWORDS.toSorted())
        expect(tomlArray(read('crates/axle-cli/Cargo.toml'), 'keywords')).toEqual(
            KEYWORDS.slice(0, 5),
        )
        expect(read('website/astro.config.ts')).toContain(`'${KEYWORDS.join(', ')}'`)
    })

    it('points at the same homepage and repository', () => {
        expect(tomlString(read('Cargo.toml'), 'repository')).toBe(REPOSITORY)
        expect(read('website/astro.config.ts')).toContain(`site: '${HOMEPAGE}'`)
        expect(read('website/public/robots.txt')).toContain(
            `Sitemap: ${HOMEPAGE}/sitemap-index.xml`,
        )
    })
})

describe('published packages', () => {
    const published = [
        ...readdirSync(join(ROOT, 'npm')).map((name) => `npm/${name}/package.json`),
        ...readdirSync(join(ROOT, 'plugins')).map((name) => `plugins/${name}/package.json`),
    ].filter((path) => existsSync(join(ROOT, path)) && manifest(path).private !== true)

    it.each(published)('%s has a description and the homepage', (path) => {
        const { description, homepage } = manifest(path)
        expect(description).toBeTruthy()
        expect(homepage).toBe(HOMEPAGE)
    })
})

describe('plugins', () => {
    const plugins = readdirSync(join(ROOT, 'plugins')).filter((name) =>
        existsSync(join(ROOT, 'plugins', name, 'axle-plugin.toml')),
    )

    it.each(plugins)('%s is tagged with its tool, axle and axle-plugin', (name) => {
        const { keywords = [], description = '' } = manifest(`plugins/${name}/package.json`)
        expect(keywords).toContain('axle')
        expect(keywords).toContain('axle-plugin')
        expect(keywords.length).toBeGreaterThan(2)
        expect(keywords).toEqual(keywords.toSorted())
        expect(description).toMatch(/^Axle plugin for /)
    })

    it.each(plugins.filter((name) => existsSync(join(ROOT, 'plugins', name, 'generators'))))(
        '%s mentions its generators and the Node.js they need',
        (name) => {
            const { description, engines } = manifest(`plugins/${name}/package.json`)
            expect(description).toMatch(/generator/)
            expect(engines?.node).toBe('>=22.18')
        },
    )
})
