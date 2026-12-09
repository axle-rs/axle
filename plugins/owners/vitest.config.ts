import { fileURLToPath } from 'node:url'

import { defineConfig } from 'vitest/config'

const kit = (file: string) =>
    fileURLToPath(new URL(`../../npm/plugin/src/${file}`, import.meta.url))

export default defineConfig({
    resolve: {
        alias: {
            '@axle-rs/plugin/testing': kit('testing.ts'),
            '@axle-rs/plugin': kit('index.ts'),
        },
    },
})
