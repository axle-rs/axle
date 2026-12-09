import type { APIRoute, GetStaticPaths } from 'astro'
import { type CollectionEntry, getCollection } from 'astro:content'

import { plain } from '../markdown.ts'
import { type PluginKind, pluginsMarkdown } from '../plugins.ts'

const PLUGIN_LIST = /^<PluginList kind="(official|community)" \/>$/gm

export const getStaticPaths = (async () =>
    (await getCollection('docs', (entry) => entry.id.startsWith('docs'))).map((entry) => ({
        params: { slug: entry.id },
        props: { entry },
    }))) satisfies GetStaticPaths

async function withPlugins(body: string): Promise<string> {
    const tags = [...body.matchAll(PLUGIN_LIST)]
    const lists = await Promise.all(tags.map(([, kind]) => pluginsMarkdown(kind as PluginKind)))
    let out = body
    for (const [index, [tag]] of tags.entries()) out = out.replace(tag, lists[index] ?? '')
    return out
}

export const GET: APIRoute<{ entry: CollectionEntry<'docs'> }> = async ({ props: { entry } }) => {
    const { title, description } = entry.data
    const body = plain(await withPlugins(entry.body ?? ''))
    const text = [`# ${title}`, description, body].filter(Boolean).join('\n\n')
    return new Response(`${text}\n`, {
        headers: { 'Content-Type': 'text/markdown; charset=utf-8' },
    })
}
