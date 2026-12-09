import { definePlugin } from '../../../../npm/plugin/src/index.ts'

await definePlugin({
    migrate: ({ python, ...rest }) =>
        python === undefined
            ? { settings: rest, changes: [] }
            : { settings: { ...rest, version: python }, changes: ['python is now version'] },
}).serve()
