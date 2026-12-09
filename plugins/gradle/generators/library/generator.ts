import type { GeneratorInput } from '@axle-rs/plugin/generators'

import { build } from '../gradle.ts'
import { sources } from '../java.ts'

export default function generate({ variables }: GeneratorInput<{ name: string; group: string }>) {
    return { ...build(variables.name, variables.group, false), ...sources(variables.group, false) }
}
