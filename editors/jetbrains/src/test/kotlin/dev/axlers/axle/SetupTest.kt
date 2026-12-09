package dev.axlers.axle

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SetupTest {
    @Test
    fun `takes the packageManager field first`() {
        assertEquals(
            Manager.YARN,
            packageManager(Manifest(packageManager = "yarn@4.9.0"), listOf("pnpm-lock.yaml")),
        )
    }

    @Test
    fun `otherwise goes by the lockfile, and defaults to npm`() {
        assertEquals(Manager.PNPM, packageManager(Manifest(), listOf("pnpm-lock.yaml")))
        assertEquals(Manager.BUN, packageManager(Manifest(), listOf("bun.lock")))
        assertEquals(Manager.YARN, packageManager(Manifest(), listOf("yarn.lock")))
        assertEquals(Manager.NPM, packageManager(Manifest(packageManager = "deno@2"), emptyList()))
    }

    @Test
    fun `needs setting up in a JavaScript repository without Axle`() {
        assertTrue(
            needsSetup(Manifest(devDependencies = mapOf("vite" to "7")), listOf("package.json"))
        )
        assertFalse(
            needsSetup(
                Manifest(devDependencies = mapOf("@axle-rs/axle" to "1")),
                listOf("package.json"),
            )
        )
        assertFalse(needsSetup(Manifest(), listOf("package.json", "axle.toml")))
        assertFalse(needsSetup(null, emptyList()))
    }

    @Test
    fun `runs the installed Axle, then installs`() {
        assertEquals(
            listOf(listOf("/repo/axle", "init"), listOf("pnpm", "install")),
            steps(Manager.PNPM, "/repo/axle"),
        )
    }

    @Test
    fun `runs Axle through the package manager's one-off runner when it isn't installed`() {
        assertEquals(
            listOf("npx", "--yes", "@axle-rs/axle", "init"),
            steps(Manager.NPM, null).first(),
        )
        assertEquals(
            listOf("pnpm", "dlx", "@axle-rs/axle", "init"),
            steps(Manager.PNPM, null).first(),
        )
        assertEquals(
            listOf("yarn", "dlx", "@axle-rs/axle", "init"),
            steps(Manager.YARN, null).first(),
        )
        assertEquals(listOf("bunx", "@axle-rs/axle", "init"), steps(Manager.BUN, null).first())
    }
}
