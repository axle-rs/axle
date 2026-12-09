import type { APIRoute } from 'astro'
import { type CollectionEntry, getCollection } from 'astro:content'

import { markdownPath, SITE } from '../markdown.ts'

type Page = CollectionEntry<'docs'>

const SECTIONS: [string, string][] = [
    ['getting-started', 'Getting started'],
    ['core-concepts', 'Core concepts'],
    ['crafting-your-repository', 'Crafting your repository'],
    ['official-plugins', 'Official plugins'],
    ['extending-axle', 'Extending Axle'],
    ['reference', 'Reference'],
    ['messages', 'Messages'],
]

const section = (id: string) => {
    const parts = id.split('/')
    return parts.length > 2 ? (parts[1] ?? '') : ''
}

const link = (page: Page) => {
    const about = page.data.description ? `: ${page.data.description}` : ''
    return `- [${page.data.title}](${SITE}${markdownPath(page.id)})${about}`
}

const ordered = (pages: Page[]) =>
    pages.toSorted(
        (a, b) =>
            (a.data.sidebar.order ?? Infinity) - (b.data.sidebar.order ?? Infinity) ||
            a.data.title.localeCompare(b.data.title),
    )

export const GET: APIRoute = async () => {
    const pages = await getCollection('docs', (entry) => entry.id.startsWith('docs'))
    const known = new Set(SECTIONS.map(([folder]) => folder))
    const others = [...new Set(pages.map((page) => section(page.id)))]
        .filter((folder) => folder && !known.has(folder))
        .toSorted()
        .map((folder): [string, string] => [folder, folder])
    const top = pages.filter((page) => section(page.id) === '')
    const lines = [
        '# Axle documentation',
        '',
        "Every page of Axle's documentation, each as Markdown: add `.md` to a page's address, without the last `/`, to read it that way. `axle docs <search>` finds the pages about something from the command line.",
        '',
        ...top.filter((page) => page.id === 'docs').map(link),
        ...ordered(top.filter((page) => page.id !== 'docs')).map(link),
    ]
    for (const [folder, label] of [...SECTIONS, ...others]) {
        const found = pages.filter((page) => section(page.id) === folder)
        if (found.length === 0) continue
        lines.push('', `## ${label}`, '', ...ordered(found).map(link))
    }
    return new Response(`${lines.join('\n')}\n`, {
        headers: { 'Content-Type': 'text/markdown; charset=utf-8' },
    })
}
