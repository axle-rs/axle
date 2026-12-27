const BUILT = [
    'dist',
    'build',
    'out',
    'coverage',
    'storybook-static',
    '.next',
    '.nuxt',
    '.output',
    '.svelte-kit',
    '.astro',
]

export default function generate() {
    const ignored = BUILT.map((folder) => `'${folder}/**'`).join(', ')
    return {
        'stylelint.config.mjs': `export default {\n    extends: ['stylelint-config-standard'],\n    ignoreFiles: [${ignored}],\n}\n`,
        'package.json': {
            json: {
                scripts: { 'lint:css': 'stylelint "**/*.css" --allow-empty-input' },
                devDependencies: { stylelint: '^18.2.0', 'stylelint-config-standard': '^41.1.0' },
            },
        },
    }
}
