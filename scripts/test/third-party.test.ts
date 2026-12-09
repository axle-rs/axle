import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import { afterEach, beforeEach, describe, expect, it } from 'vitest'

import { bundled, notice } from '../third-party.ts'

let folder: string

beforeEach(() => {
    folder = mkdtempSync(join(tmpdir(), 'axle-third-party-'))
})

afterEach(() => {
    rmSync(folder, { recursive: true, force: true })
})

const write = (path: string, text: string) => {
    mkdirSync(join(folder, path, '..'), { recursive: true })
    writeFileSync(join(folder, path), text)
}

describe('bundled', () => {
    it('finds every dependency, and theirs, with its license text', () => {
        write('package.json', JSON.stringify({ dependencies: { client: '1.0.0' } }))
        write(
            'node_modules/client/package.json',
            JSON.stringify({
                name: 'client',
                version: '1.0.0',
                license: 'MIT',
                dependencies: { rpc: '2.0.0' },
            }),
        )
        write('node_modules/client/LICENSE.txt', 'Client license\n')
        write(
            'node_modules/rpc/package.json',
            JSON.stringify({ name: 'rpc', version: '2.0.0', license: 'ISC' }),
        )
        write('node_modules/rpc/LICENSE', 'RPC license\n')
        const found = bundled(folder)
        expect(found.map(({ name }) => name)).toEqual(['client', 'rpc'])
        expect(found[0]?.texts).toEqual(['Client license'])
        const text = notice(found)
        expect(text).toContain('## rpc 2.0.0\n\nLicense: ISC\n\n```text\nRPC license\n```')
    })

    it('refuses a dependency without a license file', () => {
        write('package.json', JSON.stringify({ dependencies: { bare: '1.0.0' } }))
        write('node_modules/bare/package.json', JSON.stringify({ name: 'bare', version: '1.0.0' }))
        expect(() => bundled(folder)).toThrow('bare 1.0.0 has no license file')
    })
})
