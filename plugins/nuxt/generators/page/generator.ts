import type { GeneratorInput } from '@axle-rs/plugin/generators'
export default function generate({
    variables,
}: GeneratorInput<{
    app: string
    route: string
    fetch: 'true' | 'false'
    url: string
    directory: 'app/pages' | 'pages'
}>) {
    const { route } = variables
    const script =
        variables.fetch === 'true'
            ? `const route = useRoute()\nconst { data } = await useFetch('${variables.url}')`
            : 'const route = useRoute()'
    const shown = variables.fetch === 'true' ? '\n    <pre>{{ data }}</pre>' : ''
    return {
        [`${route}.vue`]: `<script setup lang="ts">
${script}
</script>

<template>
    <h1>{{ route.path }}</h1>${shown}
</template>
`,
    }
}
