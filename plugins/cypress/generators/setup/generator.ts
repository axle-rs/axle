import type { GeneratorInput } from '@axle-rs/plugin/generators'
const PORTS: [string, number][] = [
    ['next', 3000],
    ['nuxt', 3000],
    ['astro', 4321],
    ['@angular/core', 4200],
    ['expo', 8081],
    ['@rsbuild/core', 3000],
    ['@rspack/cli', 8080],
    ['webpack-dev-server', 8080],
    ['vite', 5173],
]

const served = (dependencies: string[]) => {
    const found = PORTS.find(([name]) => dependencies.includes(name))
    return `http://localhost:${found ? found[1] : 3000}`
}

export default function generate({
    variables,
    projects,
}: GeneratorInput<{ package: string; url: string }>) {
    const project = projects.find((each) => each.name === variables.package)
    const url = variables.url || served(project?.dependencies ?? [])
    return {
        'cypress.config.ts': `import { defineConfig } from 'cypress'

export default defineConfig({
    e2e: { baseUrl: '${url}' },
})
`,
        'cypress/e2e/home.cy.ts': `describe('the home page', () => {
    it('opens', () => {
        cy.visit('/')
    })
})
`,
        'cypress/support/e2e.ts': 'export {}\n',
        'cypress/tsconfig.json': {
            json: { compilerOptions: { types: ['cypress'] }, include: ['**/*.ts'] },
        },
        'package.json': {
            json: {
                scripts: { e2e: 'cypress run', 'e2e:open': 'cypress open' },
                devDependencies: { cypress: '^16.5.1', typescript: '^6.0.3' },
            },
        },
    }
}
