import { start } from '@axle-rs/plugin/testing'
import { describe, expect, it } from 'vitest'

import plugin, { codeowners, type Settings } from '../src/plugin.ts'

const project = (name: string, folder: string, tags: string[] = []) => ({
    name,
    folder,
    kind: 'package' as const,
    tags,
    dependencies: [],
})

const projects = [
    project('web', 'apps/web', ['team:web']),
    project('billing', 'packages/billing', ['team:billing', 'owner:@ana']),
    project('ui', 'packages/ui', ['team:web']),
    project('icons', 'packages/ui/icons', ['owner:@sam']),
    project('docs', 'docs site'),
]

const lines = (settings: Settings) =>
    codeowners(projects, settings)
        .split('\n')
        .filter((line) => line !== '' && !line.startsWith('#'))

describe('the owners plugin', () => {
    it('writes CODEOWNERS for GitHub with a header, the default first and deeper folders later', async () => {
        const axle = await start(plugin, {
            settings: {
                default: ['@acme/maintainers'],
                tags: { 'team:web': ['@acme/web'], 'team:billing': ['@acme/billing'] },
                folders: { './packages/': ['@acme/packages'], 'docs site/': ['@acme/docs'] },
                projects: { ui: ['@acme/design'] },
            },
        })
        expect(axle.initialized.capabilities).toEqual(['sync'])
        const [file] = await axle.sync(projects)
        expect(file?.path).toBe('.github/CODEOWNERS')
        expect(file?.contents).toBe(
            [
                "# Written by Axle's owners plugin from [plugins.owners] in axle.toml.",
                "# Don't edit it: change the settings, then run axle sync.",
                '',
                '*                    @acme/maintainers',
                '/docs\\ site/         @acme/docs',
                '/packages/           @acme/packages',
                '/apps/web/           @acme/web',
                '/packages/billing/   @acme/billing @ana',
                '/packages/ui/        @acme/design',
                '/packages/ui/icons/  @sam',
                '',
            ].join('\n'),
        )
        await axle.stop()
    })

    it('gives a project its own owners before its folder and its tags', () => {
        expect(
            lines({
                tags: { 'team:billing': ['@acme/billing'] },
                folders: { 'packages/billing': ['@acme/money'] },
            }),
        ).toEqual(['/packages/billing/   @acme/money', '/packages/ui/icons/  @sam'])
        expect(
            lines({
                projects: { billing: ['@acme/payments'] },
                folders: { 'packages/billing': ['@acme/money'] },
                tagPrefix: false,
            }),
        ).toEqual(['/packages/billing/  @acme/payments'])
    })

    it('reads owners from tags with the prefix it is given', () => {
        const tagged = [project('api', 'services/api', ['lead=@kim', 'owner:@ana'])]
        expect(codeowners(tagged, { tagPrefix: 'lead=' })).toContain('/services/api/  @kim\n')
    })

    it('writes the same file for each format it is asked for', async () => {
        const axle = await start(plugin, {
            settings: { format: ['gitlab', 'bitbucket'], default: ['@acme/all'] },
        })
        const files = await axle.sync(projects)
        expect(files.map((file) => file.path)).toEqual(['CODEOWNERS', '.bitbucket/CODEOWNERS'])
        expect(files[0]?.contents).toBe(files[1]?.contents)
        await axle.stop()
    })

    it.each<[Record<string, unknown>, string]>([
        [{ format: 'svn' }, 'format "svn" isn\'t one the owners plugin writes'],
        [{ default: '@acme' }, 'default must be a list of owners'],
        [{ tags: { 'team:web': [''] } }, 'tags.team:web must be a list of owners'],
        [{ folders: ['apps'] }, 'folders must be a table of owners'],
        [
            { projects: { mobile: ['@acme/mobile'] } },
            "projects.mobile names a project Axle doesn't know",
        ],
        [{ tagPrefix: '' }, 'tagPrefix must be text'],
        [{ defualt: ['@acme/all'] }, "defualt isn't a setting of the owners plugin"],
    ])('explains settings it cannot use: %j', async (settings, message) => {
        const axle = await start(plugin, { settings })
        await expect(axle.sync(projects)).rejects.toThrow(message)
        await axle.stop()
    })
})
