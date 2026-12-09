import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import { afterEach, beforeEach, describe, expect, it } from 'vitest'

import { SHARED, copyShared } from '../java-shared.ts'

let folder: string

beforeEach(() => {
    folder = mkdtempSync(join(tmpdir(), 'axle-java-shared-'))
})

afterEach(() => {
    rmSync(folder, { recursive: true, force: true })
})

describe('copyShared', () => {
    it("puts the shared Java sources and generator code beside the plugin's own", () => {
        const own = join(folder, 'src/axle/maven/Main.java')
        const generator = join(folder, 'generators/app/generator.ts')
        mkdirSync(join(own, '..'), { recursive: true })
        mkdirSync(join(generator, '..'), { recursive: true })
        writeFileSync(own, 'class Main {}')
        writeFileSync(generator, 'export default {}')
        copyShared(folder)
        copyShared(folder)
        expect(readdirSync(join(folder, 'src/axle/plugin')).toSorted()).toEqual(
            readdirSync(join(SHARED, 'src/axle/plugin')).toSorted(),
        )
        expect(readFileSync(join(folder, 'generators/java.ts'), 'utf8')).toBe(
            readFileSync(join(SHARED, 'generators/java.ts'), 'utf8'),
        )
        expect(readFileSync(own, 'utf8')).toBe('class Main {}')
        expect(readFileSync(generator, 'utf8')).toBe('export default {}')
    })
})
