import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { json, versions } from '../versions.ts'

const GREETING = `<script setup lang="ts">
defineProps<{ name: string }>()
</script>

<template>
    <h1>Hello from {{ name }}</h1>
</template>
`

const test = (
    folder: string,
    name: string,
) => `import { render, screen } from '@testing-library/vue'
import { expect, it } from 'vitest'

import Greeting from '${folder}/Greeting.vue'

it('says hello', () => {
    render(Greeting, { props: { name: '${name}' } })
    expect(screen.getByText('Hello from ${name}')).toBeDefined()
})
`

const VITEST = `import vue from '@vitejs/plugin-vue'
import { configDefaults, defineConfig } from 'vitest/config'

export default defineConfig({
    plugins: [vue()],
    test: { environment: 'jsdom', exclude: [...configDefaults.exclude, 'e2e/**'] },
})
`

const css = (tailwind: boolean) =>
    tailwind
        ? "@import 'tailwindcss';\n"
        : 'body {\n    margin: 0;\n    font-family: system-ui, sans-serif;\n}\n'

const home = (name: string) => `<script setup lang="ts">
import Greeting from '../components/Greeting.vue'
</script>

<template>
    <Greeting name="${name}" />
</template>
`

const main = (router: boolean, root: string) => `import { createApp } from 'vue'

import App from './App.vue'
${router ? "import { router } from './router'\n" : ''}import './styles.css'

createApp(App)${router ? '.use(router)' : ''}.mount('#${root}')
`

const ROUTER = `import { createRouter, createWebHistory } from 'vue-router'

import HomeView from './views/HomeView.vue'

export const router = createRouter({
    history: createWebHistory(),
    routes: [{ path: '/', component: HomeView }],
})
`

const app = (router: boolean) =>
    router
        ? '<template>\n    <RouterView />\n</template>\n'
        : `<script setup lang="ts">
import HomeView from './views/HomeView.vue'
</script>

<template>
    <HomeView />
</template>
`

const TSCONFIG = json({
    compilerOptions: {
        target: 'es2022',
        lib: ['es2022', 'dom', 'dom.iterable'],
        module: 'esnext',
        moduleResolution: 'bundler',
        jsx: 'preserve',
        strict: true,
        noEmit: true,
        skipLibCheck: true,
    },
    include: ['src/**/*.ts', 'src/**/*.vue'],
})

export default function generate({
    variables,
}: GeneratorInput<{
    name: string
    framework: 'vite' | 'nuxt' | 'rsbuild'
    router: 'true' | 'false'
    styling: 'none' | 'tailwind'
    test: 'true' | 'false'
    telemetry: 'true' | 'false'
}>) {
    const name = variables.name.split('/').at(-1) ?? variables.name
    const { framework } = variables
    const tailwind = variables.styling === 'tailwind'
    const tested = variables.test === 'true'
    const dependencies = ['vue']
    const tools = ['typescript', 'vue-tsc']
    const files: GeneratedFiles = {}
    let scripts: Record<string, string>
    let components = 'src/components'
    if (framework === 'nuxt') {
        components = 'app/components'
        dependencies.push('nuxt', 'vue-router')
        files['nuxt.config.ts'] =
            `${tailwind ? "import tailwind from '@tailwindcss/vite'\n\n" : ''}export default defineNuxtConfig({
    compatibilityDate: '2026-12-01',
    css: ['~/assets/main.css'],${tailwind ? '\n    vite: { plugins: [tailwind()] },' : ''}
    telemetry: ${variables.telemetry === 'true'},
})
`
        files['app/app.vue'] = '<template>\n    <NuxtPage />\n</template>\n'
        files['app/pages/index.vue'] = `<template>\n    <Greeting name="${name}" />\n</template>\n`
        files['app/assets/main.css'] = css(tailwind)
        files['tsconfig.json'] = json({
            files: [],
            references: [
                { path: './.nuxt/tsconfig.app.json' },
                { path: './.nuxt/tsconfig.server.json' },
                { path: './.nuxt/tsconfig.shared.json' },
                { path: './.nuxt/tsconfig.node.json' },
            ],
        })
        if (tailwind) tools.push('tailwindcss', '@tailwindcss/vite')
        scripts = {
            dev: 'nuxt dev',
            build: 'nuxt build',
            preview: 'nuxt preview',
            postinstall: 'nuxt prepare',
            typecheck: 'nuxt typecheck',
        }
    } else {
        const router = variables.router === 'true'
        const vite = framework === 'vite'
        if (router) {
            dependencies.push('vue-router')
            files['src/router.ts'] = ROUTER
        }
        files['src/main.ts'] = main(router, vite ? 'app' : 'root')
        files['src/App.vue'] = app(router)
        files['src/views/HomeView.vue'] = home(name)
        files['src/styles.css'] = css(tailwind)
        files['tsconfig.json'] = TSCONFIG
        if (vite) {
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
            files['vite.config.ts'] =
                `${tailwind ? "import tailwind from '@tailwindcss/vite'\n" : ''}import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vite'

export default defineConfig({
    plugins: [vue()${tailwind ? ', tailwind()' : ''}],
})
`
            files['src/env.d.ts'] = '/// <reference types="vite/client" />\n'
            tools.push('vite', '@vitejs/plugin-vue')
            if (tailwind) tools.push('tailwindcss', '@tailwindcss/vite')
            scripts = { dev: 'vite', build: 'vite build', preview: 'vite preview' }
        } else {
            files['rsbuild.config.ts'] = `import { defineConfig } from '@rsbuild/core'
import { pluginVue } from '@rsbuild/plugin-vue'

export default defineConfig({
    plugins: [pluginVue()],
    source: { entry: { index: './src/main.ts' } },
})
`
            files['src/env.d.ts'] =
                "/// <reference types=\"@rsbuild/core/types\" />\n\ndeclare module '*.vue' {\n    import type { DefineComponent } from 'vue'\n\n    const component: DefineComponent\n    export default component\n}\n"
            if (tailwind) {
                files['postcss.config.mjs'] =
                    "export default {\n    plugins: {\n        '@tailwindcss/postcss': {},\n    },\n}\n"
                tools.push('tailwindcss', '@tailwindcss/postcss', 'postcss')
            }
            tools.push('@rsbuild/core', '@rsbuild/plugin-vue')
            scripts = { dev: 'rsbuild dev', build: 'rsbuild build', preview: 'rsbuild preview' }
        }
        scripts['typecheck'] = 'vue-tsc --noEmit'
    }
    files[`${components}/Greeting.vue`] = GREETING
    if (tested) {
        files[`${components}/Greeting.test.ts`] = test('.', name)
        files['vitest.config.ts'] = VITEST
        tools.push(
            'vitest',
            'vite',
            '@vitejs/plugin-vue',
            '@testing-library/vue',
            '@testing-library/dom',
            'jsdom',
        )
        scripts['test'] = 'vitest run'
    }
    files['package.json'] = json({
        name: variables.name,
        private: true,
        type: 'module',
        scripts,
        dependencies: versions([...new Set(dependencies)]),
        devDependencies: versions([...new Set(tools)]),
    })
    files['.gitignore'] =
        `node_modules/\n${framework === 'nuxt' ? '.nuxt/\n.output/\n' : 'dist/\n'}`
    return files
}
