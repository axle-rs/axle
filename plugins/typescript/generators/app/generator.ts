import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { json, tsconfig, versions } from '../versions.ts'

const NODE = `export function greeting(name: string): string {
    return \`Hello from \${name}\`
}

if (import.meta.main) console.log(greeting(process.argv[2] ?? 'Node.js'))
`

const NODE_TEST = `import { expect, it } from 'vitest'

import { greeting } from './main.ts'

it('says hello', () => {
    expect(greeting('Ada')).toBe('Hello from Ada')
})
`

const APP = `import express from 'express'

export const app = express()

app.get('/', (_request, response) => {
    response.json({ message: 'Hello' })
})
`

const SERVER = `import { app } from './app.ts'

const port = Number(process.env.PORT ?? 3000)

app.listen(port, () => {
    console.log(\`Listening on http://localhost:\${port}\`)
})
`

const EXPRESS_TEST = `import request from 'supertest'
import { expect, it } from 'vitest'

import { app } from './app.ts'

it('says hello', async () => {
    const response = await request(app).get('/')
    expect(response.body).toEqual({ message: 'Hello' })
})
`

export default function generate({
    variables,
}: GeneratorInput<{ name: string; framework: 'node' | 'express'; test: 'true' | 'false' }>) {
    const express = variables.framework === 'express'
    const test = variables.test === 'true'
    const entry = express ? 'src/server.ts' : 'src/main.ts'
    const files: GeneratedFiles = { 'tsconfig.json': tsconfig(['es2024'], false, ['node']) }
    const dependencies = express ? ['express'] : []
    const tools = ['@types/node', 'esbuild', 'tsx', 'typescript']
    if (express) {
        files['src/app.ts'] = APP
        files['src/server.ts'] = SERVER
        files['axle.toml'] = '[tasks.dev]\nready = { log = "Listening on" }\n'
        tools.push('@types/express')
    } else {
        files['src/main.ts'] = NODE
    }
    const scripts: Record<string, string> = {
        dev: `tsx watch ${entry}`,
        build: `esbuild ${entry} --bundle --platform=node --format=esm --packages=external --outfile=dist/main.js`,
        start: 'node dist/main.js',
        typecheck: 'tsc --noEmit',
    }
    if (test) {
        files[express ? 'src/app.test.ts' : 'src/main.test.ts'] = express ? EXPRESS_TEST : NODE_TEST
        tools.push('vitest')
        if (express) tools.push('supertest', '@types/supertest')
        scripts['test'] = 'vitest run'
    }
    files['package.json'] = json({
        name: variables.name,
        private: true,
        type: 'module',
        scripts,
        ...(dependencies.length > 0 ? { dependencies: versions(dependencies) } : {}),
        devDependencies: versions(tools),
    })
    files['.gitignore'] = 'node_modules/\ndist/\n'
    return files
}
