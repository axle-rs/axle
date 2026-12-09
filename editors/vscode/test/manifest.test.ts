import { existsSync, readFileSync } from 'node:fs'

import { describe, expect, it } from 'vitest'

import { commands, versionMessage } from '../src/commands.ts'

type Command = { command: string; category: string; icon?: string }
type Menu = { command: string; when?: string }

type Manifest = {
    main: string
    capabilities: { untrustedWorkspaces: { supported: boolean }; virtualWorkspaces: boolean }
    publisher: string
    scripts: Record<string, string>
    contributes: {
        commands: Command[]
        menus: Record<string, Menu[]>
        viewsContainers: { activitybar: { icon: string }[] }
        views: Record<string, { id: string; icon: string }[]>
        taskDefinitions: { type: string }[]
        viewsWelcome: { view: string; contents: string; when: string }[]
    }
}

const manifest: Manifest = JSON.parse(
    readFileSync(new URL('../package.json', import.meta.url), 'utf8'),
)
const source = readFileSync(new URL('../src/extension.ts', import.meta.url), 'utf8')

describe('extension manifest', () => {
    it('stays off in workspaces that are untrusted or virtual', () => {
        expect(manifest.capabilities.untrustedWorkspaces.supported).toBe(false)
        expect(manifest.capabilities.virtualWorkspaces).toBe(false)
    })

    it('declares exactly the commands the extension registers', () => {
        const declared = manifest.contributes.commands.map((entry) => entry.command).toSorted()
        expect(declared).toEqual(Object.values(commands).toSorted())
        for (const name of Object.keys(commands)) expect(source).toContain(`commands.${name},`)
    })

    it('puts every command in the Axle category', () => {
        for (const entry of manifest.contributes.commands) expect(entry.category).toBe('Axle')
    })

    it('only puts declared commands in menus', () => {
        const declared = new Set(Object.values(commands))
        for (const entries of Object.values(manifest.contributes.menus)) {
            for (const entry of entries) expect(declared).toContain(entry.command)
        }
    })

    it('gives inline menu items an icon', () => {
        const icons = new Map(
            manifest.contributes.commands.map((entry) => [entry.command, entry.icon]),
        )
        const inline = (manifest.contributes.menus['view/item/context'] ?? []).filter(
            (entry) => (entry as Menu & { group?: string }).group === 'inline',
        )
        for (const entry of inline) expect(icons.get(entry.command)).toBeTruthy()
    })

    it('ships every icon it names', () => {
        const icons = [
            ...manifest.contributes.viewsContainers.activitybar.map((entry) => entry.icon),
            ...Object.values(manifest.contributes.views).flatMap((views) =>
                views.map((view) => view.icon),
            ),
        ]
        for (const icon of icons)
            expect(existsSync(new URL(`../${icon}`, import.meta.url))).toBe(true)
    })

    it('tells a repository to set up apart from a missing binary', () => {
        const welcome = (when: string) =>
            manifest.contributes.viewsWelcome.find((entry) => entry.when === when)?.contents ?? ''
        const setUp = welcome('axle.needsSetup && !axle.found')
        expect(setUp).toContain('(command:axle.setUp)')
        const missing = welcome('axle.needsSetup == false && axle.found == false')
        expect(missing).toContain("couldn't be found")
        expect(missing).toContain('command:workbench.action.openSettings?')
        expect(decodeURIComponent(missing)).toContain('["axle.path"]')
        expect(missing).not.toContain('command:axle.setUp')
        expect(manifest.contributes.viewsWelcome).toHaveLength(2)
    })

    it('declares the axle task type', () => {
        expect(manifest.contributes.taskDefinitions.map((entry) => entry.type)).toEqual(['axle'])
    })

    it('loads the file the build writes', () => {
        expect(manifest.scripts['build']).toContain(`--outfile=${manifest.main.replace('./', '')}`)
    })

    it('is published by the axle-rs publisher', () => {
        expect(manifest.publisher).toBe('axle-rs')
    })
})

describe('versionMessage', () => {
    it('shows the extension version', () => {
        expect(versionMessage('1.2.3')).toBe('Axle 1.2.3')
    })
})
