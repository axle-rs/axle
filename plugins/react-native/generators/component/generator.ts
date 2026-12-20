import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { inside, JEST } from '../folders.ts'

export default function generate({
    variables,
    projects,
    root,
}: GeneratorInput<{ name: string; package: string; test: 'true' | 'false'; directory: string }>) {
    const { name } = variables
    const folder = inside(root, projects, variables.package, variables.directory, 'components')
    const files: GeneratedFiles = {
        [`${folder}/${name}.tsx`]: `import { StyleSheet, Text, View } from 'react-native'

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
        files[`${folder}/${name}.test.tsx`] = `import { expect, it } from '@jest/globals'
import { render, screen } from '@testing-library/react-native'

import { ${name} } from './${name}'

it('shows its title', async () => {
    await render(<${name} title="Hello" />)
    expect(screen.getByText('Hello')).toBeTruthy()
})
`
        const used = new Set(
            projects.find((project) => project.name === variables.package)?.dependencies ?? [],
        )
        const missing = Object.entries(JEST).filter(([tool]) => !used.has(tool))
        if (missing.length > 0) {
            files['package.json'] = {
                json: {
                    ...(used.has('jest')
                        ? {}
                        : {
                              scripts: { test: 'jest' },
                              jest: {
                                  preset: 'jest-expo',
                                  testPathIgnorePatterns: ['/node_modules/', '/e2e/'],
                              },
                          }),
                    devDependencies: Object.fromEntries(missing),
                },
            }
        }
    }
    return files
}
