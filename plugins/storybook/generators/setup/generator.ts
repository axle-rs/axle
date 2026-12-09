import type { GeneratorInput } from '@axle-rs/plugin/generators'
export default function generate({
    variables,
}: GeneratorInput<{ package: string; framework: 'react-vite' | 'vue3-vite' | 'sveltekit' }>) {
    const framework = `@storybook/${variables.framework}`
    const stories =
        variables.framework === 'sveltekit'
            ? 'svelte'
            : variables.framework === 'vue3-vite'
              ? 'vue'
              : 'tsx'
    const tools: Record<string, string> = { [framework]: '^11.0.2', storybook: '^11.0.3' }
    if (variables.framework === 'react-vite') tools['react-docgen'] = '^8.0.2'
    return {
        '.storybook/main.ts': `import type { StorybookConfig } from '${framework}'

const config: StorybookConfig = {
    stories: ['../src/**/*.stories.@(ts|${stories})'],
    framework: '${framework}',
}

export default config
`,
        '.storybook/preview.ts': `import type { Preview } from '${framework}'

const preview: Preview = {}

export default preview
`,
        '.gitignore': 'storybook-static/\n',
        'package.json': {
            json: {
                scripts: {
                    storybook: 'storybook dev -p 6006',
                    'build-storybook': 'storybook build',
                },
                devDependencies: tools,
            },
        },
    }
}
