import { describe, expect, it } from 'vitest'

import { median, summarise } from '../stats.ts'

describe('median', () => {
    it('takes the middle value of an odd number of samples', () => {
        expect(median([30, 10, 20])).toBe(20)
    })

    it('averages the two middle values of an even number of samples', () => {
        expect(median([4, 1, 3, 2])).toBe(2.5)
    })
})

describe('summarise', () => {
    it('reports the median, mean, range and sample standard deviation', () => {
        expect(summarise([12, 10, 14, 10, 14])).toEqual({
            median: 12,
            mean: 12,
            min: 10,
            max: 14,
            stddev: 2,
            samples: [12, 10, 14, 10, 14],
        })
    })

    it('rounds to a tenth of a millisecond', () => {
        expect(summarise([1.234, 1.26]).samples).toEqual([1.2, 1.3])
    })

    it('gives a single sample no spread', () => {
        expect(summarise([7]).stddev).toBe(0)
    })

    it('refuses to summarise nothing', () => {
        expect(() => summarise([])).toThrow('there are no samples')
    })
})
