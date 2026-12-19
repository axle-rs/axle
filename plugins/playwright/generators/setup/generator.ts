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
    packageManager,
}: GeneratorInput<{ package: string; url: string; server: string }>) {
    const server = variables.server || `${packageManager} run dev`
    const project = projects.find((each) => each.name === variables.package)
    const url = variables.url || served(project?.dependencies ?? [])
    return {
        'playwright.config.ts': `import { defineConfig, devices } from '@playwright/test'

export default defineConfig({
    testDir: 'e2e',
    use: { baseURL: '${url}' },
    projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
    webServer: { command: '${server}', url: '${url}', reuseExistingServer: true },
})
`,
        'e2e/home.spec.ts': `import { expect, test } from '@playwright/test'

test('opens the home page', async ({ page }) => {
    await page.goto('/')
    await expect(page).toHaveURL('/')
})
`,
        '.gitignore': 'test-results/\nplaywright-report/\n',
        'package.json': {
            json: {
                scripts: { e2e: 'playwright test' },
                devDependencies: { '@playwright/test': '^1.65.2' },
            },
        },
    }
}
