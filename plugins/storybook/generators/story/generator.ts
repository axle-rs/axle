import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'

export default function generate({
    variables,
}: GeneratorInput<{
    name: string
    package: string
    framework: 'react-vite' | 'nextjs-vite' | 'nextjs' | 'react-webpack5'
    directory: string
}>): GeneratedFiles {
    const { name, framework } = variables
    return {
        [`${name}.stories.tsx`]: `import type { Meta, StoryObj } from '@storybook/${framework}'

import { ${name} } from './${name}'

const meta: Meta<typeof ${name}> = {
    component: ${name},
}

export default meta

type Story = StoryObj<typeof ${name}>

export const Primary: Story = {}
`,
        [`${name}.tsx`]: {
            missing: `import type { ReactNode } from 'react'

export interface ${name}Props {
    children?: ReactNode
}

export function ${name}({ children = '${name}' }: ${name}Props): ReactNode {
    return <div>{children}</div>
}
`,
        },
    }
}
