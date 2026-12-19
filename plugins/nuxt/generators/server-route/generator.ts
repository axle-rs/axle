import type { GeneratorInput } from '@axle-rs/plugin/generators'
export default function generate({
    variables,
}: GeneratorInput<{
    app: string
    route: string
    method: 'any' | 'get' | 'post' | 'put' | 'patch' | 'delete'
    directory: string
}>) {
    const { method } = variables
    const route = /^(api|routes)\//u.test(variables.route)
        ? variables.route
        : `api/${variables.route}`
    const suffix = method === 'any' ? '' : `.${method}`
    const params = [...route.matchAll(/\[([A-Za-z0-9_]+)\]/gu)].map(([, name]) => name)
    const reads = method === 'post' || method === 'put' || method === 'patch'
    const lines = [
        ...params.map((name) => `    const ${name} = getRouterParam(event, '${name}')`),
        ...(reads ? ['    const body = await readBody(event)'] : []),
    ]
    const answer = [...params, ...(reads ? ['body'] : [])]
    const handler = lines.length > 0 ? '(event)' : '()'
    return {
        [`${route}${suffix}.ts`]: `export default defineEventHandler(${reads ? 'async ' : ''}${handler} => {
${lines.length > 0 ? `${lines.join('\n')}\n` : ''}    return { ${answer.length > 0 ? answer.join(', ') : "message: 'Hello'"} }
})
`,
    }
}
