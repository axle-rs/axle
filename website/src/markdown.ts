import { storesMarkdown } from './editors.ts'
import { type Action, command, MANAGERS } from './package-managers.ts'

export const SITE = 'https://axlers.dev'

const DOCS_LINK = /\]\(\/(docs(?:\/[\w.-]+)*?)\/?(#[\w-]*)?\)/g

const ATTRIBUTE = /(\w+)="([^"]*)"/g

const attributes = (tag: string) =>
    Object.fromEntries(
        [...tag.matchAll(ATTRIBUTE)].map(([, key = '', value = '']): [string, string] => [
            key,
            value,
        ]),
    )

const commands = (tag: string) => {
    const { action, name, args } = attributes(tag)
    const lines = MANAGERS.map(
        ([label, key]) => command(key, action as Action, name, args).padEnd(48) + `# ${label}`,
    )
    return ['```sh', ...lines, '```']
}

export function plain(body: string): string {
    const out: string[] = []
    let fence: string | undefined
    for (const line of body.split('\n')) {
        const opened = /^\s*(`{3,}|~{3,})/.exec(line)?.[1]
        if (fence) {
            if (opened && line.trim().startsWith(fence)) fence = undefined
            out.push(line)
            continue
        }
        if (opened) {
            fence = opened
            out.push(line)
            continue
        }
        if (/^\s*<EditorInstall\s*\/>\s*$/.test(line)) {
            out.push(...storesMarkdown())
            continue
        }
        if (/^import\s.+\sfrom\s/.test(line)) continue
        if (/^\s*<PackageManagerCommand\b/.test(line)) {
            out.push(...commands(line))
            continue
        }
        const tab = /^\s*<TabItem\s[^>]*label="([^"]+)"/.exec(line)
        if (tab) {
            out.push(`**${tab[1]}**`)
            continue
        }
        if (/^\s*<\/?(Tabs|TabItem)\b[^>]*>\s*$/.test(line)) continue
        out.push(
            line
                .replaceAll(
                    DOCS_LINK,
                    (_, path: string, fragment = '') => `](${SITE}/${path}.md${fragment})`,
                )
                .replaceAll('](/', `](${SITE}/`),
        )
    }
    return out
        .join('\n')
        .replaceAll(/\n{3,}/g, '\n\n')
        .trim()
}

export const markdownPath = (id: string) => `/${id}.md`
