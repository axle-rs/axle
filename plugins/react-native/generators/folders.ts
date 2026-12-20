import { existsSync } from 'node:fs'
import { join } from 'node:path'

import type { GeneratorProject } from '@axle-rs/plugin/generators'

export const JEST = {
    '@jest/globals': '^30.5.2',
    '@testing-library/react-native': '^14.1.1',
    '@types/jest': '^30.0.0',
    jest: '^30.5.2',
    'jest-expo': '^58.0.16',
}

export const inside = (
    root: string,
    projects: GeneratorProject[],
    name: string,
    folder: string,
    usual: string,
) => {
    const project = projects.find((found) => found.name === name)
    if (!project || folder !== usual) return folder
    const at = (path: string) => existsSync(join(root, project.path, path))
    return !at(usual) && at(`src/${usual}`) ? `src/${usual}` : folder
}
