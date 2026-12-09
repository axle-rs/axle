import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'
export default function generate({
    variables,
}: GeneratorInput<{ name: string; package: string; test: 'true' | 'false'; directory: string }>) {
    const { name } = variables
    const files: GeneratedFiles = {
        [`${name}.tsx`]: `import { StyleSheet, Text, View } from 'react-native'

export interface ${name}Props {
    title: string
}

export function ${name}({ title }: ${name}Props) {
    return (
        <View style={styles.root}>
            <Text style={styles.title}>{title}</Text>
        </View>
    )
}

const styles = StyleSheet.create({
    root: { padding: 16 },
    title: { fontSize: 16, fontWeight: '600' },
})
`,
    }
    if (variables.test === 'true') {
        files[`${name}.test.tsx`] = `import { render, screen } from '@testing-library/react-native'

import { ${name} } from './${name}'

it('shows its title', async () => {
    await render(<${name} title="Hello" />)
    expect(screen.getByText('Hello')).toBeTruthy()
})
`
    }
    return files
}
