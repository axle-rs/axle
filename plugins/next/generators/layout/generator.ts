import type { GeneratorInput } from '@axle-rs/plugin/generators'
export default function generate({
    variables,
}: GeneratorInput<{ app: string; route: string; directory: 'app' | 'src/app' }>) {
    const segment = variables.route.split('/').at(-1) ?? variables.route
    const name = segment.replaceAll(/[^A-Za-z0-9]+(.)?/gu, (_: string, next: string | undefined) =>
        (next ?? '').toUpperCase(),
    )
    const type = `${name.charAt(0).toUpperCase()}${name.slice(1)}Layout`
    return {
        'layout.tsx': `import type { ReactNode } from 'react'

export default function ${type}({ children }: { children: ReactNode }) {
    return <section>{children}</section>
}
`,
    }
}
