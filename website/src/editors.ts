interface Store {
    editors: string
    store: string
    href: string
}

export const STORES: Store[] = [
    {
        editors: 'VS Code',
        store: 'VS Code Marketplace',
        href: 'https://marketplace.visualstudio.com/items?itemName=axle-rs.axle',
    },
    {
        editors: 'Cursor, VSCodium, Windsurf',
        store: 'Open VSX',
        href: 'https://open-vsx.org/extension/axle-rs/axle',
    },
    {
        editors: 'JetBrains IDEs',
        store: 'JetBrains Marketplace',
        href: 'https://plugins.jetbrains.com/plugin/37119-axle',
    },
]

export const storesMarkdown = () =>
    STORES.map(({ editors, store, href }) => `- ${editors}: [${store}](${href})`)
