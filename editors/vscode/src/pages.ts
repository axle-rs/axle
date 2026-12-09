export type Page = 'miss' | 'show'

const commands: Record<Page, (name: string) => string[]> = {
    miss: (name) => ['why', 'miss', name],
    show: (name) => ['show', name],
}

export const pageQuery = (page: Page, name: string) => JSON.stringify({ page, name })

export function pageCommand(query: string): string[] | undefined {
    try {
        const { page, name } = JSON.parse(query) as { page?: unknown; name?: unknown }
        if (typeof page !== 'string' || !Object.hasOwn(commands, page)) return undefined
        if (typeof name !== 'string' || name === '' || name.startsWith('-')) return undefined
        return commands[page as Page](name)
    } catch {
        return undefined
    }
}
