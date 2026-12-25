import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

export const THIRD_PARTY = 'THIRD-PARTY-LICENSES.md'

const root = new URL('..', import.meta.url)
const read = (name: string) => readFileSync(new URL(name, root), 'utf8').trim()

export const combinedLicense = (mit: string, apache: string) =>
    [
        'Axle is licensed under either of the MIT License or the Apache License, Version 2.0, at your option.',
        '## MIT License',
        mit,
        '## Apache License, Version 2.0',
        apache,
    ].join('\n\n') + '\n'

export const license = () => combinedLicense(read('LICENSE-MIT'), read('LICENSE-APACHE'))

if (import.meta.main) {
    writeFileSync(join(process.argv[2] ?? '.', 'LICENSE.md'), license())
}
