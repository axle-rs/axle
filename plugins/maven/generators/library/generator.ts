import type { GeneratorInput } from '@axle-rs/plugin/generators'

import { sources } from '../java.ts'
import { pom } from '../pom.ts'

export default function generate({ variables }: GeneratorInput<{ name: string; group: string }>) {
    return { ...pom(variables.name, variables.group, false), ...sources(variables.group, false) }
}
