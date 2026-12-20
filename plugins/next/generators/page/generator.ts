import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'
const DYNAMIC = /^\[{1,2}(?:\.{3})?([^\]]+)\]{1,2}$/u
const HIDDEN = /^(?:\(.*\)|@.*)$/u

const path = (route: string) =>
    `/${route
        .split('/')
        .filter((segment) => !HIDDEN.test(segment))
        .join('/')}`

const parameters = (route: string) =>
    route.split('/').flatMap((segment) => {
        const found = DYNAMIC.exec(segment)
        return found ? [found[1]] : []
    })

function page(route: string, client: boolean) {
    const names = parameters(route)
    const heading = names.length === 0 ? path(route) : `${path(route)}: {${names.join('}, {')}}`
    if (names.length === 0) {
        return `${client ? "'use client'\n\n" : ''}export default function Page() {
    return <h1>${heading}</h1>
}
`
    }
    const typed = `PageProps<'${path(route)}'>`
    const listed = names.join(', ')
    const shell = `export default function Page({ params }: ${typed}) {
    return (
        <Suspense fallback={<h1>${path(route)}</h1>}>
            <Heading params={params} />
        </Suspense>
    )
}
`
    if (client) {
        return `'use client'

import { Suspense, use } from 'react'

${shell}
function Heading({ params }: { params: ${typed}['params'] }) {
    const { ${listed} } = use(params)
    return <h1>${heading}</h1>
}
`
    }
    return `import { Suspense } from 'react'

${shell}
async function Heading({ params }: { params: ${typed}['params'] }) {
    const { ${listed} } = await params
    return <h1>${heading}</h1>
}
`
}

const BESIDE = {
    layout: `import type { ReactNode } from 'react'

export default function Layout({ children }: { children: ReactNode }) {
    return <section>{children}</section>
}
`,
    loading: `export default function Loading() {
    return <p>Loading…</p>
}
`,
    error: `'use client'

export default function ErrorPage({
    error,
    reset,
}: {
    error: Error & { digest?: string }
    reset: () => void
}) {
    return (
        <section>
            <h2>Something went wrong</h2>
            <p>{error.message}</p>
            <button type="button" onClick={reset}>
                Try again
            </button>
        </section>
    )
}
`,
    'not-found': `export default function NotFound() {
    return <h2>This page doesn&apos;t exist.</h2>
}
`,
}

export default function generate({
    variables,
}: GeneratorInput<{
    app: string
    route: string
    files: string
    client: 'true' | 'false'
    directory: 'app' | 'src/app'
}>) {
    const files: GeneratedFiles = { 'page.tsx': page(variables.route, variables.client === 'true') }
    for (const name of variables.files.split(',').map((part) => part.trim())) {
        if (name in BESIDE) files[`${name}.tsx`] = BESIDE[name as keyof typeof BESIDE]
    }
    return files
}
