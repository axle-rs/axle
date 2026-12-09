import assert from 'node:assert/strict'

import { test } from 'vitest'

import {
    args,
    control,
    described,
    diffLines,
    groups,
    highlight,
    initial,
    matching,
    problem,
    problems,
    sections,
    shell,
    shortName,
    tree,
    visible,
} from '../src/form.ts'
import type { Generator, Variable } from '../src/form.ts'

const variable = (given: Partial<Variable> & { name: string }): Variable => ({
    prompt: given.name,
    help: null,
    kind: 'text',
    default: null,
    choices: null,
    pattern: null,
    group: null,
    advanced: false,
    when: {},
    ...given,
})

const page: Generator = {
    name: 'next:page',
    description: 'A page',
    origin: { kind: 'plugin', plugin: 'next' },
    folder: 'optional',
    starters: [],
    variables: [
        variable({ name: 'route', pattern: '/.*', group: 'Route' }),
        variable({
            name: 'kind',
            kind: 'choice',
            choices: ['server', 'client'],
            default: 'server',
        }),
        variable({
            name: 'extras',
            kind: 'choices',
            choices: ['loading', 'error', 'layout'],
            default: 'loading',
        }),
        variable({ name: 'metadata', kind: 'yes-no', default: 'true', when: { kind: ['server'] } }),
        variable({ name: 'segment', advanced: true, when: { extras: ['layout'] } }),
    ],
}

const generator = (given: Partial<Generator> & { name: string }): Generator => ({
    description: '',
    origin: { kind: 'builtIn' },
    folder: 'none',
    starters: [],
    variables: [],
    ...given,
})

test('groups the repository first, then plugins by name, then the built-in ones', () => {
    const listed = groups([
        generator({ name: 'package' }),
        generator({ name: 'storybook:story', origin: { kind: 'plugin', plugin: 'storybook' } }),
        generator({ name: 'component', origin: { kind: 'repository' } }),
        generator({ name: 'next:page', origin: { kind: 'plugin', plugin: 'next' } }),
        generator({ name: 'ci' }),
    ])
    assert.deepEqual(
        listed.map((group) => [group.title, group.generators.map((each) => each.name)]),
        [
            ['This repository', ['component']],
            ['next', ['next:page']],
            ['storybook', ['storybook:story']],
            ['Built in', ['package', 'ci']],
        ],
    )
    assert.equal(shortName(page), 'page')
    assert.equal(shortName(generator({ name: 'ci' })), 'ci')
})

test('finds generators by every word of the search', () => {
    const all = [page, generator({ name: 'ci', description: 'A CI workflow' })]
    assert.deepEqual(
        matching(all, 'workflow').map((each) => each.name),
        ['ci'],
    )
    assert.deepEqual(
        matching(all, 'NEXT page').map((each) => each.name),
        ['next:page'],
    )
    assert.equal(matching(all, '').length, 2)
})

test('starts from each variable default, and false for a yes-no', () => {
    const values = initial(page).values
    assert.deepEqual(values, {
        route: '',
        kind: 'server',
        extras: 'loading',
        metadata: 'true',
        segment: '',
    })
    assert.equal(
        initial(generator({ name: 'x', variables: [variable({ name: 'ok', kind: 'yes-no' })] }))
            .values['ok'],
        'false',
    )
})

test('shows a variable only while its conditions hold', () => {
    const [, , , metadata, segment] = page.variables
    assert.ok(metadata && segment)
    assert.equal(visible(metadata, { kind: 'server' }), true)
    assert.equal(visible(metadata, { kind: 'client' }), false)
    assert.equal(visible(segment, { extras: 'loading, layout' }), true)
    assert.equal(visible(segment, { extras: 'loading' }), false)
})

test('checks a value by the kind of its variable', () => {
    const [route, kind, extras, metadata] = page.variables
    assert.ok(route && kind && extras && metadata)
    assert.equal(problem(route, ''), 'Fill this in.')
    assert.equal(problem(route, 'settings'), "This value doesn't have the form it needs.")
    assert.equal(problem(route, '/settings'), undefined)
    assert.equal(problem(kind, 'edge'), 'Choose one of server, client.')
    assert.equal(problem(extras, ''), undefined)
    assert.equal(problem(extras, 'error,sass'), "sass isn't one of the choices.")
    assert.equal(problem(extras, 'error,error'), 'error is chosen twice.')
    assert.equal(problem(metadata, 'yes'), 'Choose yes or no.')
})

test('leaves hidden variables out of the problems and asks for a required folder', () => {
    const filled = initial(page)
    filled.values['kind'] = 'client'
    filled.values['metadata'] = 'maybe'
    assert.deepEqual(problems(page, filled), { route: 'Fill this in.' })
    assert.deepEqual(
        problems(generator({ name: 'move', folder: 'required' }), {
            values: {},
            folder: ' ',
            starter: '',
        }),
        {
            '--folder': 'Give the folder it goes to.',
        },
    )
})

