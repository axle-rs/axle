import type { GeneratorInput } from '@axle-rs/plugin/generators'
export default function generate({
    variables,
}: GeneratorInput<{ name: string; site: string; directory: string }>) {
    const { name } = variables
    const kebab = name.replaceAll(/([a-z0-9])([A-Z])/gu, '$1-$2').toLowerCase()
    return {
        [`${name}.astro`]: `---
interface Props {
    title: string
}

const { title } = Astro.props
---

<section class="${kebab}">
    <h2>{title}</h2>
    <slot />
</section>

<style>
    .${kebab} {
        display: block;
    }
</style>
`,
    }
}
