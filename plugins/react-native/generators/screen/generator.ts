import type { GeneratorInput } from '@axle-rs/plugin/generators'

import { inside } from '../folders.ts'

export default function generate({
    variables,
    projects,
    root,
}: GeneratorInput<{ app: string; route: string; directory: 'app' | 'src/app' }>) {
    const { route } = variables
    const folder = inside(root, projects, variables.app, variables.directory, 'app')
    const params = [...route.matchAll(/\[([A-Za-z0-9_]+)\]/gu)].map(([, name]) => name)
    const segment = (route.split('/').at(-1) ?? route).replaceAll(
        /[^A-Za-z0-9]+(.)?/gu,
        (_: string, next: string | undefined) => (next ?? '').toUpperCase(),
    )
    const type = `${segment.charAt(0).toUpperCase()}${segment.slice(1) || 'Index'}Screen`
    const imports = params.length > 0 ? "import { useLocalSearchParams } from 'expo-router'\n" : ''
    const read =
        params.length > 0
            ? `    const { ${params.join(', ')} } = useLocalSearchParams<{ ${params.map((name) => `${name}: string`).join('; ')} }>()\n`
            : ''
    const title =
        params.length > 0
            ? `{\`/${route.replaceAll(/\[([A-Za-z0-9_]+)\]/gu, '${$1}')}\`}`
            : `/${route}`
    return {
        [`${folder}/${route}.tsx`]: `${imports}import { StyleSheet, Text, View } from 'react-native'

export default function ${type}() {
${read}    return (
        <View style={styles.page}>
            <Text style={styles.title}>${title}</Text>
        </View>
    )
}

const styles = StyleSheet.create({
    page: { flex: 1, alignItems: 'center', justifyContent: 'center' },
    title: { fontSize: 20, fontWeight: '600' },
})
`,
    }
}
