import type { SimpleIcon } from 'simple-icons'

import axle from './assets/logo.svg?raw'

const lightness = (hex: string) => {
    const channel = (start: number) => Number.parseInt(hex.slice(start, start + 2), 16) / 255
    return 0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4)
}

export function line(svg: string, size = 20): string {
    return svg
        .replace(/class="[^"]*"/, 'class="icon" aria-hidden="true"')
        .replace('width="24"', `width="${size}"`)
        .replace('height="24"', `height="${size}"`)
        .replace('stroke-width="2"', 'stroke-width="1.5"')
}

export function logo(icon: SimpleIcon, size = 20, decorative = false): string {
    const shade = lightness(icon.hex)
    const fill = shade < 0.15 || shade > 0.85 ? 'currentColor' : `#${icon.hex}`
    const label = decorative ? 'aria-hidden="true"' : `role="img" aria-label="${icon.title}"`
    return `<svg class="logo" ${label} width="${size}" height="${size}" viewBox="0 0 24 24" fill="${fill}"><path d="${icon.path}"/></svg>`
}

export function mark(size = 24): string {
    return axle
        .replace('<svg ', '<svg class="mark" aria-hidden="true" ')
        .replace('width="40"', `width="${size}"`)
        .replace('height="40"', `height="${size}"`)
}
