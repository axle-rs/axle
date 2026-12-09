const round = (value: number) => Math.round(value * 10) / 10

export function median(values: number[]): number {
    const sorted = values.toSorted((a, b) => a - b)
    const middle = Math.floor(sorted.length / 2)
    const at = (index: number) => sorted[index] ?? 0
    return sorted.length % 2 ? at(middle) : (at(middle - 1) + at(middle)) / 2
}

export function summarise(samples: number[]) {
    if (samples.length === 0) throw new Error('there are no samples to summarise')
    const mean = samples.reduce((sum, value) => sum + value, 0) / samples.length
    const variance =
        samples.length > 1
            ? samples.reduce((sum, value) => sum + (value - mean) ** 2, 0) / (samples.length - 1)
            : 0
    return {
        median: round(median(samples)),
        mean: round(mean),
        min: round(Math.min(...samples)),
        max: round(Math.max(...samples)),
        stddev: round(Math.sqrt(variance)),
        samples: samples.map(round),
    }
}
