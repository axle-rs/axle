package dev.axlers.axle

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

private data class Listed(val tasks: List<String>)

private fun caught(text: String): AxleException =
    assertThrows(AxleException::class.java) { parse<Listed>(text) }

class ModelTest {
    @Test
    fun `names the version it shows`() {
        assertEquals("Axle 1.2.3", versionMessage("1.2.3"))
    }

    @Test
    fun `reads a document in the format it knows`() {
        assertEquals(
            emptyList<String>(),
            parse<Listed>("""{ "formatVersion": 1, "tasks": [] }""").tasks,
        )
    }

    @Test
    fun `turns an error document into an error with its message page`() {
        val error =
            caught(
                """{ "formatVersion": 1, "error": { "code": "unknown-task", "message": "no package has a script named biuld", "hint": "Did you mean build?" } }"""
            )
        assertEquals("no package has a script named biuld", error.message)
        assertEquals("https://axlers.dev/docs/messages/unknown-task/", error.page)
        assertEquals("Did you mean build?", error.hint)
    }

    @Test
    fun `turns an error event from a run into an error`() {
        val error =
            caught(
                """{"run":1,"event":"error","code":"no-task-named","message":"no task was named","hint":"Name one."}""" +
                    "\n"
            )
        assertEquals("no task was named", error.message)
        assertEquals("https://axlers.dev/docs/messages/no-task-named/", error.page)
        assertEquals("Name one.", error.hint)
    }

    @Test
    fun `asks for a newer plugin when the format is newer`() {
        val error = caught("""{ "formatVersion": 2 }""")
        assertTrue(error.message.orEmpty().contains("Update the Axle plugin"))
        assertNull(error.page)
        assertTrue(
            caught("""{ "formatVersion": "one" }""")
                .message
                .orEmpty()
                .contains("Update the Axle plugin")
        )
    }

    @Test
    fun `says what it got when the output isn't JSON`() {
        assertEquals(
            "Axle printed something that isn't JSON: error: something broke",
            caught("error: something broke").message,
        )
    }
}
