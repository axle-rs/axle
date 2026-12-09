import { defineRouteMiddleware } from '@astrojs/starlight/route-data'

import { markdownPath } from './markdown.ts'

const SOFTWARE = JSON.stringify({
    '@context': 'https://schema.org',
    '@type': 'SoftwareApplication',
    name: 'Axle',
    description: 'The build tool for monorepos. Fast, cached builds. One binary, zero config.',
    url: 'https://axlers.dev',
    image: 'https://axlers.dev/og.png',
    applicationCategory: 'DeveloperApplication',
    operatingSystem: 'Windows, macOS, Linux',
    license: 'https://spdx.org/licenses/MIT.html',
    codeRepository: 'https://github.com/axle-rs/axle',
    offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
})

export const onRequest = defineRouteMiddleware((context) => {
    const route = context.locals.starlightRoute
    if (route.id === '') {
        route.head.push({
            tag: 'script',
            attrs: { type: 'application/ld+json' },
            content: SOFTWARE,
        })
        return
    }
    if (route.id !== 'docs' && !route.id.startsWith('docs/')) return
    route.head.push({
        tag: 'link',
        attrs: { rel: 'alternate', type: 'text/markdown', href: markdownPath(route.id) },
    })
})
