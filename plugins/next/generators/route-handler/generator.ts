import type { GeneratorInput } from '@axle-rs/plugin/generators'
export default function generate({
    variables,
}: GeneratorInput<{ app: string; route: string; methods: string; directory: 'app' | 'src/app' }>) {
    const methods = variables.methods
        .split(',')
        .map((part) => part.trim())
        .filter(Boolean)
    const params = [...variables.route.matchAll(/\[(\.\.\.)?([A-Za-z0-9_]+)\]/gu)].map(
        ([, rest, name]) => [name, rest],
    )
    const context =
        params.length > 0
            ? `, { params }: { params: Promise<{ ${params.map(([name, rest]) => `${name}: ${rest ? 'string[]' : 'string'}`).join('; ')} }> }`
            : ''
    const handler = (method: string) => {
        const reads = method !== 'GET' && method !== 'DELETE'
        const lines = []
        if (context)
            lines.push(`    const { ${params.map(([name]) => name).join(', ')} } = await params`)
        if (reads) lines.push('    const body: unknown = await request.json()')
        const fields = [
            `method: '${method}'`,
            ...params.map(([name]) => name),
            ...(reads ? ['body'] : []),
        ]
        lines.push(`    return Response.json({ ${fields.join(', ')} })`)
        const request = reads ? 'request: Request' : '_request: Request'
        const signature = context || reads ? `${request}${context}` : ''
        return `export async function ${method}(${signature}) {\n${lines.join('\n')}\n}\n`
    }
    return { 'route.ts': methods.map(handler).join('\n') }
}
