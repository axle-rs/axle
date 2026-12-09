import { serve } from '../serve.mjs'

serve({
    initialize: () => ({ protocol: 1, capabilities: ['discover'] }),
    discover: () => {
        throw new Error('pyproject.toml has no [tool.uv.workspace]')
    },
})
