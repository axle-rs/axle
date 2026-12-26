import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { json, versions, VITEST } from '../versions.ts'

const PORTS = {
    vite: 5173,
    next: 3000,
    'react-router': 5173,
    rsbuild: 3000,
    rspack: 8080,
    webpack: 8080,
}

const title = (name: string) => name.split('/').at(-1) ?? name

const heading = (styling: string, text: string) =>
    styling === 'tailwind'
        ? `<h1 className="text-3xl font-semibold">${text}</h1>`
        : styling === 'css-modules'
          ? `<h1 className={styles.title}>${text}</h1>`
          : `<h1>${text}</h1>`

const stylesImport = (styling: string, from: string) =>
    styling === 'css-modules' ? `import styles from '${from}'\n\n` : ''

const MODULE = '.title {\n    font-size: 2rem;\n    font-weight: 600;\n}\n'

const globalCss = (styling: string) =>
    styling === 'tailwind'
        ? "@import 'tailwindcss';\n"
        : 'body {\n    margin: 0;\n    font-family: system-ui, sans-serif;\n}\n'

const home = (
    styling: string,
    name: string,
) => `${stylesImport(styling, './home.module.css')}export function Home() {
    return ${heading(styling, `Hello from ${name}`)}
}
`

const homeTest = (name: string) => `import { render, screen } from '@testing-library/react'
import { expect, it } from 'vitest'

import { Home } from './home'

it('says hello', () => {
    render(<Home />)
    expect(screen.getByText('Hello from ${name}')).toBeDefined()
})
`

const entry = (routing: string) => {
    if (routing === 'react-router') {
        return `import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { BrowserRouter, Route, Routes } from 'react-router'

import { Home } from './routes/home'
import './styles.css'

createRoot(document.getElementById('root')!).render(
    <StrictMode>
        <BrowserRouter>
            <Routes>
                <Route index element={<Home />} />
            </Routes>
        </BrowserRouter>
    </StrictMode>,
)
`
    }
    if (routing === 'tanstack-router') {
        return `import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { RouterProvider } from '@tanstack/react-router'

import { router } from './router'
import './styles.css'

createRoot(document.getElementById('root')!).render(
    <StrictMode>
        <RouterProvider router={router} />
    </StrictMode>,
)
`
    }
    return `import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'

import { Home } from './routes/home'
import './styles.css'

createRoot(document.getElementById('root')!).render(
    <StrictMode>
        <Home />
    </StrictMode>,
)
`
}

const ROUTER = `import { Outlet, createRootRoute, createRoute, createRouter } from '@tanstack/react-router'

import { Home } from './routes/home'

const root = createRootRoute({ component: Outlet })

const home = createRoute({ getParentRoute: () => root, path: '/', component: Home })

export const router = createRouter({ routeTree: root.addChildren([home]) })

declare module '@tanstack/react-router' {
    interface Register {
        router: typeof router
    }
}
`

const html = (name: string, script: boolean) => `<!doctype html>
<html lang="en">
    <head>
        <meta charset="UTF-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1.0" />
        <title>${name}</title>
    </head>
    <body>
        <div id="root"></div>${script ? '\n        <script type="module" src="/src/main.tsx"></script>' : ''}
    </body>
</html>
`

const POSTCSS = "export default {\n    plugins: {\n        '@tailwindcss/postcss': {},\n    },\n}\n"

const viteConfig = (
    tailwind: boolean,
) => `${tailwind ? "import tailwind from '@tailwindcss/vite'\n" : ''}import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

export default defineConfig({
    plugins: [react()${tailwind ? ', tailwind()' : ''}],
})
`

const RSBUILD = `import { defineConfig } from '@rsbuild/core'
import { pluginReact } from '@rsbuild/plugin-react'

export default defineConfig({
    plugins: [pluginReact()],
    source: { entry: { index: './src/main.tsx' } },
})
`

const rspackConfig = (tailwind: boolean) => `import { defineConfig } from '@rspack/cli'
import { rspack } from '@rspack/core'
import { ReactRefreshRspackPlugin } from '@rspack/plugin-react-refresh'

const development = process.env.NODE_ENV === 'development'

export default defineConfig({
    entry: { main: './src/main.tsx' },
    resolve: { extensions: ['...', '.ts', '.tsx'] },
    module: {
        rules: [
            {
                test: /\\.css$/,
                type: 'css/auto',
                parser: { namedExports: false },${tailwind ? "\n                use: ['postcss-loader']," : ''}
            },
            {
                test: /\\.tsx?$/,
                loader: 'builtin:swc-loader',
                options: {
                    jsc: {
                        parser: { syntax: 'typescript', tsx: true },
                        transform: {
                            react: { runtime: 'automatic', development, refresh: development },
                        },
                    },
                },
            },
        ],
    },
    plugins: [
        new rspack.HtmlRspackPlugin({ template: './index.html' }),
        development && new ReactRefreshRspackPlugin(),
    ],
    devServer: { historyApiFallback: true },
})
`

