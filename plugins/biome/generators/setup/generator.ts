export default function generate() {
    return {
        'biome.json': {
            json: {
                $schema: 'https://biomejs.dev/schemas/2.6.10/schema.json',
                files: { includes: ['**', '!dist'] },
                formatter: { indentStyle: 'space', indentWidth: 4, lineWidth: 100 },
                linter: { rules: { preset: 'recommended' } },
                javascript: {
                    formatter: { quoteStyle: 'single', semicolons: 'asNeeded' },
                    parser: { unsafeParameterDecoratorsEnabled: true },
                },
            },
        },
        'package.json': {
            json: {
                scripts: { check: 'biome check', 'check:fix': 'biome check --write' },
                devDependencies: { '@biomejs/biome': '^2.6.10' },
            },
        },
    }
}
