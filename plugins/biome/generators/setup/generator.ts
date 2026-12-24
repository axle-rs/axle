const VERSION = '2.6.10'

export default function generate() {
    return {
        'biome.json': {
            json: {
                $schema: `https://biomejs.dev/schemas/${VERSION}/schema.json`,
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
                devDependencies: { '@biomejs/biome': `^${VERSION}` },
            },
        },
    }
}