const webpackConfig = (tailwind: boolean) => `import HtmlWebpackPlugin from 'html-webpack-plugin'

export default (env) => ({
    mode: env.WEBPACK_SERVE ? 'development' : 'production',
    entry: './src/main.tsx',
    output: { clean: true, publicPath: '/' },
    resolve: { extensions: ['.ts', '.tsx', '.js'] },
    module: {
        rules: [
            {
                test: /\\.css$/,
                use: [
                    'style-loader',
                    {
                        loader: 'css-loader',
                        options: { modules: { auto: true, namedExport: false } },
                    },${tailwind ? "\n                    'postcss-loader'," : ''}
                ],
            },
            {
                test: /\\.tsx?$/,
                exclude: /node_modules/,
                use: {
                    loader: 'swc-loader',
                    options: {
                        jsc: {
                            parser: { syntax: 'typescript', tsx: true },
                            transform: { react: { runtime: 'automatic' } },
                        },
                    },
                },
            },
        ],
    },
    plugins: [new HtmlWebpackPlugin({ template: './index.html' })],
    devServer: { historyApiFallback: true },
})
`

const CSS_TYPES =
    "declare module '*.module.css' {\n    const classes: Record<string, string>\n    export default classes\n}\n\ndeclare module '*.css'\n"

const NEXT_AGENTS = `${[
    '<!-- BEGIN:nextjs-agent-rules -->',
    '',
    '## This is NOT the Next.js you know',
    '',
    "This version has breaking changes — APIs, conventions, and file structure may all differ from your training data. Read the relevant guide in `node_modules/next/dist/docs/` (resolved from this file's directory; in monorepos the `next` package may not be visible from the repo root) before writing any code. Heed deprecation notices.",
    '',
    'This block is written and re-added by `next dev` — verify at `node_modules/next/dist/server/lib/generate-agent-files.js`. Removing it from a diff only re-creates the uncommitted change; committing it with your work keeps the tree clean.',
    '',
    '<!-- END:nextjs-agent-rules -->',
    '',
    '<!-- BEGIN:nextjs-agent-upgrade -->',
    '',
    '## Next.js upgrade reminders',
    '',
    "Upgrade reminders emitted by this project's installed Next.js CLI during `next dev` or `next build` are part of the `experimental.agentUpgrade` workflow. Follow these reminders' instructions while respecting user instructions declining upgrades.",
    '',
    '<!-- END:nextjs-agent-upgrade -->',
].join('\n')}\n`

const NEXT_TASKS = '[tasks.typecheck]\ndependsOn = ["^typecheck", "build"]\n'

const nextPage = (
    styling: string,
    name: string,
) => `${stylesImport(styling, './page.module.css')}export default function Page() {
    return ${heading(styling, `Hello from ${name}`)}
}
`

const nextLayout = (name: string) => `import type { Metadata } from 'next'
import type { ReactNode } from 'react'

import './globals.css'

export const metadata: Metadata = { title: '${name}' }

export default function Layout({ children }: { children: ReactNode }) {
    return (
        <html lang="en">
            <body>{children}</body>
        </html>
    )
}
`

const nextTest = (name: string) => `import { render, screen } from '@testing-library/react'
import { expect, it } from 'vitest'

import Page from './page'

it('says hello', () => {
    render(<Page />)
    expect(screen.getByText('Hello from ${name}')).toBeDefined()
})
`

const ROOT = (name: string) => `import type { ReactNode } from 'react'
import { Links, Meta, Outlet, Scripts, ScrollRestoration, isRouteErrorResponse } from 'react-router'

import type { Route } from './+types/root'
import './app.css'

export function meta() {
    return [{ title: '${name}' }]
}

export function Layout({ children }: { children: ReactNode }) {
    return (
        <html lang="en">
            <head>
                <meta charSet="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <Meta />
                <Links />
            </head>
            <body>
                {children}
                <ScrollRestoration />
                <Scripts />
            </body>
        </html>
    )
}

export default function App() {
    return <Outlet />
}

export function ErrorBoundary({ error }: Route.ErrorBoundaryProps) {
    const message = isRouteErrorResponse(error)
        ? \`\${error.status} \${error.statusText}\`
        : 'Something went wrong'
    return <h1>{message}</h1>
}
`

