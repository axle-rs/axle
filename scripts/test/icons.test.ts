import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { describe, expect, it } from 'vitest'

import { LOGO, MONOCHROME, PNG, SVG_COPIES, findBrowser, monochrome, pngSize } from '../icons.ts'

const root = fileURLToPath(new URL('../..', import.meta.url))
const read = (path: string) => readFileSync(join(root, path))

describe('the icons', () => {
    it('copy the logo exactly wherever an SVG is needed', () => {
        for (const copy of SVG_COPIES) expect(read(copy).equals(read(LOGO))).toBe(true)
    })

    it("draw the editors' small icons from the logo's shape in one colour", () => {
        const logo = read(LOGO).toString()
        for (const icon of MONOCHROME) {
            const drawn = read(icon.path).toString()
            expect(drawn).toBe(monochrome(logo, icon))
            expect(drawn).not.toContain('url(#')
        }
    })

    it('include a PNG of the logo at its size for the VS Code Marketplace', () => {
        expect(pngSize(read(PNG.path))).toEqual({ width: PNG.size, height: PNG.size })
        expect(JSON.parse(read('editors/vscode/package.json').toString()).icon).toBe(
            PNG.path.replace('editors/vscode/', ''),
        )
    })
})

describe('pngSize', () => {
    it('refuses a file that is not a PNG', () => {
        expect(pngSize(Buffer.from('<svg/>'))).toBeUndefined()
    })
})

describe('findBrowser', () => {
    it('picks the first browser that is installed', () => {
        const folder = mkdtempSync(join(tmpdir(), 'axle-icons-'))
        try {
            const installed = join(folder, 'edge')
            writeFileSync(installed, '')
            expect(findBrowser([join(folder, 'missing'), installed])).toBe(installed)
            expect(findBrowser([join(folder, 'missing')])).toBeUndefined()
        } finally {
            rmSync(folder, { recursive: true, force: true })
        }
    })
})
