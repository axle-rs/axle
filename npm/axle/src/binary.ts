import { createRequire } from 'node:module'

export interface BinaryLookup {
    env?: NodeJS.ProcessEnv
    platform?: NodeJS.Platform
    arch?: NodeJS.Architecture
    resolve?: (request: string) => string
}

export const platformPackage = (
    platform: NodeJS.Platform = process.platform,
    arch: NodeJS.Architecture = process.arch,
) => `@axle-rs/axle-${platform}-${arch}`

export const binaryName = (platform: NodeJS.Platform = process.platform) =>
    platform === 'win32' ? 'axle.exe' : 'axle'

export function findBinary({
    env = process.env,
    platform = process.platform,
    arch = process.arch,
    resolve = createRequire(import.meta.url).resolve,
}: BinaryLookup = {}): string {
    if (env['AXLE_BINARY']) return env['AXLE_BINARY']
    const name = platformPackage(platform, arch)
    try {
        return resolve(`${name}/bin/${binaryName(platform)}`)
    } catch {
        throw new Error(
            `Axle has no prebuilt binary for ${platform}-${arch} (missing package ${name}). ` +
                'Reinstall without --no-optional, or set AXLE_BINARY to an axle executable.',
        )
    }
}
