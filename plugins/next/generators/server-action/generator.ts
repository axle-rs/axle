import type { GeneratorInput } from '@axle-rs/plugin/generators'
export default function generate({
    variables,
}: GeneratorInput<{ name: string; app: string; directory: string }>) {
    const { name } = variables
    return {
        [`${name}.ts`]: `'use server'

import { revalidatePath } from 'next/cache'

export async function ${name}(form: FormData) {
    const title = String(form.get('title') ?? '')
    if (!title) return { error: 'A title is needed.' }
    revalidatePath('/')
    return { title }
}
`,
    }
}
