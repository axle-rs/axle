import { spawnSync } from 'node:child_process'
import {
    copyFileSync,
    existsSync,
    mkdtempSync,
    readFileSync,
    rmSync,
    statSync,
    writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

export const LOGO = 'website/src/assets/logo.svg'
export const SVG_COPIES = [
    'editors/jetbrains/src/main/resources/META-INF/pluginIcon.svg',
    'website/public/favicon.svg',
]
export const PNG = { path: 'editors/vscode/images/icon.png', size: 128 }
export const MONOCHROME = [
    { path: 'editors/vscode/media/axle.svg', size: 24, color: 'currentColor' },
    { path: 'editors/jetbrains/src/main/resources/icons/axle.svg', size: 16, color: '#6C707E' },
    {
        path: 'editors/jetbrains/src/main/resources/icons/axle_dark.svg',
        size: 16,
        color: '#CED0D6',
    },
]

export function monochrome(logo: string, { size, color }: { size: number; color: string }) {
    const shape = logo.match(/<g [\s\S]*<\/g>/)?.[0]
    if (!shape) throw new Error('The logo has no shape group to draw the monochrome icon from.')
    const drawn = shape.replaceAll('currentColor', color)
    return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 40 40">\n  ${drawn}\n</svg>\n`
}

const BROWSERS = [
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
    'C:/Program Files/Microsoft/Edge/Application/msedge.exe',
    'C:/Program Files/Google/Chrome/Application/chrome.exe',
    '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge',
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/usr/bin/microsoft-edge',
    '/usr/bin/google-chrome',
    '/usr/bin/chromium',
]

export function findBrowser(candidates = BROWSERS) {
    return candidates.find((path) => existsSync(path))
}

export function pngSize(bytes: Buffer) {
    const signature = '89504e470d0a1a0a'
    if (bytes.subarray(0, 8).toString('hex') !== signature) return undefined
    return { width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20) }
}

export function waitForFile(path: string, timeout: number) {
    const pause = new Int32Array(new SharedArrayBuffer(4))
    const end = Date.now() + timeout
    while (!existsSync(path) || statSync(path).size === 0) {
        if (Date.now() > end) throw new Error(`The browser wrote no ${path}.`)
        Atomics.wait(pause, 0, 0, 100)
    }
}

function renderPng(browser: string, svg: string, output: string, size: number) {
    const folder = mkdtempSync(join(tmpdir(), 'axle-icon-'))
    rmSync(output, { force: true })
    try {
        const page = join(folder, 'icon.html')
        writeFileSync(
            page,
            `<!doctype html><body style="margin:0"><div style="display:grid;place-items:center;width:${size}px;height:${size}px;border-radius:${size / 5}px;background:#fff;color:#09090b"><img src="${pathToFileURL(svg).href}" width="${size * 0.75}" height="${size * 0.75}" style="display:block"></div></body>`,
        )
        const result = spawnSync(
            browser,
            [
                '--headless',
                '--disable-gpu',
                '--hide-scrollbars',
                `--user-data-dir=${join(folder, 'profile')}`,
                '--default-background-color=00000000',
                `--window-size=${size},${size}`,
                `--screenshot=${output}`,
                pathToFileURL(page).href,
            ],
            { encoding: 'utf8' },
        )
        if (result.status !== 0) throw new Error(`${browser} failed:\n${result.stderr}`)
        waitForFile(output, 30_000)
    } finally {
        rmSync(folder, { recursive: true, force: true, maxRetries: 40, retryDelay: 250 })
    }
}

if (import.meta.main) {
    const root = fileURLToPath(new URL('..', import.meta.url))
    const logo = join(root, LOGO)
    for (const copy of SVG_COPIES) copyFileSync(logo, join(root, copy))
    const text = readFileSync(logo, 'utf8')
    for (const icon of MONOCHROME) writeFileSync(join(root, icon.path), monochrome(text, icon))
    const browser = findBrowser()
    if (!browser) {
        console.error('Found no Edge or Chrome to draw the PNG icon with.')
        process.exit(1)
    }
    renderPng(browser, logo, join(root, PNG.path), PNG.size)
    const size = pngSize(readFileSync(join(root, PNG.path)))
    const written = [...SVG_COPIES, ...MONOCHROME.map((icon) => icon.path)]
    console.log(`Wrote ${written.join(', ')} and ${PNG.path} (${size?.width}x${size?.height}).`)
}
