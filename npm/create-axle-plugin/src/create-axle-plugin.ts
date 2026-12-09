#!/usr/bin/env node
import {
    cpSync,
    existsSync,
    readdirSync,
    readFileSync,
    renameSync,
    statSync,
    writeFileSync,
} from 'node:fs'
import { basename, join, relative, resolve } from 'node:path'
import { createInterface } from 'node:readline/promises'
import { fileURLToPath } from 'node:url'

interface Manager {
    tool: string
    install: string
    lockfile: string
    files?: Record<string, string>
}

const manifest = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8')) as {
    version: string
}

const usage = [
    'Usage: pnpm create axle-plugin <folder> [--generator]',
    '  --generator  also ship an example generator for axle generate',
    'Also works with npm create axle-plugin@latest, yarn create axle-plugin and bun create axle-plugin.',
].join('\n')

const NAME = /^[a-z0-9][a-z0-9._-]*$/
const QUOTED = /'(\{\{\w+\}\}[^'\n]*)'/g
const VERSION = /^\d+\.\d+\.\d+[\w.+-]*$/

const MANAGERS: Record<string, (version: string) => Manager> = {
    npm: (version) => ({
        tool: `npm@${version}`,
        install: 'npm ci',
        lockfile: 'package-lock.json',
    }),
    pnpm: (version) => ({
        tool: `pnpm@${version}`,
        install: 'pnpm install --frozen-lockfile',
        lockfile: 'pnpm-lock.yaml',
    }),
    yarn: (version) =>
        version.startsWith('1.')
            ? {
                  tool: `yarn@${version}`,
                  install: 'yarn install --frozen-lockfile',
                  lockfile: 'yarn.lock',
              }
            : {
                  tool: `--force @yarnpkg/cli-dist@${version}`,
                  install: 'yarn install --immutable',
                  lockfile: 'yarn.lock',
                  files: { '.yarnrc.yml': 'nodeLinker: node-modules\n' },
              },
    bun: (version) => ({
        tool: `bun@${version}`,
        install: 'bun install --frozen-lockfile',
        lockfile: 'bun.lock',
    }),
    nub: (version) => ({
        tool: `@nubjs/nub@${version}`,
        install: 'nub ci',
        lockfile: 'nub.lock',
    }),
    aube: (version) => ({
        tool: `--ignore-scripts=false @endevco/aube@${version}`,
        install: 'aube ci',
        lockfile: 'aube-lock.yaml',
    }),
}

const packageManager = (agent = '') => {
    const [name = '', version = ''] = agent.split(/[ /]/)
    const manager = Object.hasOwn(MANAGERS, name) ? name : 'npm'
    const pinned = manager === name && VERSION.test(version) ? version : 'latest'
    const found = MANAGERS[manager] ?? MANAGERS['npm']
    if (!found) throw new Error(`there's no package manager named ${manager}`)
    return { manager, run: `${manager} run`, ...found(pinned) }
}

const template = fileURLToPath(new URL('../template/', import.meta.url))
const generator = fileURLToPath(new URL('../example-generator/', import.meta.url))
const GENERATOR = '--generator'

const fail = (message: string): never => {
    console.error(`create-axle-plugin: ${message}`)
    process.exit(1)
}

const asked = async (
    folder: string | undefined,
    generating: boolean,
): Promise<[string, boolean]> => {
    const prompt = createInterface({ input: process.stdin, output: process.stdout })
    const answer =
        folder ??
        ((await prompt.question('Where should the plugin go? (axle-plugin) ')).trim() ||
            'axle-plugin')
    const withGenerator =
        generating ||
        /^y(es)?$/i.test((await prompt.question('Add an example generator? (y/N) ')).trim())
    prompt.close()
    return [answer, withGenerator]
}

const files = (folder: string) =>
    readdirSync(folder, { recursive: true, withFileTypes: true })
        .filter((entry) => entry.isFile())
        .map((entry) => join(entry.parentPath, entry.name))

const withGenerators = (target: string) => {
    cpSync(generator, join(target, 'generators'), { recursive: true })
    const toml = join(target, 'axle-plugin.toml')
    writeFileSync(toml, `${readFileSync(toml, 'utf8')}generators = "generators"\n`)
    const path = join(target, 'package.json')
    const json = JSON.parse(readFileSync(path, 'utf8')) as { files: string[] }
    json.files = [...json.files, 'generators']
    writeFileSync(path, `${JSON.stringify(json, null, 4)}\n`)
}

const create = (folder: string, generating: boolean) => {
    const target = resolve(folder)
    const name = basename(target)
    if (!NAME.test(name)) {
        fail(`${name} can't be a plugin's name: use lowercase letters, digits, '.', '_' and '-'`)
    }
    if (existsSync(target) && !statSync(target).isDirectory()) {
        fail(`${folder} is a file: choose an empty or new folder`)
    }
    if (existsSync(target) && readdirSync(target).length > 0) {
        fail(`${folder} already has files in it: choose an empty or new folder`)
    }
    const { files: extra = {}, ...chosen } = packageManager(process.env['npm_config_user_agent'])
    const values = { ...chosen, name, version: manifest.version }
    cpSync(template, target, { recursive: true })
    for (const file of files(target)) {
        const text = readFileSync(file, 'utf8')
        let filled = file.endsWith('.yml') ? text.replaceAll(QUOTED, '$1') : text
        for (const [key, value] of Object.entries(values)) {
            filled = filled.replaceAll(`{{${key}}}`, value)
        }
        writeFileSync(file, filled)
    }
    for (const [file, text] of Object.entries(extra)) writeFileSync(join(target, file), text)
    renameSync(join(target, 'gitignore'), join(target, '.gitignore'))
    if (generating) withGenerators(target)
    const { manager, run } = chosen
    const place = relative(process.cwd(), target) || '.'
    const shown = /\s/.test(place) ? `"${place}"` : place
    console.log(
        [
            `Created the Axle plugin ${name} in ${place}.`,
            '',
            'Next:',
            `  cd ${shown}`,
            `  ${manager} install`,
            `  ${run} test`,
            '',
            `Build it with ${run} build, then add it to a repository with axle add <path to ${name}>.`,
            ...(generating
                ? [
                      '',
                      `Its example generator is in generators/project; run it with axle generate ${name}:project.`,
                  ]
                : []),
        ].join('\n'),
    )
}

const given = process.argv.slice(2)
const generating = given.includes(GENERATOR)
const options = given.filter((option) => option !== GENERATOR)
const [argument] = options

if (argument === '--version' || argument === '-V') {
    console.log(`create-axle-plugin ${manifest.version}`)
} else if (argument === '--help' || argument === '-h') {
    console.log(usage)
} else if (argument?.startsWith('-')) {
    fail(`unknown argument '${argument}'\n${usage}`)
} else if (options.length > 1) {
    fail(`give one folder, not ${options.length}\n${usage}`)
} else if (process.stdin.isTTY) {
    create(...(await asked(argument, generating)))
} else if (argument !== undefined) {
    create(argument, generating)
} else {
    fail(`give the folder to create the plugin in\n${usage}`)
}
