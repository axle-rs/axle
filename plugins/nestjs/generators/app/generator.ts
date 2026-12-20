import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'
const VERSIONS = {
    '@nestjs/cli': '12.0.15',
    '@nestjs/common': '12.6.3',
    '@nestjs/core': '12.6.3',
    '@nestjs/platform-express': '12.6.3',
    '@nestjs/schematics': '12.0.17',
    '@nestjs/testing': '12.6.3',
    '@types/express': '5.0.6',
    '@types/jest': '30.0.0',
    '@types/node': '26.6.11',
    jest: '30.5.2',
    'reflect-metadata': '0.2.2',
    rxjs: '7.8.2',
    'ts-jest': '29.4.15',
    typescript: '6.0.3',
}

const versions = (names: string[]) =>
    Object.fromEntries(
        names.toSorted().map((name) => [name, `^${VERSIONS[name as keyof typeof VERSIONS]}`]),
    )

const json = (value: unknown) => ({ json: value })

const main = (port: number) => `import { NestFactory } from '@nestjs/core'

import { AppModule } from './app.module'

async function start() {
    const app = await NestFactory.create(AppModule)
    await app.listen(process.env.PORT ?? ${port})
}

void start()
`

const MODULE = `import { Module } from '@nestjs/common'

import { AppController } from './app.controller'
import { AppService } from './app.service'

@Module({
    controllers: [AppController],
    providers: [AppService],
})
export class AppModule {}
`

const CONTROLLER = `import { Controller, Get } from '@nestjs/common'

import { AppService } from './app.service'

@Controller()
export class AppController {
    constructor(private readonly service: AppService) {}

    @Get()
    hello(): string {
        return this.service.hello()
    }
}
`

const service = (name: string) => `import { Injectable } from '@nestjs/common'

@Injectable()
export class AppService {
    hello(): string {
        return 'Hello from ${name}'
    }
}
`

const test = (name: string) => `import { Test } from '@nestjs/testing'

import { AppController } from './app.controller'
import { AppService } from './app.service'

describe('AppController', () => {
    it('says hello', async () => {
        const module = await Test.createTestingModule({
            controllers: [AppController],
            providers: [AppService],
        }).compile()
        expect(module.get(AppController).hello()).toBe('Hello from ${name}')
    })
})
`

export default function generate({
    variables,
    projects,
    root,
}: GeneratorInput<{ name: string; test: 'true' | 'false' }>) {
    const used = new Set(
        projects.flatMap((project) => {
            const entry = join(root, project.path, 'src/main.ts')
            if (!project.dependencies.includes('@nestjs/core') || !existsSync(entry)) return []
            const port = /listen\([^)]*?(\d+)\s*\)/u.exec(readFileSync(entry, 'utf8'))?.[1]
            return port ? [Number(port)] : []
        }),
    )
    let port = 3000
    while (used.has(port)) port += 1
    const name = variables.name.split('/').at(-1) ?? variables.name
    const tested = variables.test === 'true'
    const tools = [
        '@nestjs/cli',
        '@nestjs/schematics',
        '@types/express',
        '@types/node',
        'typescript',
    ]
    const scripts: Record<string, string> = {
        build: 'nest build',
        dev: 'nest start --watch',
        start: 'node dist/main',
        typecheck: 'tsc --noEmit',
    }
    const files: GeneratedFiles = {
        'src/main.ts': main(port),
        'src/app.module.ts': MODULE,
        'src/app.controller.ts': CONTROLLER,
        'src/app.service.ts': service(name),
        'nest-cli.json': json({
            $schema: 'https://json.schemastore.org/nest-cli',
            sourceRoot: 'src',
        }),
        'tsconfig.json': json({
            compilerOptions: {
                target: 'es2023',
                module: 'nodenext',
                outDir: 'dist',
                rootDir: '.',
                strict: true,
                experimentalDecorators: true,
                emitDecoratorMetadata: true,
                skipLibCheck: true,
                ...(tested ? { types: ['node', 'jest'] } : { types: ['node'] }),
            },
            include: ['src'],
        }),
        'tsconfig.build.json': json({
            extends: './tsconfig.json',
            compilerOptions: { rootDir: './src' },
            exclude: ['src/**/*.test.ts'],
        }),
        '.gitignore': 'node_modules/\ndist/\n',
    }
    if (tested) {
        files['src/app.controller.test.ts'] = test(name)
        tools.push('jest', 'ts-jest', '@types/jest', '@nestjs/testing')
        scripts['test'] = 'node --experimental-vm-modules ./node_modules/jest/bin/jest.js'
    }
    files['package.json'] = json({
        name: variables.name,
        private: true,
        scripts,
        dependencies: versions([
            '@nestjs/common',
            '@nestjs/core',
            '@nestjs/platform-express',
            'reflect-metadata',
            'rxjs',
        ]),
        devDependencies: versions(tools),
        ...(tested
            ? {
                  jest: {
                      preset: 'ts-jest',
                      testEnvironment: 'node',
                      rootDir: 'src',
                      testRegex: '.*\\.test\\.ts$',
                  },
              }
            : {}),
    })
    return files
}
