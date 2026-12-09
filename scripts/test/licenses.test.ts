import { describe, expect, it } from 'vitest'

import { combinedLicense } from '../licenses.ts'

describe('combinedLicense', () => {
    it('states the dual license and includes both texts in full', () => {
        const text = combinedLicense('MIT TEXT', 'APACHE TEXT')
        expect(text).toMatch(/^Axle is licensed under either of/)
        expect(text).toContain('## MIT License\n\nMIT TEXT')
        expect(text).toContain('## Apache License, Version 2.0\n\nAPACHE TEXT')
        expect(text.endsWith('\n')).toBe(true)
    })
})
