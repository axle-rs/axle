import { execFile } from 'node:child_process'
import { statSync } from 'node:fs'
import { createRequire } from 'node:module'
import { delimiter, isAbsolute, join } from 'node:path'

import { binaryName, findBinary } from '@axle-rs/axle/bin/binary.js'

import { AxleError, parse } from './model.ts'

const LAUNCHER = '@axle-rs/axle/package.json'
const OUTPUT_LIMIT = 256 * 1024 * 1024

type Search = {
    setting: string
    root: string
    env: NodeJS.ProcessEnv
    platform?: NodeJS.Platform
}

const isFile = (path: string) => {
    try {
        return statSync(path).isFile()
    } catch {
        return false
    }
}

export function locate({
    setting,
    root,
    env,
    platform = process.platform,
}: Search): string | undefined {
    if (setting) return isAbsolute(setting) ? setting : join(root, setting)
    if (env['AXLE_BINARY']) return env['AXLE_BINARY']
    return installed(root, env, platform) ?? onPath(env, platform)
}

function installed(root: string, env: NodeJS.ProcessEnv, platform: NodeJS.Platform) {
    try {
        const launcher = createRequire(join(root, 'package.json')).resolve(LAUNCHER)
        return findBinary({ env, platform, resolve: createRequire(launcher).resolve })
    } catch {
        return undefined
    }
}

function onPath(env: NodeJS.ProcessEnv, platform: NodeJS.Platform) {
    const path = env['PATH'] ?? env['Path'] ?? ''
    return path
        .split(delimiter)
        .filter(Boolean)
        .map((folder) => join(folder, binaryName(platform)))
        .find(isFile)
}

export class Axle {
    readonly binary: string
    readonly root: string

    constructor(binary: string, root: string) {
        this.binary = binary
        this.root = root
    }

    text(args: string[], signal?: AbortSignal): Promise<string> {
        return new Promise((resolve, reject) => {
            execFile(
                this.binary,
                args,
                {
                    cwd: this.root,
                    env: { ...process.env, NO_COLOR: '1' },
                    maxBuffer: OUTPUT_LIMIT,
                    windowsHide: true,
                    ...(signal ? { signal } : {}),
                },
                (error, stdout, stderr) => {
                    if (error && !stdout) {
                        const reason = stderr.trim() || error.message
                        reject(new AxleError(`Axle couldn't run: ${reason}`))
                    } else {
                        resolve(stdout)
                    }
                },
            )
        })
    }

    async json<T>(args: string[], signal?: AbortSignal): Promise<T> {
        return parse(await this.text(args, signal)) as T
    }
}
