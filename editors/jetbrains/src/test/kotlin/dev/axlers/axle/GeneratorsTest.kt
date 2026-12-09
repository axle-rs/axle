package dev.axlers.axle

import com.google.gson.JsonObject
import java.nio.file.Path
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class GeneratorsTest {
    @Test
    fun `reads only runs of axle generate and files to open`() {
        assertEquals(
            Request.Run(3, true, listOf("generate", "ci")),
            request("""{"kind":"run","id":3,"dryRun":true,"args":["generate","ci"]}"""),
        )
        assertEquals(
            Request.Open("apps/web/a.ts"),
            request("""{"kind":"open","file":"apps/web/a.ts"}"""),
        )
        assertNull(request("""{"kind":"run","id":3,"dryRun":true,"args":["run","build"]}"""))
        assertNull(request("""{"kind":"run","id":3,"dryRun":true,"args":["generate",4]}"""))
        assertNull(request("""{"kind":"run","id":"3","dryRun":true,"args":["generate"]}"""))
        assertNull(request("generate"))
    }

    @Test
    fun `asks for JSON, and for a dry run when the form previews`() {
        assertEquals(
            listOf("generate", "ci", "--dry-run", "--json"),
            runArguments(Request.Run(1, true, listOf("generate", "ci"))),
        )
        assertEquals(
            listOf("generate", "ci", "--json"),
            runArguments(Request.Run(1, false, listOf("generate", "ci"))),
        )
    }

    @Test
    fun `opens only files inside the repository`() {
        val root = Path.of("repo").toAbsolutePath()
        assertEquals(root.resolve("apps").resolve("a.ts"), inside(root, "apps/web/../a.ts"))
        assertNull(inside(root, "../secret"))
        assertNull(inside(root, "apps/../../secret"))
        assertNull(inside(root, "."))
    }

    @Test
    fun `puts the bridge and the IDE's theme into the page`() {
        val page =
            hosted(
                "<body><!-- HOST --><script>start()</script></body>",
                "send(json)",
                bright = true,
            )
        assertTrue(page.contains("document.documentElement.dataset.theme = 'light'"))
        assertTrue(
            page.contains(
                "window.axleHost = { post: (message) => { const json = JSON.stringify(message); send(json) } }"
            )
        )
        assertFalse(page.contains("<!-- HOST -->"))
        assertEquals("dark", theme(bright = false))
    }

    @Test
    fun `answers the form with what Axle printed or why it failed`() {
        val json = JsonObject().apply { addProperty("dryRun", true) }
        assertEquals(
            """{"kind":"result","id":2,"ok":true,"json":{"dryRun":true}}""",
            reply(2, json, null),
        )
        assertEquals("""{"kind":"result","id":2,"ok":false,"error":"no"}""", reply(2, null, "no"))
        assertEquals(
            """{"kind":"result","id":2,"ok":false,"error":"no","hint":"Try again."}""",
            reply(2, null, "no", "Try again."),
        )
    }

    @Test
    fun `adds only a plugin by its name, and says how it went`() {
        assertEquals(
            Request.Add(4, "react-router"),
            request("""{"kind":"add","id":4,"plugin":"react-router"}"""),
        )
        assertNull(request("""{"kind":"add","id":4,"plugin":"--name=x"}"""))
        assertNull(request("""{"kind":"add","plugin":"vue"}"""))
        assertEquals("""{"kind":"added","id":4,"ok":true}""", added(4, null))
        assertEquals("""{"kind":"added","id":4,"ok":false,"error":"no"}""", added(4, "no"))
    }

    @Test
    fun `hands the form a new list of generators`() {
        assertEquals(
            """{"kind":"generators","generators":[{"name":"vue:app","pattern":null}]}""",
            listed(
                """{ "generators": [{ "name": "vue:app", "pattern": null }], "formatVersion": 1 }"""
            ),
        )
        assertNull(listed("""{ "generators": "none" }"""))
        assertNull(listed("not JSON"))
    }

    @Test
    fun `spots an Axle without the Generate form`() {
        assertTrue(tooOld("Axle couldn't run: error: unexpected argument '--html' found"))
        assertFalse(tooOld("Axle couldn't run: generator web:app wasn't found"))
    }
}
