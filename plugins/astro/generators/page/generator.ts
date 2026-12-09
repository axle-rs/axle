import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

const LAYOUT = `---
interface Props {
    title?: string
}

const { title = 'Astro' } = Astro.props
---

<!doctype html>
<html lang="en">
    <head>
        <meta charset="utf-8" />
        <meta name="viewport" content="width=device-width" />
        <title>{title}</title>
    </head>
    <body>
        <slot />
    </body>
</html>
`
const DYNAMIC = /^\[(?:\.{3})?([^\]]+)\]$/u

export default function generate({
    variables,
}: GeneratorInput<{
    site: string
    route: string
    wrapped: 'true' | 'false'
    layout: string
    directory: string
}>) {
    const { route } = variables
    const layout = variables.wrapped === 'true' ? variables.layout : ''
    const segments = route.split('/')
    const names = segments.flatMap((segment) => {
        const found = DYNAMIC.exec(segment)
        return found ? [found[1]] : []
    })
    const up = '../'.repeat(segments.length)
    const source = variables.directory.slice(0, Math.max(variables.directory.lastIndexOf('/'), 0))
    const lines = []
    if (layout !== '') lines.push(`import ${layout} from '${up}layouts/${layout}.astro'`)
    if (names.length > 0) {
        lines.push(
            `import type { GetStaticPaths } from 'astro'`,
            '',
            `export const getStaticPaths = (() => {\n    return [{ params: { ${names.map((name) => `${name}: 'first'`).join(', ')} } }]\n}) satisfies GetStaticPaths`,
            '',
            `const { ${names.join(', ')} } = Astro.params`,
        )
    }
    const title = names.length > 0 ? `{${names.join('}/{')}}` : `/${route === 'index' ? '' : route}`
    const heading = `<h1>${title}</h1>`
    const body = layout === '' ? heading : `<${layout}>\n    ${heading}\n</${layout}>`
    const matter = lines.length === 0 ? '' : `---\n${lines.join('\n')}\n---\n\n`
    const files: GeneratedFiles = {
        [`${variables.directory}/${route}.astro`]: `${matter}${body}\n`,
    }
    if (layout !== '') {
        files[`${source === '' ? '' : `${source}/`}layouts/${layout}.astro`] = { missing: LAYOUT }
    }
    return files
}
