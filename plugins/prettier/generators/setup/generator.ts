export default function generate() {
    return {
        '.prettierrc.json': {
            json: { semi: false, singleQuote: true, tabWidth: 4, printWidth: 100 },
        },
        '.prettierignore': 'dist\n',
        'package.json': {
            json: {
                scripts: { format: 'prettier --write .', 'format:check': 'prettier --check .' },
                devDependencies: { prettier: '^3.10.2' },
            },
        },
    }
}