test('puts variables in their groups, ungrouped ones in Options and advanced ones last', () => {
    assert.deepEqual(
        sections(page).map((section) => [
            section.title,
            section.advanced,
            section.variables.map((each) => each.name),
        ]),
        [
            ['Route', false, ['route']],
            ['Options', false, ['kind', 'extras', 'metadata']],
            ['Advanced', true, ['segment']],
        ],
    )
})

test('picks a control for each kind of variable', () => {
    assert.deepEqual(page.variables.map(control), ['text', 'segmented', 'pills', 'switch', 'text'])
    const many = variable({ name: 'x', kind: 'choice', choices: ['a', 'b', 'c', 'd', 'e'] })
    const long = variable({
        name: 'x',
        kind: 'choice',
        choices: ['a-very-long-choice-name', 'another-long-choice'],
    })
    assert.equal(control(many), 'select')
    assert.equal(control(long), 'select')
})

test('builds the axle generate command, short or in full', () => {
    const named = generator({
        name: 'package',
        folder: 'optional',
        starters: [{ name: 'library', title: 'A library' }],
        variables: [
            variable({ name: 'name' }),
            variable({ name: 'tests', kind: 'yes-no', default: 'true' }),
        ],
    })
    const filled = {
        values: { name: '@acme/ui kit', tests: 'true' },
        folder: ' packages/ui ',
        starter: 'library',
    }
    assert.deepEqual(args(named, filled), [
        'generate',
        'package',
        '@acme/ui kit',
        '--set',
        'tests=true',
        '--folder',
        'packages/ui',
        '--with',
        'library',
    ])
    assert.deepEqual(args(named, filled, { short: true }), [
        'generate',
        'package',
        '@acme/ui kit',
        '--folder',
        'packages/ui',
        '--with',
        'library',
    ])
    assert.equal(
        shell(['generate', 'package', 'my "kit"', '--set', 'a=b']),
        'axle generate package "my \\"kit\\"" --set a=b',
    )
    const hidden = initial(page)
    hidden.values['kind'] = 'client'
    assert.ok(!args(page, hidden).includes('metadata=true'))
})

test('groups the files by folder', () => {
    assert.deepEqual(
        tree([
            { file: 'apps/web/a.ts', created: true, diff: '' },
            { file: 'README.md', created: false, diff: '' },
            { file: 'apps/web/b.ts', created: true, diff: '' },
        ]),
        [
            {
                folder: 'apps/web',
                files: [
                    { file: 'apps/web/a.ts', name: 'a.ts', created: true },
                    { file: 'apps/web/b.ts', name: 'b.ts', created: true },
                ],
            },
            { folder: '', files: [{ file: 'README.md', name: 'README.md', created: false }] },
        ],
    )
})

test('describes what a starter or a move does', () => {
    assert.deepEqual(
        described({ dryRun: true, command: ['npx', 'create-vite'], folder: 'apps/web' }),
        ['Runs npx create-vite', 'Into apps/web'],
    )
    assert.deepEqual(described({ dryRun: true, from: 'packages/a', to: null }), [
        'Removes packages/a',
    ])
})

test('highlights code by its file and escapes everything else', () => {
    assert.equal(
        highlight("import x from 'y' // <z>", 'a.ts'),
        '<span class="keyword">import</span> x <span class="keyword">from</span> <span class="string">\'y\'</span> <span class="comment">// &lt;z&gt;</span>',
    )
    assert.equal(
        highlight('{ "name": "a", "n": 1 }', 'package.json'),
        '{ <span class="key">"name"</span>: <span class="string">"a"</span>, <span class="key">"n"</span>: <span class="number">1</span> }',
    )
    assert.equal(
        highlight('on:\n  - run: axle run web#build # all', 'ci.yml'),
        '<span class="key">on</span>:\n  - <span class="key">run</span>: axle run web#build <span class="comment"># all</span>',
    )
    assert.equal(highlight('<b>', 'notes.txt'), '&lt;b&gt;')
    assert.equal(
        diffLines('+a\n-<b>\n c'),
        '<span class="added">+a</span>\n<span class="removed">-&lt;b&gt;</span>\n c',
    )
})

test('puts the generators of plugins that are not added last, with a command that adds them', () => {
    const vue = generator({
        name: 'vue:app',
        origin: { kind: 'notAdded', plugin: 'vue', about: 'Vue apps', official: true },
    })
    const cobol = generator({
        name: 'cobol:program',
        origin: { kind: 'notAdded', plugin: 'cobol', about: 'COBOL programs', official: false },
    })
    const listed = groups([cobol, vue, generator({ name: 'ci' })])
    assert.deepEqual(
        listed.map((group) => [group.title, group.generators.map((each) => each.name)]),
        [
            ['Built in', ['ci']],
            ['Official plugins you can add', ['vue:app']],
            ['Community plugins you can add', ['cobol:program']],
        ],
    )
    assert.equal(shortName(vue), 'vue:app')
    assert.deepEqual(args(vue, { values: {}, folder: '', starter: '' }), [
        'generate',
        'vue:app',
        '--add',
    ])
})
