#!/usr/bin/env node
import { readFileSync } from 'node:fs'

import { launch } from '@axle-rs/axle/bin/launch.js'

const manifest = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8')) as {
    version: string
}

const options = process.argv.slice(2)
const [first] = options

if (options.length === 1 && (first === '--version' || first === '-V')) {
    console.log(`create-axle ${manifest.version}`)
    process.exit(0)
}

launch('create-axle', ['create', ...options])
