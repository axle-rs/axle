import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, folder } from '../../testing.mts'

const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')

const repository = () =>
    folder({
        'package.json': JSON.stringify({
            name: 'root',
            private: true,
            workspaces: ['apps/*', 'packages/*'],
        }),
        'axle.toml': `[plugins.vue]\nsource = "${plugin}"\n`,
        'packages/ui/package.json': JSON.stringify({ name: '@acme/ui' }),
        'apps/site/package.json': JSON.stringify({ name: 'site' }),
    })

it('creates a Nuxt app in apps through vue:app', () => {
    const root = repository()
    const generated = axle(root, [
        'generate',
        'vue:app',
        'shop',
        '--set',
        'framework=nuxt',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const app = join(root, 'apps/shop')
    const manifest = JSON.parse(readFileSync(join(app, 'package.json'), 'utf8')) as {
        name: string
        scripts: Record<string, string>
        dependencies: Record<string, string>
    }
    expect(manifest.name).toBe('shop')
    expect(manifest.scripts['dev']).toBe('nuxt dev')
    expect(Object.keys(manifest.dependencies)).toContain('nuxt')
    expect(readFileSync(join(app, 'app/pages/index.vue'), 'utf8')).toContain(
        '<Greeting name="shop" />',
    )
    expect(existsSync(join(app, 'app/components/Greeting.test.ts'))).toBe(true)
}, 120_000)

it('creates a library in packages through vue:library', () => {
    const root = repository()
    const generated = axle(root, [
        'generate',
        'vue:library',
        '@acme/kit',
        '--set',
        'test=false',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const library = join(root, 'packages/kit')
    expect(readFileSync(join(library, 'package.json'), 'utf8')).toContain(
        '"build": "vite build && vue-tsc -p tsconfig.build.json"',
    )
    expect(existsSync(join(library, 'src/AppButton.vue'))).toBe(true)
    expect(existsSync(join(library, 'src/AppButton.test.ts'))).toBe(false)
}, 120_000)

it('writes a component and a composable into a package', () => {
    const root = repository()
    expect(
        axle(root, [
            'generate',
            'vue:component',
            'DatePicker',
            '--set',
            'package=@acme/ui',
            '--no-install',
        ]).stderr,
    ).toBe('')
    expect(readFileSync(join(root, 'packages/ui/src/components/DatePicker.vue'), 'utf8')).toContain(
        '<section class="date-picker">',
    )
    expect(
        axle(root, [
            'generate',
            'vue:composable',
            'useCounter',
            '--set',
            'package=@acme/ui',
            '--no-install',
        ]).stderr,
    ).toBe('')
    expect(
        readFileSync(join(root, 'packages/ui/src/composables/useCounter.test.ts'), 'utf8'),
    ).toContain("import { useCounter } from './useCounter'")
}, 120_000)
