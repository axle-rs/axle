export default function generate() {
    return {
        '.oxlintrc.json': {
            json: {
                $schema: './node_modules/oxlint/configuration_schema.json',
                plugins: ['typescript', 'unicorn', 'oxc'],
                categories: { correctness: 'error', suspicious: 'warn' },
                ignorePatterns: ['dist'],
            },
        },
        'package.json': {
            json: { scripts: { lint: 'oxlint' }, devDependencies: { oxlint: '^1.97.0' } },
        },
    }
}
