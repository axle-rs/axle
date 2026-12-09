package dev.axlers.axle

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DaemonTest {
    @Test
    fun `writes a request as one line of JSON-RPC`() {
        assertEquals(
            """{"jsonrpc":"2.0","id":3,"method":"rehearse","params":{"tasks":["web#build"]}}""",
            request(3, "rehearse", mapOf("tasks" to listOf("web#build"))),
        )
    }

    @Test
    fun `reads an answer, an error and a change`() {
        assertEquals(
            Incoming.Answer(1, """{"formatVersion":1}"""),
            incoming("""{"jsonrpc":"2.0","id":1,"result":{"formatVersion":1}}"""),
        )
        val refused =
            incoming(
                """{"jsonrpc":"2.0","id":2,"error":{"code":-32000,"message":"no task named biuld","data":{"code":"unknown-task","hint":"Check it."}}}"""
            )
        assertTrue(refused is Incoming.Refused)
        val error = (refused as Incoming.Refused).error
        assertEquals("no task named biuld", error.message)
        assertEquals("https://axlers.dev/docs/messages/unknown-task/", error.page)
        assertEquals(
            Incoming.Changed,
            incoming("""{"jsonrpc":"2.0","method":"changed","params":{"files":["a.ts"]}}"""),
        )
    }

    @Test
    fun `skips lines it can't read`() {
        assertNull(incoming("not json"))
        assertNull(incoming("""{"jsonrpc":"2.0","method":"other"}"""))
    }
}
