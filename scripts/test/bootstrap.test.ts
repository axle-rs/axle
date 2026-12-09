import { describe, expect, it } from 'vitest'

import { bootstrapSteps, missingTools } from '../bootstrap.ts'

describe('bootstrapSteps', () => {
    it('installs Rust first, then dependencies, then turns on the Git hook', () => {
        expect(bootstrapSteps().map((step) => step.command)).toEqual([
            'rustup toolchain install',
            'cargo fetch --locked',
            'pnpm install --frozen-lockfile',
            'git config core.hooksPath .githooks',
        ])
    })
})

describe('missingTools', () => {
    it("lists only the tools that aren't installed", () => {
        expect(missingTools((tool) => tool !== 'pnpm')).toEqual(['pnpm'])
        expect(missingTools(() => true)).toEqual([])
    })
})
