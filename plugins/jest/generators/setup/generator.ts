import type { GeneratorInput } from '@axle-rs/plugin/generators'
export default function generate({
    variables,
}: GeneratorInput<{ package: string; environment: 'node' | 'jsdom' }>) {
    const jsdom = variables.environment === 'jsdom'
    const tools: Record<string, string> = {
        '@types/jest': '^30.0.0',
        jest: '^30.5.2',
        'ts-jest': '^29.4.15',
        typescript: '^6.0.3',
    }
    if (jsdom) tools['jest-environment-jsdom'] = '^30.5.2'
    return {
        'jest.config.mjs': `export default {
    preset: 'ts-jest',
    testEnvironment: '${variables.environment}',
    testPathIgnorePatterns: ['/node_modules/', '/dist/'],
}
`,
        'tsconfig.json': { json: { compilerOptions: { types: ['jest'] } } },
        'package.json': {
            json: { scripts: { test: 'jest --passWithNoTests' }, devDependencies: tools },
        },
    }
}
