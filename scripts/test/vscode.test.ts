import { isAbsolute } from 'node:path'

import { describe, expect, it } from 'vitest'

import { vscodeArgs } from '../vscode.ts'

describe('vscodeArgs', () => {
    const root = process.platform === 'win32' ? 'E:\\axle' : '/home/dev/axle'
    const args = vscodeArgs(root)

    it('opens a new window instead of reusing the current one', () => {
        expect(args[0]).toBe('--new-window')
    })

    it('loads the extension from its full path', () => {
        const path = (args[1] ?? '').replace('--extensionDevelopmentPath=', '')
        expect(isAbsolute(path)).toBe(true)
        expect(path.replaceAll('\\', '/')).toMatch(/axle\/editors\/vscode$/)
    })

    it('opens the repository so the extension has a project to work with', () => {
        expect(args[2]).toBe(root)
    })
})
