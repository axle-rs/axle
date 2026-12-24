import type { GeneratorInput } from '@axle-rs/plugin/generators'
const VERSIONS = {
    '@astrojs/check': '0.9.12',
    '@astrojs/mdx': '8.2.0',
    '@astrojs/react': '7.1.10',
    '@astrojs/sitemap': '3.7.7',
    '@astrojs/svelte': '9.1.7',
    '@astrojs/vue': '7.1.7',
    '@tailwindcss/vite': '4.3.5',
    '@types/react': '19.3.3',
    '@types/react-dom': '19.3.0',
    astro: '7.4.14',
    react: '19.3.1',
    'react-dom': '19.3.1',
    svelte: '5.60.2',
    tailwindcss: '4.3.5',
    typescript: '6.0.3',
    vue: '3.5.47',
}

const PACKAGES = {
    react: ['@astrojs/react', 'react', 'react-dom', '@types/react', '@types/react-dom'],
    vue: ['@astrojs/vue', 'vue'],
    svelte: ['@astrojs/svelte', 'svelte'],
    mdx: ['@astrojs/mdx'],
    sitemap: ['@astrojs/sitemap'],
}

const versions = (names: string[]) =>
    Object.fromEntries(
        names.toSorted().map((name) => [name, `^${VERSIONS[name as keyof typeof VERSIONS]}`]),
    )

export default function generate({
    variables,
}: GeneratorInput<{ name: string; integrations: string; styling: 'none' | 'tailwind' }>) {
    const name = variables.name.split('/').at(-1) ?? variables.name
    const chosen = variables.integrations
        .split(',')
        .map((part) => part.trim())
        .filter(Boolean) as (keyof typeof PACKAGES)[]
    const tailwind = variables.styling === 'tailwind'
    const imports = chosen.map(
        (integration) => `import ${integration} from '@astrojs/${integration}'`,
    )
    if (tailwind) imports.push("import tailwind from '@tailwindcss/vite'")
    const dependencies = ['astro', ...chosen.flatMap((integration) => PACKAGES[integration])]
    if (tailwind) dependencies.push('tailwindcss', '@tailwindcss/vite')
    const site = chosen.includes('sitemap') ? "\n    site: 'https://example.com'," : ''
    return {
        'astro.config.mjs': `${[...imports.toSorted(), "import { defineConfig } from 'astro/config'"].join('\n')}

export default defineConfig({${site}
    integrations: [${chosen.map((integration) => `${integration}()`).join(', ')}],${tailwind ? '\n    vite: { plugins: [tailwind()] },' : ''}
})
`,
        'src/layouts/Layout.astro': `---
import '../styles/global.css'

const { title } = Astro.props
---

<!doctype html>
<html lang="en">
    <head>
        <meta charset="utf-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        <title>{title}</title>
    </head>
    <body>
        <slot />
    </body>
</html>
`,
        'src/pages/index.astro': `---
import Layout from '../layouts/Layout.astro'
---

<Layout title="${name}">
    <h1>Hello from ${name}</h1>
</Layout>
`,
        'src/styles/global.css': tailwind
            ? "@import 'tailwindcss';\n"
            : 'body {\n    margin: 0;\n    font-family: system-ui, sans-serif;\n}\n',
        'tsconfig.json': {
            json: {
                extends: 'astro/tsconfigs/strict',
                include: ['.astro/types.d.ts', '**/*'],
                exclude: ['dist'],
                ...(chosen.includes('react')
                    ? { compilerOptions: { jsx: 'react-jsx', jsxImportSource: 'react' } }
                    : {}),
            },
        },
        'package.json': {
            json: {
                name: variables.name,
                private: true,
                type: 'module',
                scripts: {
                    dev: 'astro dev',
                    build: 'astro build',
                    preview: 'astro preview',
                    typecheck: 'astro check',
                },
                dependencies: versions(dependencies),
                devDependencies: versions(['@astrojs/check', 'typescript']),
            },
        },
        '.gitignore': 'node_modules/\ndist/\n.astro/\n',
    }
}
