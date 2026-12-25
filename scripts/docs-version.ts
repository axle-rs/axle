import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'

const VERSION = String.raw`\d+\.\d+\.\d+`
const MENTIONS = [
    String.raw`@axle-rs/(?:axle|plugin(?:-[a-z-]+)?)@`,
    String.raw`@axle-rs%2f(?:axle|plugin(?:-[a-z-]+)?)/`,
    'axle-v',
    'axle-server:',
    '"axle": "',
    '"axle": { "version": "',
    'Version:         ',
].map((before) => new RegExp(`(${before.replaceAll('.', String.raw`\.`)})(${VERSION})`, 'g'))

const pages = (folder: string): string[] =>
    readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
        const path = join(folder, entry.name)
        if (entry.isDirectory()) return pages(path)
        return /\.mdx?$/.test(entry.name) ? [path] : []
    })

const docs = (root: string) => join(root, 'website', 'src', 'content', 'docs')

export const axleVersion = (root: string): string =>
    (
        JSON.parse(readFileSync(join(root, 'npm', 'axle', 'package.json'), 'utf8')) as {
            version: string
        }
    ).version

export const mentions = (root: string) =>
    pages(docs(root)).flatMap((path) => {
        const text = readFileSync(path, 'utf8')
        return MENTIONS.flatMap((pattern) =>
            [...text.matchAll(pattern)].map((match) => ({
                file: relative(root, path).replaceAll('\\', '/'),
                text: match[0],
                version: match[2] ?? '',
            })),
        )
    })

const setVersion = (root: string, version: string) => {
    for (const path of pages(docs(root))) {
        const before = readFileSync(path, 'utf8')
        let after = before
        for (const pattern of MENTIONS) after = after.replaceAll(pattern, `$1${version}`)
        if (after !== before) writeFileSync(path, after)
    }
}

if (import.meta.main) {
    const root = fileURLToPath(new URL('..', import.meta.url))
    const version = axleVersion(root)
    setVersion(root, version)
    console.log(`The website's examples now use Axle ${version}.`)
}
