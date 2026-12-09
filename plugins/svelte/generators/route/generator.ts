import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'
const HIDDEN = /^\(.*\)$/u

const path = (route: string) =>
    `/${route
        .split('/')
        .filter((segment) => !HIDDEN.test(segment))
        .join('/')}`

const page = (route: string, loaded: boolean) =>
    loaded
        ? `<script lang="ts">
    import type { PageProps } from './$types'

    let { data }: PageProps = $props()
</script>

<h1>${path(route)}</h1>

<pre>{JSON.stringify(data, null, 2)}</pre>
`
        : `<h1>${path(route)}</h1>\n`

const load = (type: 'PageLoad' | 'PageServerLoad') => `import type { ${type} } from './$types'

export const load: ${type} = async ({ params }) => {
    return { params }
}
`

const BESIDE = {
    layout: `<script lang="ts">
    import type { LayoutProps } from './$types'

    let { children }: LayoutProps = $props()
</script>

<section>
    {@render children()}
</section>
`,
    error: `<script lang="ts">
    import { page } from '$app/state'
</script>

<h1>{page.status}</h1>
<p>{page.error?.message}</p>
`,
}

export default function generate({
    variables,
}: GeneratorInput<{
    app: string
    route: string
    load: 'none' | 'universal' | 'server'
    files: string
    directory: string
}>) {
    const { route } = variables
    const loaded = variables.load !== 'none'
    const files: GeneratedFiles = { '+page.svelte': page(route, loaded) }
    if (variables.load === 'universal') files['+page.ts'] = load('PageLoad')
    if (variables.load === 'server') files['+page.server.ts'] = load('PageServerLoad')
    for (const name of variables.files.split(',').map((part) => part.trim())) {
        if (name in BESIDE) files[`+${name}.svelte`] = BESIDE[name as keyof typeof BESIDE]
    }
    return files
}
