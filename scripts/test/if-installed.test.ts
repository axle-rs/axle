import { describe, expect, it } from 'vitest'

import { REQUIRED, runIfInstalled } from '../if-installed.ts'

const MISSING = 'axle-a-program-nobody-has'

describe('runIfInstalled', () => {
    it('runs the command and passes its exit code on', () => {
        expect(runIfInstalled(process.execPath, ['-e', 'process.exit(3)'])).toBe(3)
        expect(runIfInstalled(process.execPath, ['-e', ''])).toBe(0)
    })

    it("skips a program that isn't installed", () => {
        expect(runIfInstalled(MISSING, [], {})).toBe(0)
    })

    it(`fails when ${REQUIRED} says every program has to be there`, () => {
        expect(runIfInstalled(MISSING, [], { [REQUIRED]: '1' })).toBe(1)
    })
})
