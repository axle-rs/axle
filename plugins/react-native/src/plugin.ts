import { definePlugin, type TaskSettings } from '@axle-rs/plugin'
import { PACKAGE_FILES, packageJson, taskName, toolTask } from '@axle-rs/plugin/javascript'

const FIELDS = ['dependencies', 'devDependencies'] as const

const METRO: TaskSettings = { persistent: true, ready: { port: 8081 } }

const depends = (manifest: Record<string, unknown> | undefined, name: string) =>
    FIELDS.some((field) => {
        const found = manifest?.[field]
        return typeof found === 'object' && found !== null && Object.hasOwn(found, name)
    })

export default definePlugin({
    watch: ['**/app.json', '**/app.config.*', ...PACKAGE_FILES],
    tasks: (projects, { root, settings }) => {
        const dev = taskName(settings, 'dev', 'dev')
        const exported = taskName(settings, 'export', 'export')
        return projects.flatMap((project) => {
            const manifest = packageJson(root, project.folder)
            if (depends(manifest, 'expo')) {
                return [
                    ...toolTask(root, project, {
                        name: dev,
                        command: 'expo start',
                        settings: { ...METRO, passThroughEnv: ['EXPO_*'] },
                    }),
                    ...toolTask(root, project, {
                        name: exported,
                        command: 'expo export',
                        settings: { outputs: ['dist/**'] },
                    }),
                ]
            }
            if (depends(manifest, 'react-native')) {
                return toolTask(root, project, {
                    name: dev,
                    command: 'react-native start',
                    settings: METRO,
                })
            }
            return []
        })
    },
})
