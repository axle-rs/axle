import { describe, expect, it } from 'vitest'

import { pageCommand, pageQuery } from '../src/pages.ts'

describe('pageCommand', () => {
    it('runs only the pages it knows, for the name given', () => {
        expect(pageCommand(pageQuery('miss', 'web#build'))).toEqual(['why', 'miss', 'web#build'])
        expect(pageCommand(pageQuery('show', '@acme/ui'))).toEqual(['show', '@acme/ui'])
    })

    it('refuses anything else a link could carry', () => {
        for (const query of [
            JSON.stringify(['exec', '--', 'calc']),
            JSON.stringify({ page: 'exec', name: 'x' }),
            JSON.stringify({ page: 'constructor', name: 'x' }),
            JSON.stringify({ page: 'show', name: '--help' }),
            JSON.stringify({ page: 'show', name: 1 }),
            'not json',
        ]) {
            expect(pageCommand(query)).toBeUndefined()
        }
    })
})
