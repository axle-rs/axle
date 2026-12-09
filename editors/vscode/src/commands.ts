export const commands = {
    refresh: 'axle.refresh',
    runTask: 'axle.runTask',
    runTaskOnly: 'axle.runTaskOnly',
    explainMiss: 'axle.explainMiss',
    showSettings: 'axle.showSettings',
    showGraph: 'axle.showGraph',
    generate: 'axle.generate',
    setUp: 'axle.setUp',
    showVersion: 'axle.showVersion',
} as const

export const versionMessage = (version: string) => `Axle ${version}`
