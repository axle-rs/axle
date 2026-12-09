package dev.axlers.axle

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

private fun task(name: String, file: String?, line: Int = 1) =
    Task(name, "run $name", false, true, file?.let { Location(it, line) })

private fun project(name: String, path: String, vararg tasks: Task) =
    Project(name, path, "package", tasks.map { it.name }, emptyList(), tasks.toList())

private val repository =
    Repository(
        "pnpm",
        listOf(
            project("root", ".", task("lint", "package.json", 4)),
            project(
                "web",
                "apps/web",
                task("build", "apps/web/package.json", 5),
                task("dev", "apps/web/package.json", 6),
            ),
            project("web-e2e", "apps/web-e2e", task("test", "apps/web-e2e/axle.toml", 3)),
            project("docs", "apps/web/docs", task("build", null)),
        ),
    )

class PlacesTest {
    @Test
    fun `picks the deepest project around a file`() {
        assertEquals("web", owner(repository, "apps/web/src/main.ts")?.name)
        assertEquals("docs", owner(repository, "apps/web/docs/index.md")?.name)
        assertEquals("web-e2e", owner(repository, "apps/web-e2e/test.ts")?.name)
        assertEquals("root", owner(repository, "scripts/release.mjs")?.name)
        assertNull(owner(Repository("npm", emptyList()), "anything.ts"))
    }

    @Test
    fun `finds the tasks a file defines`() {
        assertEquals(
            listOf("web#build", "web#dev"),
            definedIn(repository, "apps/web/package.json").map { it.name },
        )
        assertEquals(emptyList<Defined>(), definedIn(repository, "apps/docs/package.json"))
    }

    @Test
    fun `finds a task by its full name`() {
        assertEquals(6, find(repository, "web#dev")?.task?.definedAt?.line)
        assertNull(find(repository, "web#deploy"))
        assertNull(find(repository, "build"))
    }

    @Test
    fun `lists each task name once, sorted`() {
        assertEquals(listOf("build", "dev", "lint", "test"), taskNames(repository))
    }

    @Test
    fun `watches only the files of its own project`() {
        assertTrue(watched("/work/shop", "/work/shop/apps/web/package.json"))
        assertTrue(watched("/work/shop", "/work/shop/axle.toml"))
        assertTrue(watched("/work/shop", "/work/shop/.axle/runs/1800000000000.json"))
        assertFalse(watched("/work/shop", "/work/shop/apps/web/tsconfig.json"))
        assertFalse(watched("/work/shop", "/work/other/package.json"))
        assertFalse(watched("/work/shop", "/work/shop-two/axle.toml"))
    }
}
