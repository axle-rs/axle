import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

import { serve } from '../serve.mjs'

const events = []
const write = (root, name, value) => {
    mkdirSync(join(root, '.axle', 'reports'), { recursive: true })
    writeFileSync(join(root, '.axle', 'reports', name), JSON.stringify(value))
    return `.axle/reports/${name}`
}

serve({
    initialize: () => ({ protocol: 1, capabilities: ['report', 'hooks'] }),
    before: ({ tasks }, root, { refuse }) => {
        if (refuse) throw new Error('the deploy window is closed')
        write(root, 'before.json', tasks)
        return null
    },
    event: (event) => {
        events.push(event.event)
    },
    finish: (_, root) => ({ files: [write(root, 'events.json', events)] }),
    after: ({ status, results }, root) => {
        write(root, 'after.json', { status, results })
        return null
    },
})
