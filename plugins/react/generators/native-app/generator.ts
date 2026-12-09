import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

import { expo, json } from '../versions.ts'

const LAYOUT = `import { Stack } from 'expo-router'
import { StatusBar } from 'expo-status-bar'

export default function Layout() {
    return (
        <>
            <Stack>
                <Stack.Screen name="index" options={{ title: 'Home' }} />
            </Stack>
            <StatusBar style="auto" />
        </>
    )
}
`

const screen = (name: string) => `import { StyleSheet, Text, View } from 'react-native'

export default function Home() {
    return (
        <View style={styles.page}>
            <Text style={styles.title}>Hello from ${name}</Text>
        </View>
    )
}

const styles = StyleSheet.create({
    page: { flex: 1, alignItems: 'center', justifyContent: 'center' },
    title: { fontSize: 24, fontWeight: '600' },
})
`

const test = (name: string) => `import { render, screen } from '@testing-library/react-native'

import Home from '../app/index'

it('says hello', async () => {
    await render(<Home />)
    expect(screen.getByText('Hello from ${name}')).toBeTruthy()
})
`

export default function generate({
    variables,
}: GeneratorInput<{ name: string; test: 'true' | 'false' }>) {
    const name = variables.name.split('/').at(-1) ?? variables.name
    const tested = variables.test === 'true'
    const tools = ['@babel/core', '@types/react', 'typescript']
    const scripts: Record<string, string> = {
        dev: 'expo start',
        android: 'expo start --android',
        ios: 'expo start --ios',
        web: 'expo start --web',
        typecheck: 'tsc --noEmit',
    }
    const files: GeneratedFiles = {
        'app/_layout.tsx': LAYOUT,
        'app/index.tsx': screen(name),
        'app.json': json({
            expo: { name, slug: name, scheme: name, plugins: ['expo-router'] },
        }),
        'tsconfig.json': json({
            extends: 'expo/tsconfig.base',
            compilerOptions: tested ? { strict: true, types: ['jest'] } : { strict: true },
            include: ['**/*.ts', '**/*.tsx'],
        }),
        '.gitignore': 'node_modules/\n.expo/\ndist/\nexpo-env.d.ts\n',
    }
    if (tested) {
        files['__tests__/index.test.tsx'] = test(name)
        tools.push('jest', 'jest-expo', '@testing-library/react-native', '@types/jest')
        scripts['test'] = 'jest'
    }
    files['package.json'] = json({
        name: variables.name,
        private: true,
        main: 'expo-router/entry',
        scripts,
        dependencies: expo([
            'expo',
            'expo-router',
            'expo-status-bar',
            'react',
            'react-dom',
            'react-native',
            'react-native-safe-area-context',
            'react-native-screens',
            'react-native-web',
        ]),
        devDependencies: expo(tools),
        ...(tested ? { jest: { preset: 'jest-expo' } } : {}),
    })
    return files
}
