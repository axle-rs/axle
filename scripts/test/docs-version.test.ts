import { fileURLToPath } from 'node:url'

import { describe, expect, it } from 'vitest'

import { axleVersion, mentions } from '../docs-version.ts'

const root = fileURLToPath(new URL('../..', import.meta.url))

describe("the website's examples", () => {
    it('use the current version of Axle and its plugins', () => {
        const version = axleVersion(root)
        const found = mentions(root)
        expect(found.length).toBeGreaterThan(0)
        expect(
            found.filter((mention) => mention.version !== version),
            `run node scripts/docs-version.ts to move them to ${version}`,
        ).toEqual([])
    })
})
