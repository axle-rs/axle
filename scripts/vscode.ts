import { spawnSync } from 'node:child_process'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

export const vscodeArgs = (root: string) => [
    '--new-window',
    `--extensionDevelopmentPath=${join(root, 'editors', 'vscode')}`,
    root,
]

if (import.meta.main) {
    const root = fileURLToPath(new URL('..', import.meta.url))
    const args = vscodeArgs(root.replace(/[\\/]$/, ''))
    const result =
        process.platform === 'win32'
            ? spawnSync(`code ${args.map((arg) => `"${arg}"`).join(' ')}`, {
                  shell: true,
                  stdio: 'inherit',
              })
            : spawnSync('code', args, { stdio: 'inherit' })
    if (result.status !== 0) {
        console.error(
            `vscode: couldn't start VS Code; make sure the "code" command is on your PATH`,
        )
        process.exit(result.status ?? 1)
    }
}
