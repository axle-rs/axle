import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'
const pascal = (name: string) =>
    name
        .split('-')
        .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
        .join('')

const update = (type: string) => {
    const line = `    update(@Param('id', ParseIntPipe) id: number, @Body() body: Partial<${type}Item>): ${type}Item | undefined {`
    if (line.length <= 100) return line
    return `    update(
        @Param('id', ParseIntPipe) id: number,
        @Body() body: Partial<${type}Item>,
    ): ${type}Item | undefined {`
}

export default function generate({
    variables,
    projects,
}: GeneratorInput<{ name: string; app: string; test: 'true' | 'false'; directory: string }>) {
    const { name } = variables
    const type = pascal(name)
    const files: GeneratedFiles = {
        [`${name}.module.ts`]: `import { Module } from '@nestjs/common'

import { ${type}Controller } from './${name}.controller.js'
import { ${type}Service } from './${name}.service.js'

@Module({
    controllers: [${type}Controller],
    providers: [${type}Service],
})
export class ${type}Module {}
`,
        [`${name}.controller.ts`]: `import { Body, Controller, Delete, Get, Param, ParseIntPipe, Patch, Post } from '@nestjs/common'

import { type ${type}Item, ${type}Service } from './${name}.service.js'

@Controller('${name}')
export class ${type}Controller {
    constructor(private readonly service: ${type}Service) {}

    @Post()
    create(@Body() body: Omit<${type}Item, 'id'>): ${type}Item {
        return this.service.create(body)
    }

    @Get()
    findAll(): ${type}Item[] {
        return this.service.findAll()
    }

    @Get(':id')
    findOne(@Param('id', ParseIntPipe) id: number): ${type}Item | undefined {
        return this.service.findOne(id)
    }

    @Patch(':id')
${update(type)}
        return this.service.update(id, body)
    }

    @Delete(':id')
    remove(@Param('id', ParseIntPipe) id: number): void {
        this.service.remove(id)
    }
}
`,
        [`${name}.service.ts`]: `import { Injectable } from '@nestjs/common'

export interface ${type}Item {
    id: number
    name: string
}

@Injectable()
export class ${type}Service {
    private readonly items = new Map<number, ${type}Item>()
    private next = 1

    create(body: Omit<${type}Item, 'id'>): ${type}Item {
        const item = { ...body, id: this.next++ }
        this.items.set(item.id, item)
        return item
    }

    findAll(): ${type}Item[] {
        return [...this.items.values()]
    }

    findOne(id: number): ${type}Item | undefined {
        return this.items.get(id)
    }

    update(id: number, body: Partial<${type}Item>): ${type}Item | undefined {
        const item = this.items.get(id)
        if (!item) return undefined
        const updated = { ...item, ...body, id }
        this.items.set(id, updated)
        return updated
    }

    remove(id: number): void {
        this.items.delete(id)
    }
}
`,
    }
    if (variables.test === 'true') {
        const vitest = projects
            .find((project) => project.name === variables.app)
            ?.dependencies.includes('vitest')
        files[`${name}.service.${vitest ? 'spec' : 'test'}.ts`] =
            `import { ${type}Service } from './${name}.service.js'

describe('${type}Service', () => {
    it('finds what it created', () => {
        const service = new ${type}Service()
        const created = service.create({ name: 'first' })
        expect(service.findOne(created.id)).toEqual(created)
    })
})
`
    }
    return files
}
