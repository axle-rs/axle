import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

import { expect, it } from 'vitest'

import { axle, folder } from '../../testing.mts'

it('writes a component with its styles and test in a folder through react:component', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['packages/*'] }),
        'axle.toml': `[plugins.react]\nsource = "${plugin}"\n`,
        'packages/ui/package.json': JSON.stringify({ name: '@acme/ui' }),
    })
    const generated = axle(root, [
        'generate',
        'react:component',
        'DatePicker',
        '--set',
        'package=@acme/ui',
        '--set',
        'styles=css-modules',
        '--set',
        'nested=true',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const component = join(root, 'packages/ui/src/components/DatePicker')
    expect(readFileSync(join(component, 'DatePicker.tsx'), 'utf8')).toContain(
        '<div className={styles.root}>',
    )
    expect(readFileSync(join(component, 'DatePicker.test.tsx'), 'utf8')).toContain(
        "import { DatePicker } from './DatePicker'",
    )
    expect(readFileSync(join(component, 'index.ts'), 'utf8')).toBe("export * from './DatePicker'\n")
    expect(existsSync(join(component, 'DatePicker.module.css'))).toBe(true)
}, 120_000)

it('writes a hook without a test through react:hook', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['packages/*'] }),
        'axle.toml': `[plugins.react]\nsource = "${plugin}"\n`,
        'packages/ui/package.json': JSON.stringify({ name: '@acme/ui' }),
    })
    const generated = axle(root, [
        'generate',
        'react:hook',
        'useToggle',
        '--set',
        'package=@acme/ui',
        '--set',
        'test=false',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    expect(readFileSync(join(root, 'packages/ui/src/hooks/useToggle.ts'), 'utf8')).toContain(
        'export function useToggle<T>(initial: T)',
    )
    expect(existsSync(join(root, 'packages/ui/src/hooks/useToggle.test.ts'))).toBe(false)
}, 120_000)

it('creates a Vite app with React Router and Playwright in apps through react:app', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({
            name: 'root',
            private: true,
            packageManager: 'pnpm@12.29.0',
        }),
        'pnpm-workspace.yaml': 'packages:\n    - apps/*\n',
        'axle.toml': `[plugins.react]\nsource = "${plugin}"\n`,
        'apps/site/package.json': JSON.stringify({ name: 'site' }),
    })
    const generated = axle(root, [
        'generate',
        'react:app',
        'web',
        '--set',
        'framework=vite',
        '--set',
        'routing=react-router',
        '--set',
        'e2e=true',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const manifest = readFileSync(join(root, 'apps/web/package.json'), 'utf8')
    expect(manifest).toContain('"react-router"')
    expect(manifest).toContain('"build": "vite build"')
    expect(readFileSync(join(root, 'apps/web/playwright.config.ts'), 'utf8')).toContain(
        "command: 'pnpm run dev'",
    )
}, 120_000)

it('creates a Next.js app whose typecheck waits for the build through react:app', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({
            name: 'root',
            private: true,
            packageManager: 'pnpm@12.29.0',
        }),
        'pnpm-workspace.yaml': 'packages:\n    - apps/*\n',
        'axle.toml': `[plugins.react]\nsource = "${plugin}"\n`,
        'apps/site/package.json': JSON.stringify({ name: 'site' }),
    })
    const generated = axle(root, [
        'generate',
        'react:app',
        'web',
        '--set',
        'framework=next',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    expect(readFileSync(join(root, 'apps/web/axle.toml'), 'utf8')).toBe(
        '[tasks.typecheck]\ndependsOn = ["^typecheck", "build"]\n',
    )
    expect(readFileSync(join(root, 'apps/web/AGENTS.md'), 'utf8')).toContain(
        '<!-- BEGIN:nextjs-agent-rules -->',
    )
}, 120_000)

it('creates a library in packages through react:library', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['packages/*'] }),
        'axle.toml': `[plugins.react]\nsource = "${plugin}"\n`,
        'packages/core/package.json': JSON.stringify({ name: 'core' }),
    })
    const generated = axle(root, [
        'generate',
        'react:library',
        '@acme/ui',
        '--set',
        'test=false',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const library = join(root, 'packages/ui')
    expect(readFileSync(join(library, 'package.json'), 'utf8')).toContain('"build": "tsdown"')
    expect(existsSync(join(library, 'src/button.test.tsx'))).toBe(false)
}, 120_000)

it('creates an Expo app with the versions its SDK expects through react:native-app', () => {
    const plugin = fileURLToPath(new URL('..', import.meta.url)).replaceAll('\\', '/')
    const root = folder({
        'package.json': JSON.stringify({ name: 'root', private: true, workspaces: ['apps/*'] }),
        'axle.toml': `[plugins.react]\nsource = "${plugin}"\n`,
    })
    const generated = axle(root, [
        'generate',
        'react:native-app',
        'mobile',
        '--set',
        'test=false',
        '--no-install',
    ])
    expect(generated.stderr).toBe('')
    const app = join(root, 'apps/mobile')
    const manifest = JSON.parse(readFileSync(join(app, 'package.json'), 'utf8')) as {
        dependencies: Record<string, string>
        devDependencies: Record<string, string>
    }
    expect(manifest.dependencies).toMatchObject({
        expo: expect.stringMatching(/^\^58\./),
        react: '19.3.0',
        'react-dom': '19.3.0',
        'react-native': '0.88.2',
        'react-native-screens': '~4.31.0',
    })
    expect(manifest.devDependencies['typescript']).toBe('~6.0.3')
    expect(readFileSync(join(app, 'app/_layout.tsx'), 'utf8')).toContain(
        `<Stack.Screen name="index" options={{ title: 'Home' }} />`,
    )
}, 120_000)
