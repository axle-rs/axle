import {
    chmodSync,
    copyFileSync,
    existsSync,
    mkdirSync,
    readFileSync,
    writeFileSync,
} from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { combinedLicense } from './licenses.ts'

export interface Platform {
    os: string
    cpu: string
    libc?: string
}

interface Launcher {
    version: string
    homepage: string
    bugs: string
    license: string
    repository: unknown
    [key: string]: unknown
}

export const PLATFORMS: Platform[] = [
    { os: 'darwin', cpu: 'arm64' },
    { os: 'darwin', cpu: 'x64' },
    { os: 'linux', cpu: 'arm64', libc: 'glibc' },
    { os: 'linux', cpu: 'x64', libc: 'glibc' },
    { os: 'win32', cpu: 'arm64' },
    { os: 'win32', cpu: 'x64' },
]

export const LAUNCHER = fileURLToPath(new URL('../npm/axle/package.json', import.meta.url))

const ROOT = new URL('..', import.meta.url)

export const THIRD_PARTY = 'THIRD-PARTY-LICENSES.md'

export const platformName = ({ os, cpu }: Platform) => `${os}-${cpu}`

export const packageName = (platform: Platform) => `@axle-rs/axle-${platformName(platform)}`

export const binaryName = ({ os }: Platform) => (os === 'win32' ? 'axle.exe' : 'axle')

export function platformManifest(platform: Platform, launcher: Launcher) {
    return {
        name: packageName(platform),
        version: launcher.version,
        description: `The Axle binary for ${platformName(platform)}, installed by @axle-rs/axle`,
        homepage: launcher.homepage,
        bugs: launcher.bugs,
        license: launcher.license,
        repository: launcher.repository,
        files: ['bin', 'LICENSE.md', THIRD_PARTY],
        os: [platform.os],
        cpu: [platform.cpu],
        ...(platform.libc ? { libc: [platform.libc] } : {}),
        publishConfig: { access: 'public' },
    }
}

export function withPlatforms(launcher: Launcher) {
    return {
        ...launcher,
        optionalDependencies: Object.fromEntries(
            PLATFORMS.map((platform) => [packageName(platform), launcher.version]),
        ),
    }
}

export function writePlatforms(binaries: string, out: string, launcherPath = LAUNCHER) {
    const launcher = JSON.parse(readFileSync(launcherPath, 'utf8')) as Launcher
    const missing = PLATFORMS.filter(
        (platform) =>
            !existsSync(join(binaries, platformName(platform), binaryName(platform))) ||
            !existsSync(join(binaries, platformName(platform), THIRD_PARTY)),
    )
    if (missing.length > 0) {
        throw new Error(
            `No binary or ${THIRD_PARTY} for ${missing.map(platformName).join(', ')} in ${binaries}`,
        )
    }
    const license = combinedLicense(
        readFileSync(new URL('LICENSE-MIT', ROOT), 'utf8').trim(),
        readFileSync(new URL('LICENSE-APACHE', ROOT), 'utf8').trim(),
    )
    const written = PLATFORMS.map((platform) => {
        const folder = join(out, platformName(platform))
        const binary = join(folder, 'bin', binaryName(platform))
        mkdirSync(join(folder, 'bin'), { recursive: true })
        copyFileSync(join(binaries, platformName(platform), binaryName(platform)), binary)
        chmodSync(binary, 0o755)
        writeFileSync(join(folder, 'LICENSE.md'), license)
        copyFileSync(join(binaries, platformName(platform), THIRD_PARTY), join(folder, THIRD_PARTY))
        writeFileSync(
            join(folder, 'package.json'),
            `${JSON.stringify(platformManifest(platform, launcher), null, 4)}\n`,
        )
        return folder
    })
    writeFileSync(launcherPath, `${JSON.stringify(withPlatforms(launcher), null, 4)}\n`)
    return written
}

if (import.meta.main) {
    const [binaries, out] = process.argv.slice(2)
    if (!binaries || !out) {
        throw new Error('Usage: node scripts/platforms.ts <binaries folder> <packages folder>')
    }
    for (const folder of writePlatforms(binaries, out)) console.log(folder)
}
