import { existsSync, readFileSync } from 'node:fs'
import { join, posix } from 'node:path'

import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

const component = (name: string) =>
    name
        .split(/[^A-Za-z0-9]+/u)
        .filter(Boolean)
        .map((word) => word[0]?.toUpperCase() + word.slice(1))
        .join('') || 'Route'

const segments = (name: string) =>
    name
        .split(/[/.]/u)
        .filter((segment) => segment && !segment.startsWith('_'))
        .map((segment) => {
            if (segment === '$') return '*'
            if (segment.startsWith('$')) return `:${segment.slice(1)}`
            return segment
        })

const listed = (source: string, name: string, module: string) => {
    const last = name.slice(name.lastIndexOf('/') + 1)
    const isIndex = last === '_index' || last === 'index' || last.endsWith('._index')
    const path = segments(isIndex ? name.replace(/\.?_?index$/u, '') : name).join('/')
    const call = isIndex && !path ? `index('${module}')` : `route('${path}', '${module}')`
    const helper = call.slice(0, call.indexOf('('))
    let updated = source.replace(
        /import\s*\{([^}]*)\}\s*from\s*(['"])@react-router\/dev\/routes\2/u,
        (whole, names: string) =>
            new RegExp(`\\b${helper}\\b`, 'u').test(names)
                ? whole
                : whole.replace(names, `${names.trimEnd().replace(/,$/u, '')}, ${helper} `),
    )
    const end = updated.search(/\]\s*satisfies\s+RouteConfig/u)
    const close = end === -1 ? updated.lastIndexOf(']') : end
    if (close === -1) return undefined
    const before = updated.slice(0, close).trimEnd()
    const separator = before.endsWith('[') || before.endsWith(',') ? '' : ','
    updated = `${before}${separator} ${call}${updated.slice(close)}`
    return updated
}

export default function generate({
    variables,
    projects,
    root,
}: GeneratorInput<{ app: string; name: string; data: string; directory: string }>) {
    const { name, directory } = variables
    const file = name.slice(name.lastIndexOf('/') + 1)
    const data = new Set(variables.data.split(',').map((part) => part.trim()))
    const loader = data.has('loader')
    const action = data.has('action')
    const parts = [
        `import type { Route } from './+types/${file}'`,
        `export function meta({}: Route.MetaArgs) {\n    return [{ title: '${component(file)}' }]\n}`,
    ]
    if (loader) {
        parts.push(
            `export async function loader({ params }: Route.LoaderArgs) {\n    return { params }\n}`,
        )
    }
    if (action) {
        parts.push(
            `export async function action({ request }: Route.ActionArgs) {\n    const form = await request.formData()\n    return { received: Object.fromEntries(form) }\n}`,
        )
    }
    const props = loader ? '{ loaderData }: Route.ComponentProps' : ''
    const body = loader
        ? `    return <pre>{JSON.stringify(loaderData, null, 2)}</pre>`
        : `    return <h1>${component(file)}</h1>`
    parts.push(`export default function ${component(file)}(${props}) {\n${body}\n}`)
    const files: GeneratedFiles = {
        [`${directory}/${name}.tsx`]: `${parts.join('\n\n')}\n`,
    }
    const app = projects.find((project) => project.name === variables.app)
    const routes = posix.join(posix.dirname(directory), 'routes.ts')
    const config = app && join(root, app.path, routes)
    if (config && existsSync(config)) {
        const source = readFileSync(config, 'utf8')
        const module = posix.relative(posix.dirname(directory), `${directory}/${name}.tsx`)
        if (!source.includes('flatRoutes') && !source.includes(`'${module}'`)) {
            const updated = listed(source, name, module)
            if (updated) files[routes] = { update: updated }
        }
    }
    return files
}
