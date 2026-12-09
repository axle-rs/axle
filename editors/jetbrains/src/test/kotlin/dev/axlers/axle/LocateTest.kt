package dev.axlers.axle

import java.io.File
import java.nio.file.Files
import java.nio.file.Path
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

private val LINUX = Platform("linux", "x64")

class LocateTest {
    @get:Rule val temporary = TemporaryFolder()

    private fun folder(vararg files: String): Path {
        val root = temporary.newFolder().toPath()
        files.forEach { file ->
            val path = root.resolve(file)
            Files.createDirectories(path.parent)
            Files.writeString(path, "")
        }
        return root
    }

    private val installed =
        arrayOf(
            "package.json",
            "node_modules/@axle-rs/axle/package.json",
            "node_modules/@axle-rs/axle-linux-x64/bin/axle",
        )

    @Test
    fun `takes the setting first, relative to the repository`() {
        val root = folder(*installed)
        assertEquals(
            root.resolve("tools/axle"),
            locate("tools/axle", root, mapOf("AXLE_BINARY" to "/dev/axle"), LINUX),
        )
    }

    @Test
    fun `then AXLE_BINARY, then the binary the repository installs`() {
        val root = folder(*installed)
        assertEquals(
            Path.of("/dev/axle"),
            locate("", root, mapOf("AXLE_BINARY" to "/dev/axle"), LINUX),
        )
        assertEquals(
            root.resolve("node_modules/@axle-rs/axle-linux-x64/bin/axle"),
            locate("", root, emptyMap(), LINUX),
        )
    }

    @Test
    fun `finds the binary from a package folder too`() {
        val root = folder(*installed, "packages/web/package.json")
        assertEquals(
            root.resolve("node_modules/@axle-rs/axle-linux-x64/bin/axle"),
            locate("", root.resolve("packages/web"), emptyMap(), LINUX),
        )
    }

    @Test
    fun `then axle on the PATH`() {
        val root = folder("package.json", "bin/axle")
        val path =
            listOf(root.resolve("missing"), root.resolve("bin")).joinToString(File.pathSeparator)
        assertEquals(root.resolve("bin/axle"), locate("", root, mapOf("PATH" to path), LINUX))
        assertNull(locate("", root, mapOf("PATH" to root.resolve("missing").toString()), LINUX))
    }

    @Test
    fun `names the binary and its package for each platform`() {
        assertEquals("axle.exe", Platform("win32", "x64").binaryName)
        assertEquals("axle-darwin-arm64", Platform("darwin", "arm64").packageName)
    }
}
