import { cpSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { runTests } from '@vscode/test-electron'

const extension = fileURLToPath(new URL('../..', import.meta.url))
const repository = join(extension, '..', '..')
const binary =
    process.env['AXLE_BINARY'] ??
    join(repository, 'target', 'debug', process.platform === 'win32' ? 'axle.exe' : 'axle')
const workspace = mkdtempSync(join(tmpdir(), 'axle-vscode-'))
cpSync(join(repository, 'tests', 'fixtures', 'tasks'), workspace, { recursive: true })
writeFileSync(join(workspace, 'axle.toml'), '[cache]\ndir = ".axle/cache"\n')

try {
    await runTests({
        extensionDevelopmentPath: extension,
        extensionTestsPath: join(extension, 'out', 'suite.cjs'),
        launchArgs: [workspace, '--disable-extensions', '--disable-workspace-trust'],
        extensionTestsEnv: { AXLE_BINARY: binary },
        ...(process.env['VSCODE_EXECUTABLE']
            ? { vscodeExecutablePath: process.env['VSCODE_EXECUTABLE'] }
            : {}),
    })
} catch (error) {
    console.error(error instanceof Error ? error.message : error)
    process.exitCode = 1
} finally {
    rmSync(workspace, { recursive: true, force: true })
}
