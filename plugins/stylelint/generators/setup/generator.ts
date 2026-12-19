export default function generate() {
    return {
        'stylelint.config.mjs':
            "export default {\n    extends: ['stylelint-config-standard'],\n    ignoreFiles: ['dist/**'],\n}\n",
        'package.json': {
            json: {
                scripts: { 'lint:css': 'stylelint "**/*.css" --allow-empty-input' },
                devDependencies: { stylelint: '^18.2.0', 'stylelint-config-standard': '^41.1.0' },
            },
        },
    }
}
