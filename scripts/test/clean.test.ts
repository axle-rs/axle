import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, relative } from 'node:path'

import { afterEach, beforeEach, describe, expect, it } from 'vitest'

import { cleanTargets } from '../clean.ts'

let root: string

const touch = (path: string) => {
    const full = join(root, path)
    mkdirSync(join(full, '..'), { recursive: true })
    writeFileSync(full, '')
}

const targets = () =>
    cleanTargets(root)
        .map((path) => relative(root, path).replaceAll('\\', '/'))
        .toSorted()

beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'axle-clean-'))
})

afterEach(() => {
    rmSync(root, { recursive: true, force: true })
})

describe('cleanTargets', () => {
    it('finds build output, caches and dependencies everywhere', () => {
        touch('target/debug/axle')
        touch('.axle/cache/entry')
        touch('node_modules/oxfmt/index.js')
        touch('editors/vscode/node_modules/x/index.js')
        touch('editors/vscode/dist/extension.cjs')
        touch('editors/vscode/axle-0.0.0.vsix')
        touch('editors/vscode/LICENSE.md')
        touch('editors/vscode/THIRD-PARTY-LICENSES.md')
        touch('THIRD-PARTY-LICENSES.md')
        touch('npm/axle/LICENSE.md')
        touch('plugins/vite/LICENSE.md')
        touch('tests/coverage/index.html')
        touch('npm/axle/axle-rs-axle-0.0.0.tgz')
        touch('editors/vscode/out/extension.js')
        touch('pnpm-debug.log')
        touch('docs/.DS_Store')
        touch('crates/Thumbs.db')
        touch('website/.astro/types.d.ts')
        touch('website/dist/index.html')
        touch('editors/jetbrains/build/distributions/axle-jetbrains-0.0.0.zip')
        touch('editors/jetbrains/.gradle/file-system.probe')
        touch('editors/jetbrains/.intellijPlatform/sandbox/log')
        touch('editors/jetbrains/.kotlin/sessions/x')
        touch('plugins/cargo/target/release/axle-plugin-cargo')
        touch('plugins/dotnet/tests/bin/Debug/tests.dll')
        touch('plugins/dotnet/tests/obj/project.assets.json')
        touch('plugins/maven/build/test/axle/maven/MavenTest.class')
        touch('plugins/maven/src/axle/plugin/Json.java')
        touch('plugins/maven/generators/java.ts')
        expect(targets()).toEqual([
            '.axle',
            'THIRD-PARTY-LICENSES.md',
            'crates/Thumbs.db',
            'docs/.DS_Store',
            'editors/jetbrains/.gradle',
            'editors/jetbrains/.intellijPlatform',
            'editors/jetbrains/.kotlin',
            'editors/jetbrains/build',
            'editors/vscode/LICENSE.md',
            'editors/vscode/THIRD-PARTY-LICENSES.md',
            'editors/vscode/axle-0.0.0.vsix',
            'editors/vscode/dist',
            'editors/vscode/node_modules',
            'editors/vscode/out',
            'node_modules',
            'npm/axle/LICENSE.md',
            'npm/axle/axle-rs-axle-0.0.0.tgz',
            'plugins/cargo/target',
            'plugins/dotnet/tests/bin',
            'plugins/dotnet/tests/obj',
            'plugins/maven/build',
            'plugins/maven/generators/java.ts',
            'plugins/maven/src/axle/plugin',
            'plugins/vite/LICENSE.md',
            'pnpm-debug.log',
            'target',
            'tests/coverage',
            'website/.astro',
            'website/dist',
        ])
    })

    it('lists a folder once and never looks inside one it is already removing', () => {
        touch('target/debug/build/axle-cli/out/stamp')
        touch('target/release/axle.log')
        touch('node_modules/pkg/dist/index.js')
        expect(targets()).toEqual(['node_modules', 'target'])
    })

    it('leaves source code, licenses, docs and secrets alone', () => {
        touch('crates/axle-cli/src/main.rs')
        touch('plugins/cargo/src/main.rs')
        touch('plugins/maven/src/axle/maven/Main.java')
        touch('plugins/java-shared/src/axle/plugin/Json.java')
        touch('plugins/java-shared/generators/java.ts')
        touch('plugins/maven/generators/app/generator.ts')
        touch('editors/vscode/src/extension.ts')
        touch('editors/jetbrains/src/main/kotlin/dev/axlers/axle/Axle.kt')
        touch('editors/jetbrains/gradle/wrapper/gradle-wrapper.jar')
        touch('LICENSE-MIT')
        touch('docs/LICENSE.md')
        touch('CHANGELOG.md')
        touch('plugins/vite/CHANGELOG.md')
        touch('editors/vscode/CHANGELOG.md')
        touch('.env')
        touch('.env.local')
        touch('.idea/workspace.xml')
        touch('.vscode/settings.json')
        touch('.git/config')
        expect(targets()).toEqual([])
    })
})