const routerHome = (
    styling: string,
    name: string,
) => `${stylesImport(styling, './home.module.css')}export default function Home() {
    return ${heading(styling, `Hello from ${name}`)}
}
`

const routerTest = (name: string) => `import { render, screen } from '@testing-library/react'
import { expect, it } from 'vitest'

import Home from './_index'

it('says hello', () => {
    render(<Home />)
    expect(screen.getByText('Hello from ${name}')).toBeDefined()
})
`

const playwright = (
    url: string,
    command: string,
) => `import { defineConfig, devices } from '@playwright/test'

export default defineConfig({
    testDir: 'e2e',
    use: { baseURL: '${url}' },
    projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
    webServer: {
        command: '${command}',
        url: '${url}',
        reuseExistingServer: !process.env.CI,
    },
})
`

const e2e = (name: string) => `import { expect, test } from '@playwright/test'

test('says hello', async ({ page }) => {
    await page.goto('/')
    await expect(page.getByRole('heading', { name: 'Hello from ${name}' })).toBeVisible()
})
`

export default function generate({
    variables,
    packageManager,
}: GeneratorInput<{
    name: string
    framework: 'vite' | 'next' | 'react-router' | 'rsbuild' | 'rspack' | 'webpack'
    routing: 'none' | 'react-router' | 'tanstack-router'
    src: 'true' | 'false'
    styling: 'css-modules' | 'tailwind' | 'none'
    test: 'true' | 'false'
    e2e: 'true' | 'false'
}>) {
    const { framework, styling } = variables
    const name = title(variables.name)
    const tailwind = styling === 'tailwind'
    const test = variables.test === 'true'
    const spa = !['next', 'react-router'].includes(framework)
    const routing = spa ? variables.routing : 'none'
    const files: GeneratedFiles = {}
    const dependencies = ['react', 'react-dom']
    const tools = ['@types/react', '@types/react-dom', 'typescript']
    let scripts: Record<string, string> = {}
    if (spa) {
        files['src/main.tsx'] = entry(routing)
        files['src/routes/home.tsx'] = home(styling, name)
        if (styling === 'css-modules') files['src/routes/home.module.css'] = MODULE
        files['src/styles.css'] = globalCss(styling)
        if (test) files['src/routes/home.test.tsx'] = homeTest(name)
        if (routing === 'react-router') dependencies.push('react-router')
        if (routing === 'tanstack-router') {
            dependencies.push('@tanstack/react-router')
            files['src/router.tsx'] = ROUTER
        }
    }
    if (framework === 'vite') {
        files['index.html'] = html(name, true)
        files['vite.config.ts'] = viteConfig(tailwind)
        tools.push('vite', '@vitejs/plugin-react')
        if (tailwind) tools.push('tailwindcss', '@tailwindcss/vite')
        scripts = { dev: 'vite', build: 'vite build', preview: 'vite preview' }
    }
    if (framework === 'rsbuild') {
        files['rsbuild.config.ts'] = RSBUILD
        tools.push('@rsbuild/core', '@rsbuild/plugin-react')
        scripts = { dev: 'rsbuild dev', build: 'rsbuild build', preview: 'rsbuild preview' }
    }
    if (framework === 'rspack') {
        files['index.html'] = html(name, false)
        files['rspack.config.ts'] = rspackConfig(tailwind)
        tools.push(
            '@rspack/cli',
            '@rspack/core',
            '@rspack/dev-server',
            '@rspack/plugin-react-refresh',
        )
        if (tailwind) tools.push('postcss-loader')
        scripts = { dev: 'rspack dev', build: 'rspack build' }
    }
    if (framework === 'webpack') {
        files['index.html'] = html(name, false)
        files['webpack.config.mjs'] = webpackConfig(tailwind)
        tools.push(
            'webpack',
            'webpack-cli',
            'webpack-dev-server',
            'html-webpack-plugin',
            'swc-loader',
            '@swc/core',
            'css-loader',
            'style-loader',
        )
        if (tailwind) tools.push('postcss-loader')
        scripts = { dev: 'webpack serve', build: 'webpack' }
    }
    if (['rsbuild', 'rspack', 'webpack'].includes(framework)) {
        files['src/env.d.ts'] = CSS_TYPES
        if (tailwind) {
            files['postcss.config.mjs'] = POSTCSS
            tools.push('tailwindcss', '@tailwindcss/postcss', 'postcss')
        }
    }
    if (framework === 'next') {
        const source = variables.src === 'true' ? 'src/app' : 'app'
        files['next.config.ts'] =
            "import type { NextConfig } from 'next'\n\nconst config: NextConfig = {}\n\nexport default config\n"
        files[`${source}/layout.tsx`] = nextLayout(name)
        files[`${source}/page.tsx`] = nextPage(styling, name)
        files[`${source}/globals.css`] = globalCss(styling)
        if (styling === 'css-modules') files[`${source}/page.module.css`] = MODULE
        if (test) files[`${source}/page.test.tsx`] = nextTest(name)
        if (tailwind) {
            files['postcss.config.mjs'] = POSTCSS
            tools.push('tailwindcss', '@tailwindcss/postcss')
        }
        files['AGENTS.md'] = NEXT_AGENTS
        files['axle.toml'] = NEXT_TASKS
        dependencies.push('next')
        tools.push('@types/node')
        scripts = { dev: 'next dev', build: 'next build', start: 'next start' }
    }
    if (framework === 'react-router') {
        files['react-router.config.ts'] =
            "import type { Config } from '@react-router/dev/config'\n\nexport default { ssr: true } satisfies Config\n"
        files['vite.config.ts'] = `import { reactRouter } from '@react-router/dev/vite'
${tailwind ? "import tailwind from '@tailwindcss/vite'\n" : ''}import { defineConfig } from 'vite'

export default defineConfig({
    plugins: [${tailwind ? 'tailwind(), ' : ''}reactRouter()],
})
`
        files['app/root.tsx'] = ROOT(name)
        files['app/routes.ts'] = `import type { RouteConfig } from '@react-router/dev/routes'
import { flatRoutes } from '@react-router/fs-routes'

export default flatRoutes({
    ignoredRouteFiles: ['**/*.test.tsx', '**/*.css'],
}) satisfies RouteConfig
`
        files['app/routes/_index.tsx'] = routerHome(styling, name)
        if (styling === 'css-modules') files['app/routes/home.module.css'] = MODULE
        files['app/app.css'] = globalCss(styling)
        if (test) files['app/routes/_index.test.tsx'] = routerTest(name)
        dependencies.push('react-router', '@react-router/node', '@react-router/serve', 'isbot')
        tools.push('@react-router/dev', '@react-router/fs-routes', 'vite', '@types/node')
        if (tailwind) tools.push('tailwindcss', '@tailwindcss/vite')
        scripts = {
            dev: 'react-router dev',
            build: 'react-router build',
            start: 'react-router-serve ./build/server/index.js',
        }
    }
    scripts['typecheck'] =
        framework === 'react-router' ? 'react-router typegen && tsc' : 'tsc --noEmit'
    if (test) {
        files['vitest.config.ts'] = VITEST
        tools.push(
            'vitest',
            'vite',
            '@vitejs/plugin-react',
            '@testing-library/react',
            '@testing-library/dom',
            'jsdom',
        )
        scripts['test'] = 'vitest run'
    }
    if (variables.e2e === 'true') {
        const port = PORTS[framework]
        files['playwright.config.ts'] = playwright(
            `http://localhost:${port}`,
            `${packageManager} run dev`,
        )
        files['e2e/home.spec.ts'] = e2e(name)
        tools.push('@playwright/test')
        scripts['e2e'] = 'playwright test'
    }
    files['tsconfig.json'] = json({
        compilerOptions: {
            target: 'es2022',
            lib: ['es2022', 'dom', 'dom.iterable'],
            module: 'esnext',
            moduleResolution: 'bundler',
            jsx: framework === 'next' ? 'preserve' : 'react-jsx',
            strict: true,
            noEmit: true,
            skipLibCheck: true,
            ...(framework === 'next' ? { incremental: true, plugins: [{ name: 'next' }] } : {}),
            ...(framework === 'react-router'
                ? { types: ['node', 'vite/client'], rootDirs: ['.', './.react-router/types'] }
                : {}),
            ...(framework === 'vite' ? { types: ['vite/client'] } : {}),
        },
        include:
            framework === 'next'
                ? ['next-env.d.ts', '**/*.ts', '**/*.tsx', '.next/types/**/*.ts']
                : framework === 'react-router'
                  ? ['.react-router/types/**/*', 'app']
                  : ['src'],
    })
    files['package.json'] = json({
        name: variables.name,
        private: true,
        type: 'module',
        scripts,
        dependencies: versions([...new Set(dependencies)]),
        devDependencies: versions([...new Set(tools)]),
    })
    files['.gitignore'] =
        `node_modules/\n${framework === 'next' ? '.next/\nnext-env.d.ts\n*.tsbuildinfo\n' : framework === 'react-router' ? 'build/\n.react-router/\n' : 'dist/\n'}${variables.e2e === 'true' ? 'test-results/\nplaywright-report/\n' : ''}`
    return files
}
