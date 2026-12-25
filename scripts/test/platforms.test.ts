import { mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

import { afterEach, beforeEach, describe, expect, it } from 'vitest'

import { THIRD_PARTY } from '../licenses.ts'
import {
    PLATFORMS,
    binaryName,
    packageName,
    platformManifest,
    platformName,
    withPlatforms,
    writePlatforms,
    type Platform,
} from '../platforms.ts'

const launcher = {
    name: '@axle-rs/axle',
    version: '1.2.3',
    homepage: 'https://axlers.dev',
    bugs: 'https://github.com/axle-rs/axle/issues',
    license: 'MIT OR Apache-2.0',
    repository: { type: 'git', url: 'https://github.com/axle-rs/axle', directory: 'npm/axle' },
}

let folder: string

beforeEach(() => {
    folder = mkdtempSync(join(tmpdir(), 'axle-platforms-'))
})

afterEach(() => {
    rmSync(folder, { recursive: true, force: true })
})

const binaries = (platforms = PLATFORMS) => {
    const at = join(folder, 'binaries')
    for (const platform of platforms) {
        mkdirSync(join(at, platformName(platform)), { recursive: true })
        writeFileSync(
            join(at, platformName(platform), binaryName(platform)),
            platformName(platform),
        )
        writeFileSync(join(at, platformName(platform), THIRD_PARTY), '# Third-party licenses\n')
    }
    return at
}

function platformFor(os: string, cpu: string): Platform {
    const found = PLATFORMS.find((each) => each.os === os && each.cpu === cpu)
    if (!found) throw new Error(`no ${os}-${cpu} platform`)
    return found
}

describe('platformManifest', () => {
    it('limits the package to its system, at the launcher’s version', () => {
        const linux = platformFor('linux', 'x64')
        expect(platformManifest(linux, launcher)).toMatchObject({
            name: '@axle-rs/axle-linux-x64',
            version: '1.2.3',
            os: ['linux'],
            cpu: ['x64'],
            libc: ['glibc'],
            files: ['bin', 'LICENSE.md', 'THIRD-PARTY-LICENSES.md'],
        })
        const mac = platformFor('darwin', 'arm64')
        expect(platformManifest(mac, launcher)).not.toHaveProperty('libc')
    })

    it('names each package the way the launcher looks it up', () => {
        expect(PLATFORMS.map(packageName)).toContain('@axle-rs/axle-win32-x64')
        expect(binaryName({ os: 'win32', cpu: 'x64' })).toBe('axle.exe')
        expect(binaryName({ os: 'darwin', cpu: 'arm64' })).toBe('axle')
    })
})

describe('withPlatforms', () => {
    it('makes every system’s package an optional dependency at the same version', () => {
        const listed = withPlatforms(launcher).optionalDependencies
        expect(Object.keys(listed)).toHaveLength(PLATFORMS.length)
        expect(new Set(Object.values(listed))).toEqual(new Set(['1.2.3']))
    })
})

describe('writePlatforms', () => {
    it('writes a package for each system and lists them in the launcher', () => {
        const path = join(folder, 'package.json')
        writeFileSync(path, JSON.stringify(launcher))
        const written = writePlatforms(binaries(), join(folder, 'out'), path)
        expect(written).toHaveLength(PLATFORMS.length)
        const linux = join(folder, 'out', 'linux-x64')
        expect(readFileSync(join(linux, 'bin', 'axle'), 'utf8')).toBe('linux-x64')
        expect(JSON.parse(readFileSync(join(linux, 'package.json'), 'utf8')).name).toBe(
            '@axle-rs/axle-linux-x64',
        )
        expect(readFileSync(join(linux, 'LICENSE.md'), 'utf8')).toContain('## MIT License')
        expect(readFileSync(join(linux, THIRD_PARTY), 'utf8')).toBe('# Third-party licenses\n')
        const updated = JSON.parse(readFileSync(path, 'utf8'))
        expect(updated.optionalDependencies['@axle-rs/axle-darwin-arm64']).toBe('1.2.3')
    })

    it.skipIf(process.platform === 'win32')('makes each binary executable', () => {
        const path = join(folder, 'package.json')
        writeFileSync(path, JSON.stringify(launcher))
        writePlatforms(binaries(), join(folder, 'out'), path)
        expect(statSync(join(folder, 'out', 'linux-x64', 'bin', 'axle')).mode & 0o111).not.toBe(0)
    })

    it('refuses to write anything when a system’s binary is missing', () => {
        const path = join(folder, 'package.json')
        writeFileSync(path, JSON.stringify(launcher))
        expect(() =>
            writePlatforms(binaries(PLATFORMS.slice(1)), join(folder, 'out'), path),
        ).toThrow('No binary or THIRD-PARTY-LICENSES.md for darwin-arm64')
        expect(JSON.parse(readFileSync(path, 'utf8'))).not.toHaveProperty('optionalDependencies')
    })
})
