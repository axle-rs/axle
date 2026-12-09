const VERSIONS = {
    '@angular/build': '^22.3.0',
    '@angular/cli': '^22.3.0',
    '@angular/common': '^22.3.2',
    '@angular/compiler': '^22.3.2',
    '@angular/compiler-cli': '^22.3.2',
    '@angular/core': '^22.3.2',
    '@angular/forms': '^22.3.2',
    '@angular/platform-browser': '^22.3.2',
    '@angular/router': '^22.3.2',
    jsdom: '^31.0.1',
    'ng-packagr': '^22.3.0',
    rxjs: '^7.8.2',
    sass: '^1.109.0',
    tslib: '^2.9.1',
    typescript: '~6.0.3',
    vitest: '^5.1.2',
}

export const versions = (names: string[]): Record<string, string> =>
    Object.fromEntries(
        names.toSorted().map((name) => [name, VERSIONS[name as keyof typeof VERSIONS]]),
    )

export const json = (value: unknown) => ({ json: value })

export const COMPILER = {
    strict: true,
    noImplicitOverride: true,
    noPropertyAccessFromIndexSignature: true,
    noImplicitReturns: true,
    noFallthroughCasesInSwitch: true,
    skipLibCheck: true,
    isolatedModules: true,
    experimentalDecorators: true,
    importHelpers: true,
    target: 'es2022',
    module: 'preserve',
}

export const ANGULAR = {
    enableI18nLegacyMessageIdFormat: false,
    strictInjectionParameters: true,
    strictInputAccessModifiers: true,
    strictTemplates: true,
}

export const pascal = (name: string) =>
    name
        .split('-')
        .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
        .join('')

export const kebab = (name: string) =>
    name
        .replaceAll(/([a-z0-9])([A-Z])/gu, '$1-$2')
        .replaceAll(/([A-Z])([A-Z][a-z])/gu, '$1-$2')
        .toLowerCase()
