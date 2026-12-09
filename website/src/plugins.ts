import { getCollection } from 'astro:content'

import community from '../../plugins/community/plugins.json'

interface ShownPlugin {
    name: string
    title: string
    description: string
    link: string
    generators: string[]
}

export type PluginKind = 'official' | 'community'

interface Listed {
    name: string
    description: string
    source: string
    repository?: string
    generators?: string[]
}

const OFFICIAL = 'docs/official-plugins/'

const where = (plugin: Listed) =>
    plugin.repository ??
    (plugin.source.startsWith('npm:')
        ? `https://www.npmjs.com/package/${plugin.source.slice('npm:'.length)}`
        : plugin.source)

export async function plugins(kind: PluginKind): Promise<ShownPlugin[]> {
    if (kind === 'community') {
        return (community.plugins as Listed[])
            .map((plugin) => ({
                name: plugin.name,
                title: plugin.name,
                description: plugin.description,
                link: where(plugin),
                generators: (plugin.generators ?? []).map(
                    (generator) => plugin.name + ':' + generator,
                ),
            }))
            .toSorted((a, b) => a.name.localeCompare(b.name))
    }
    const pages = await getCollection('docs', (entry) => entry.id.startsWith(OFFICIAL))
    return pages
        .map((page) => ({
            name: page.id.slice(OFFICIAL.length),
            title: page.data.title,
            description: page.data.description ?? '',
            link: `/${page.id}/`,
            generators: [],
        }))
        .toSorted((a, b) => a.title.localeCompare(b.title, 'en', { sensitivity: 'base' }))
}

export async function pluginsMarkdown(kind: PluginKind): Promise<string> {
    const shown = await plugins(kind)
    if (shown.length === 0)
        return 'No community plugins are listed yet. Add yours as described below.'
    return shown
        .map(
            (plugin) =>
                `- [${plugin.title}](${plugin.link}) (\`${plugin.name}\`): ${plugin.description}${
                    plugin.generators.length > 0
                        ? ` Generators: ${plugin.generators.map((name) => `\`${name}\``).join(', ')}.`
                        : ''
                }`,
        )
        .join('\n')
}
