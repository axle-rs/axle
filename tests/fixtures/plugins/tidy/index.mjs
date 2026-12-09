import { existsSync } from 'node:fs'
import { join } from 'node:path'

import { serve } from '../serve.mjs'

serve({
    initialize: () => ({ protocol: 1, capabilities: ['sync', 'check'], watch: [] }),
    sync: ({ projects }, _, settings) => ({
        files: [
            {
                path: settings.path ?? 'PROJECTS.md',
                contents: projects
                    .map(({ name, folder, kind, tags }) => [name, folder, kind, ...tags].join(' '))
                    .join('\n')
                    .concat('\n'),
            },
        ],
    }),
    check: ({ projects }, root, settings) => ({
        violations: projects
            .filter(({ folder }) => !existsSync(join(root, folder, 'README.md')))
            .map(({ name, folder }) => ({
                rule: 'readme',
                message: 'has no README.md',
                project: settings.project ?? name,
                file: `${folder}/README.md`,
                severity: settings.severity ?? 'error',
            }))
            .concat(
                settings.line
                    ? [{ rule: 'line', message: 'is too long', file: 'axle.toml', line: 1 }]
                    : [],
            ),
    }),
})
