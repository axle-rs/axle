import { existsSync, readFileSync } from 'node:fs'
import { join, posix } from 'node:path'

import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

export default function generate({
    variables,
    projects,
    root,
}: GeneratorInput<{
    app: string
    route: string
    fetch: 'true' | 'false'
    url: string
    directory: 'app/pages' | 'pages'
}>) {
    const { route, directory } = variables
    const script =
        variables.fetch === 'true'
            ? `const route = useRoute()\nconst { data } = await useFetch('${variables.url}')`
            : 'const route = useRoute()'
    const shown = variables.fetch === 'true' ? '\n    <pre>{{ data }}</pre>' : ''
    const files: GeneratedFiles = {
        [`${directory}/${route}.vue`]: `<script setup lang="ts">
${script}
</script>

<template>
    <h1>{{ route.path }}</h1>${shown}
</template>
`,
    }
    const app = projects.find((project) => project.name === variables.app)
    const shell = posix.join(posix.dirname(directory), 'app.vue')
    const found = app && join(root, app.path, shell)
    if (found && existsSync(found)) {
        const source = readFileSync(found, 'utf8')
        const welcome = /<NuxtWelcome\s*\/>/u
        if (!source.includes('<NuxtPage') && welcome.test(source)) {
            files[shell] = { update: source.replace(welcome, '<NuxtPage />') }
        }
    }
    return files
}
