import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'

import { start } from '@axle-rs/plugin/testing'
import { describe, expect, it } from 'vitest'

import plugin, { type Settings } from '../src/plugin.ts'

const repository = (files: Record<string, string>) => {
    const root = mkdtempSync(join(tmpdir(), 'axle-conformance-'))
    for (const [path, text] of Object.entries(files)) {
        mkdirSync(dirname(join(root, path)), { recursive: true })
        writeFileSync(join(root, path), text)
    }
    return root
}

const project = (name: string, folder: string, tags: string[] = []) => ({
    name,
    folder,
    kind: 'package' as const,
    tags,
    dependencies: [],
})

const WEB =
    '{\n  "name": "web",\n  "license": "",\n  "scripts": { "build": "vite build" },\n  "dependencies": {\n    "moment": "^2"\n  }\n}\n'

const UI = JSON.stringify({
    name: 'ui',
    license: 'MIT',
    repository: { type: 'git', url: 'https://example.com/shop', directory: 'packages/ui' },
    scripts: { build: 'tsc', test: 'vitest' },
})

const root = repository({
    'apps/web/package.json': WEB,
    'packages/ui/package.json': UI,
    'packages/ui/readme.md': '# ui\n',
    'packages/ui/CHANGELOG.md': '',
    'tools/scripts/run.sh': '',
})

const projects = [
    project('web', 'apps/web', ['type:app']),
    project('ui', 'packages/ui', ['type:lib']),
    { ...project('scripts', 'tools/scripts'), kind: 'project' as const },
]

const violations = async (settings: Settings) => {
    const axle = await start(plugin, { root, settings })
    const found = await axle.check(projects)
    await axle.stop()
    return found
}

describe('the conformance plugin', () => {
    it('checks only the rules it is given', async () => {
        const axle = await start(plugin, { root })
        expect(axle.initialized.capabilities).toEqual(['check'])
        expect(await axle.check(projects)).toEqual([])
        await axle.stop()
    })

    it('finds projects without a README', async () => {
        expect(await violations({ readme: true })).toEqual([
            {
                rule: 'readme',
                project: 'web',
                severity: 'error',
                message: 'has no README',
                file: 'apps/web',
                hint: 'Add a README.md to apps/web that says what web is for.',
            },
            {
                rule: 'readme',
                project: 'scripts',
                severity: 'error',
                message: 'has no README',
                file: 'tools/scripts',
                hint: 'Add a README.md to tools/scripts that says what scripts is for.',
            },
        ])
    })

    it('checks the license and repository of each package.json, at the line', async () => {
        expect(await violations({ license: true, repository: { severity: 'warning' } })).toEqual([
            {
                rule: 'license',
                project: 'web',
                severity: 'error',
                message: 'has no license',
                file: 'apps/web/package.json',
                line: 3,
                hint: 'Add "license" to apps/web/package.json, such as "MIT".',
            },
            {
                rule: 'repository',
                project: 'web',
                severity: 'warning',
                message: 'has no repository.directory',
                file: 'apps/web/package.json',
                hint: 'Set "repository" in apps/web/package.json to an object with "type", "url" and "directory": "apps/web".',
            },
        ])
    })

    it('finds missing scripts, banned packages and missing files', async () => {
        const found = await violations({
            scripts: { scripts: ['build', 'test'] },
            banned: { packages: ['moment', 'left-pad'] },
            files: [{ files: ['CHANGELOG.md'], tags: ['type:lib', 'type:app'] }],
        })
        expect(
            found.map(({ rule, project: name, message, file, line }) => [
                rule,
                name,
                message,
                file,
                line,
            ]),
        ).toEqual([
            ['scripts', 'web', 'has no test script', 'apps/web/package.json', 4],
            [
                'banned',
                'web',
                "depends on moment, which the repository doesn't allow",
                'apps/web/package.json',
                6,
            ],
            ['files', 'web', 'is missing', 'apps/web/CHANGELOG.md', undefined],
        ])
    })

    it('limits a rule to tags, and turns it off', async () => {
        expect(await violations({ readme: { tags: ['type:lib'] } })).toEqual([])
        expect(
            (await violations({ readme: [{ tags: ['type:app'] }, { severity: 'off' }] })).map(
                (found) => found.project,
            ),
        ).toEqual(['web'])
        expect(await violations({ readme: false })).toEqual([])
    })

    it("checks the other rules when a name isn't a rule, which Axle warns about", async () => {
        const found = await violations({ readmes: true, readme: true })
        expect(new Set(found.map((violation) => violation.rule))).toEqual(new Set(['readme']))
    })

    it.each<[Record<string, unknown>, string]>([
        [{ readme: 'yes' }, 'readme must be true, false or a table'],
        [{ license: { severity: 'fatal' } }, 'license.severity must be error, warning or off'],
        [{ scripts: true }, 'scripts.scripts must be a list of names'],
        [
            { files: { files: ['README.md'], tags: 'type:app' } },
            'files.tags must be a list of names',
        ],
    ])('explains settings it cannot use: %j', async (settings, message) => {
        const axle = await start(plugin, { root, settings })
        await expect(axle.check(projects)).rejects.toThrow(message)
        await axle.stop()
    })
})
