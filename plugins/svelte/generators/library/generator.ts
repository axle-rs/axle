import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { json, versions } from '../versions.ts'

const BUTTON = `<script lang="ts">
    import type { Snippet } from 'svelte'
    import type { HTMLButtonAttributes } from 'svelte/elements'

    let { children, type = 'button', ...rest }: HTMLButtonAttributes & { children: Snippet } = $props()
</script>

<button {type} {...rest}>{@render children()}</button>
`

const TEST = `import { render, screen } from '@testing-library/svelte'
import { createRawSnippet } from 'svelte'
import { expect, it } from 'vitest'

import Button from './Button.svelte'

it('shows its label', () => {
    const children = createRawSnippet(() => ({ render: () => '<span>Save</span>' }))
    render(Button, { children })
    expect(screen.getByRole('button', { name: 'Save' })).toBeDefined()
})
`

export default function generate({
    variables,
}: GeneratorInput<{ name: string; test: 'true' | 'false' }>) {
    const tested = variables.test === 'true'
    const tools = [
        '@sveltejs/kit',
        '@sveltejs/package',
        '@sveltejs/vite-plugin-svelte',
        'svelte',
        'svelte-check',
        'typescript',
        'vite',
    ]
    const scripts: Record<string, string> = {
        build: 'svelte-kit sync && svelte-package',
        typecheck: 'svelte-kit sync && svelte-check --tsconfig ./tsconfig.json',
    }
    const files: GeneratedFiles = {
        'src/app.html':
            '<!doctype html>\n<html lang="en">\n    <head>\n        %sveltekit.head%\n    </head>\n    <body>\n        %sveltekit.body%\n    </body>\n</html>\n',
        'src/lib/index.ts': "export { default as Button } from './Button.svelte'\n",
        'src/lib/Button.svelte': BUTTON,
        'vite.config.ts':
            "import { sveltekit } from '@sveltejs/kit/vite'\nimport { defineConfig } from 'vite'\n\nexport default defineConfig({\n    plugins: [sveltekit()],\n})\n",
        'tsconfig.json': json({
            extends: '$app/tsconfig',
            compilerOptions: { strict: true },
            include: ['src', '*'],
            exclude: ['src/service-worker'],
        }),
        '.gitignore': 'node_modules/\n.svelte-kit/\ndist/\n',
    }
    if (tested) {
        files['src/lib/Button.test.ts'] = TEST
        files['vitest.config.ts'] = `import { sveltekit } from '@sveltejs/kit/vite'
import { configDefaults, defineConfig } from 'vitest/config'

export default defineConfig({
    plugins: [sveltekit()],
    resolve: { conditions: ['browser'] },
    test: { environment: 'jsdom', exclude: [...configDefaults.exclude, 'e2e/**'] },
})
`
        tools.push('vitest', '@testing-library/svelte', '@testing-library/dom', 'jsdom')
        scripts['test'] = 'vitest run'
    }
    files['package.json'] = json({
        name: variables.name,
        version: '0.0.0',
        type: 'module',
        svelte: './dist/index.js',
        types: './dist/index.d.ts',
        exports: {
            '.': {
                types: './dist/index.d.ts',
                development: './src/lib/index.ts',
                svelte: './dist/index.js',
            },
        },
        files: ['dist', '!dist/**/*.test.*'],
        scripts,
        peerDependencies: { svelte: versions(['svelte'])['svelte'] },
        devDependencies: versions(tools),
    })
    return files
}
