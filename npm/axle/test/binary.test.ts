import { describe, expect, it } from 'vitest'

import { binaryName, findBinary, platformPackage } from '../src/binary.ts'

const missing = () => {
    throw new Error('not found')
}

describe('findBinary', () => {
    it('names the platform package and binary for each system', () => {
        expect(platformPackage('win32', 'x64')).toBe('@axle-rs/axle-win32-x64')
        expect(platformPackage('darwin', 'arm64')).toBe('@axle-rs/axle-darwin-arm64')
        expect(binaryName('win32')).toBe('axle.exe')
        expect(binaryName('linux')).toBe('axle')
    })

    it('resolves the binary inside the platform package', () => {
        const binary = findBinary({
            env: {},
            platform: 'linux',
            arch: 'x64',
            resolve: (path) => `/modules/${path}`,
        })
        expect(binary).toBe('/modules/@axle-rs/axle-linux-x64/bin/axle')
    })

    it('prefers AXLE_BINARY when it is set', () => {
        expect(findBinary({ env: { AXLE_BINARY: '/dev/axle' } })).toBe('/dev/axle')
    })

    it('explains what to do when no binary exists for the system', () => {
        expect(() =>
            findBinary({ env: {}, platform: 'aix', arch: 'ppc64', resolve: missing }),
        ).toThrow(/no prebuilt binary for aix-ppc64/)
    })
})
