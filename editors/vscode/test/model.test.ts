import { describe, expect, it } from 'vitest'

import { AxleError, parse } from '../src/model.ts'

const caught = (text: string) => {
    try {
        parse(text)
    } catch (error) {
        return error as AxleError
    }
    throw new Error('parse should have failed')
}

describe('parse', () => {
    it('reads a document in the format it knows', () => {
        expect(parse('{ "formatVersion": 1, "tasks": [] }')).toEqual({
            formatVersion: 1,
            tasks: [],
        })
    })

    it('turns an error document into an error with its message page', () => {
        const error = caught(
            '{ "formatVersion": 1, "error": { "code": "unknown-task", "message": "no package has a script named biuld", "hint": "Did you mean build?" } }',
        )
        expect(error).toBeInstanceOf(AxleError)
        expect(error.message).toBe('no package has a script named biuld')
        expect(error.page).toBe('https://axlers.dev/docs/messages/unknown-task/')
        expect(error.hint).toBe('Did you mean build?')
    })

    it('turns an error event from a run into an error', () => {
        const error = caught(
            '{"run":1,"event":"error","code":"no-task-named","message":"no task was named","hint":"Name one."}\n',
        )
        expect(error.message).toBe('no task was named')
        expect(error.hint).toBe('Name one.')
        expect(error.page).toBe('https://axlers.dev/docs/messages/no-task-named/')
    })

    it('asks for a newer extension when the format is newer', () => {
        const error = caught('{ "formatVersion": 2 }')
        expect(error.message).toContain('Update the Axle extension')
        expect(error.page).toBeUndefined()
    })

    it("says what it got when the output isn't JSON", () => {
        expect(caught('error: something broke').message).toBe(
            "Axle printed something that isn't JSON: error: something broke",
        )
    })
})
