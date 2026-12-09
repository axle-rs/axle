import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { json, versions } from '../versions.ts'

const GREETING = `<script lang="ts">
    let { name }: { name: string } = $props()
</script>

<h1>Hello from {name}</h1>
`

const test = (name: string) => `import { render, screen } from '@testing-library/svelte'
import { expect, it } from 'vitest'

import Greeting from './Greeting.svelte'

it('says hello', () => {
    render(Greeting, { name: '${name}' })
    expect(screen.getByText('Hello from ${name}')).toBeDefined()
})
`

const css = (tailwind: boolean) =>
    tailwind
        ? "@import 'tailwindcss';\n"
        : 'body {\n    margin: 0;\n    font-family: system-ui, sans-serif;\n}\n'

const viteConfig = (kit: boolean, tailwind: boolean) => `${
    kit
        ? "import adapter from '@sveltejs/adapter-auto'\nimport { sveltekit } from '@sveltejs/kit/vite'\n"
        : "import { svelte } from '@sveltejs/vite-plugin-svelte'\n"
}${tailwind ? "import tailwind from '@tailwindcss/vite'\n" : ''}import { defineConfig } from 'vite'

export default defineConfig({
    plugins: [${tailwind ? 'tailwind(), ' : ''}${kit ? 'sveltekit({ adapter: adapter() })' : 'svelte()'}],
})
`

const vitestConfig = (plugin: string, from: string) => `import { ${plugin} } from '${from}'
import { configDefaults, defineConfig } from 'vitest/config'

export default defineConfig({
    plugins: [${plugin}()],
    resolve: { conditions: ['browser'] },
    test: { environment: 'jsdom', exclude: [...configDefaults.exclude, 'e2e/**'] },
})
`

export default function generate({
    variables,
}: GeneratorInput<{
    name: string
    framework: 'sveltekit' | 'vite'
    styling: 'none' | 'tailwind'
    test: 'true' | 'false'
}>) {
    const name = variables.name.split('/').at(-1) ?? variables.name
    const kit = variables.framework === 'sveltekit'
    const tailwind = variables.styling === 'tailwind'
    const tested = variables.test === 'true'
    const tools = ['@sveltejs/vite-plugin-svelte', 'svelte', 'svelte-check', 'typescript', 'vite']
    const lib = 'src/lib'
    const files: GeneratedFiles = { [`${lib}/Greeting.svelte`]: GREETING }
    let scripts: Record<string, string>
    files['vite.config.ts'] = viteConfig(kit, tailwind)
    if (kit) {
        tools.push('@sveltejs/kit', '@sveltejs/adapter-auto')
        files['src/app.html'] = `<!doctype html>
<html lang="en">
    <head>
        <meta charset="utf-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        %sveltekit.head%
    </head>
    <body data-sveltekit-preload-data="hover">
        <div style="display: contents">%sveltekit.body%</div>
    </body>
</html>
`
        files['src/app.d.ts'] = 'declare global {\n    namespace App {}\n}\n\nexport {}\n'
        files['src/app.css'] = css(tailwind)
        files['src/routes/+layout.svelte'] = `<script lang="ts">
    import '../app.css'

    let { children } = $props()
</script>

{@render children()}
`
        files['src/routes/+page.svelte'] = `<script lang="ts">
    import Greeting from '#lib/Greeting.svelte'
</script>

<Greeting name="${name}" />
`
        files['tsconfig.json'] = json({
            extends: '$app/tsconfig',
            compilerOptions: { strict: true },
            include: ['src', '*'],
            exclude: ['src/service-worker'],
        })
        scripts = {
            dev: 'vite dev',
            build: 'vite build',
            preview: 'vite preview',
            typecheck: 'svelte-kit sync && svelte-check --tsconfig ./tsconfig.json',
        }
    } else {
        files['svelte.config.js'] =
            "import { vitePreprocess } from '@sveltejs/vite-plugin-svelte'\n\nexport default { preprocess: vitePreprocess() }\n"
        files['index.html'] = `<!doctype html>
<html lang="en">
    <head>
        <meta charset="UTF-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1.0" />
        <title>${name}</title>
    </head>
    <body>
        <div id="app"></div>
        <script type="module" src="/src/main.ts"></script>
    </body>
</html>
`
        files['src/main.ts'] = `import { mount } from 'svelte'

import App from './App.svelte'
import './app.css'

export default mount(App, { target: document.getElementById('app')! })
`
        files['src/App.svelte'] = `<script lang="ts">
    import Greeting from './lib/Greeting.svelte'
</script>

<Greeting name="${name}" />
`
        files['src/app.css'] = css(tailwind)
        files['src/vite-env.d.ts'] =
            '/// <reference types="svelte" />\n/// <reference types="vite/client" />\n'
        files['tsconfig.json'] = json({
            compilerOptions: {
                target: 'es2022',
                module: 'esnext',
                moduleResolution: 'bundler',
                verbatimModuleSyntax: true,
                strict: true,
                skipLibCheck: true,
                noEmit: true,
            },
            include: ['src'],
        })
        scripts = {
            dev: 'vite',
            build: 'vite build',
            preview: 'vite preview',
            typecheck: 'svelte-check',
        }
    }
    if (tailwind) tools.push('tailwindcss', '@tailwindcss/vite')
    if (tested) {
        files[`${lib}/Greeting.test.ts`] = test(name)
        files['vitest.config.ts'] = kit
            ? vitestConfig('sveltekit', '@sveltejs/kit/vite')
            : vitestConfig('svelte', '@sveltejs/vite-plugin-svelte')
        tools.push('vitest', '@testing-library/svelte', '@testing-library/dom', 'jsdom')
        scripts['test'] = 'vitest run'
    }
    files['package.json'] = json({
        name: variables.name,
        private: true,
        type: 'module',
        ...(kit && { imports: { '#lib/*': './src/lib/*' } }),
        scripts,
        devDependencies: versions(tools),
    })
    files['.gitignore'] = `node_modules/\n${kit ? '.svelte-kit/\nbuild/\n' : 'dist/\n'}`
    return files
}
