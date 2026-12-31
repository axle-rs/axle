const VERSIONS = {
    '@types/express': '5.0.6',
    '@types/node': '26.6.12',
    '@types/supertest': '7.2.1',
    esbuild: '0.28.2',
    express: '5.3.0',
    rollup: '4.70.1',
    'rollup-plugin-esbuild': '6.2.1',
    supertest: '7.3.2',
    tsdown: '0.23.11',
    tsx: '4.23.16',
    typescript: '6.0.3',
    vite: '8.4.4',
    vitest: '5.1.2',
}

export const versions = (names: string[]): Record<string, string> =>
    Object.fromEntries(
        names.toSorted().map((name) => [name, `^${VERSIONS[name as keyof typeof VERSIONS]}`]),
    )

export const json = (value: unknown) => ({ json: value })

export const tsconfig = (lib: string[], declarations: boolean, types: string[] = []) =>
    json({
        compilerOptions: {
            target: 'es2022',
            lib,
            ...(types.length > 0 ? { types } : {}),
            module: 'nodenext',
            strict: true,
            noEmit: true,
            skipLibCheck: true,
            ...(declarations ? { isolatedDeclarations: true, declaration: true } : {}),
            rewriteRelativeImportExtensions: true,
            verbatimModuleSyntax: true,
        },
        include: ['src'],
    })
