import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { ANGULAR, COMPILER, json, versions } from '../versions.ts'

export default function generate({
    variables,
    projects,
    root,
}: GeneratorInput<{ name: string; styling: 'css' | 'scss'; test: 'true' | 'false' }>) {
    const used = new Set(
        projects.flatMap((project) => {
            const config = join(root, project.path, 'angular.json')
            if (!existsSync(config)) return []
            const port = /"port"\s*:\s*(\d+)/u.exec(readFileSync(config, 'utf8'))?.[1]
            return [port ? Number(port) : 4200]
        }),
    )
    let port = 4200
    while (used.has(port)) port += 1
    const name = variables.name.split('/').at(-1) ?? variables.name
    const style = variables.styling
    const tested = variables.test === 'true'
    const build = {
        builder: '@angular/build:application',
        options: {
            browser: 'src/main.ts',
            tsConfig: 'tsconfig.app.json',
            styles: [`src/styles.${style}`],
            ...(style === 'scss' ? { inlineStyleLanguage: 'scss' } : {}),
        },
        configurations: {
            production: { outputHashing: 'all' },
            development: { optimization: false, extractLicenses: false, sourceMap: true },
        },
        defaultConfiguration: 'production',
    }
    const architect: Record<string, unknown> = {
        build,
        serve: {
            builder: '@angular/build:dev-server',
            options: { port },
            configurations: {
                production: { buildTarget: `${name}:build:production` },
                development: { buildTarget: `${name}:build:development` },
            },
            defaultConfiguration: 'development',
        },
    }
    if (tested)
        architect['test'] = {
            builder: '@angular/build:unit-test',
            options: { tsConfig: 'tsconfig.spec.json' },
        }
    const files: GeneratedFiles = {
        'angular.json': json({
            $schema: './node_modules/@angular/cli/lib/config/schema.json',
            version: 1,
            cli: { analytics: false },
            newProjectRoot: 'projects',
            projects: {
                [name]: {
                    projectType: 'application',
                    root: '',
                    sourceRoot: 'src',
                    prefix: 'app',
                    ...(style === 'scss'
                        ? { schematics: { '@schematics/angular:component': { style: 'scss' } } }
                        : {}),
                    architect,
                },
            },
        }),
        'src/index.html': `<!doctype html>
<html lang="en">
    <head>
        <meta charset="utf-8" />
        <title>${name}</title>
        <base href="/" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
    </head>
    <body>
        <app-root></app-root>
    </body>
</html>
`,
        'src/main.ts': `import { bootstrapApplication } from '@angular/platform-browser'

import { App } from './app/app'
import { config } from './app/app.config'

bootstrapApplication(App, config).catch((error: unknown) => console.error(error))
`,
        [`src/styles.${style}`]:
            'body {\n    margin: 0;\n    font-family: system-ui, sans-serif;\n}\n',
        'src/app/app.config.ts': `import { type ApplicationConfig, provideBrowserGlobalErrorListeners } from '@angular/core'
import { provideRouter } from '@angular/router'

import { routes } from './app.routes'

export const config: ApplicationConfig = {
    providers: [provideBrowserGlobalErrorListeners(), provideRouter(routes)],
}
`,
        'src/app/app.routes.ts':
            "import type { Routes } from '@angular/router'\n\nexport const routes: Routes = []\n",
        'src/app/app.ts': `import { Component, signal } from '@angular/core'
import { RouterOutlet } from '@angular/router'

@Component({
    selector: 'app-root',
    imports: [RouterOutlet],
    template: \`
        <h1>Hello from {{ name() }}</h1>
        <router-outlet />
    \`,
})
export class App {
    protected readonly name = signal('${name}')
}
`,
        'tsconfig.json': json({
            compileOnSave: false,
            compilerOptions: COMPILER,
            angularCompilerOptions: ANGULAR,
            files: [],
            references: [
                { path: './tsconfig.app.json' },
                ...(tested ? [{ path: './tsconfig.spec.json' }] : []),
            ],
        }),
        'tsconfig.app.json': json({
            extends: './tsconfig.json',
            compilerOptions: { outDir: './out-tsc/app', types: [] },
            include: ['src/**/*.ts'],
            exclude: ['src/**/*.spec.ts'],
        }),
        '.gitignore': 'node_modules/\ndist/\n.angular/\nout-tsc/\n',
    }
    const tools = ['@angular/build', '@angular/cli', '@angular/compiler-cli', 'typescript']
    const scripts: Record<string, string> = {
        dev: 'ng serve',
        build: 'ng build',
        typecheck: 'tsc -p tsconfig.app.json --noEmit',
    }
    if (tested) {
        files['src/app/app.spec.ts'] = `import { TestBed } from '@angular/core/testing'
import { expect, it } from 'vitest'

import { App } from './app'

it('says hello', async () => {
    await TestBed.configureTestingModule({ imports: [App] }).compileComponents()
    const fixture = TestBed.createComponent(App)
    await fixture.whenStable()
    const element = fixture.nativeElement as HTMLElement
    expect(element.querySelector('h1')?.textContent).toContain('Hello from ${name}')
})
`
        files['tsconfig.spec.json'] = json({
            extends: './tsconfig.json',
            compilerOptions: { outDir: './out-tsc/spec', types: ['vitest/globals'] },
            include: ['src/**/*.ts'],
        })
        tools.push('vitest', 'jsdom')
        scripts['test'] = 'ng test --watch=false'
    }
    if (style === 'scss') tools.push('sass')
    files['package.json'] = json({
        name: variables.name,
        private: true,
        type: 'module',
        scripts,
        dependencies: versions([
            '@angular/common',
            '@angular/compiler',
            '@angular/core',
            '@angular/forms',
            '@angular/platform-browser',
            '@angular/router',
            'rxjs',
            'tslib',
        ]),
        devDependencies: versions(tools),
    })
    return files
}
