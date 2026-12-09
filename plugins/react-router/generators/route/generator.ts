import type { GeneratorInput } from '@axle-rs/plugin/generators'
const component = (name: string) =>
    name
        .split(/[^A-Za-z0-9]+/u)
        .filter(Boolean)
        .map((word) => word[0]?.toUpperCase() + word.slice(1))
        .join('') || 'Route'

export default function generate({
    variables,
}: GeneratorInput<{ app: string; name: string; data: string; directory: string }>) {
    const { name } = variables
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
    return { [`${name}.tsx`]: `${parts.join('\n\n')}\n` }
}
