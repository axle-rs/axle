package dev.axlers.axle

import java.io.File
import java.nio.file.Files
import java.nio.file.Path

private const val LAUNCHER = "node_modules/@axle-rs/axle"

data class Platform(val os: String, val arch: String) {
    val binaryName: String
        get() = if (os == "win32") "axle.exe" else "axle"

    val packageName: String
        get() = "axle-$os-$arch"

    companion object {
        fun current(): Platform {
            val name = System.getProperty("os.name").lowercase()
            val os =
                when {
                    name.startsWith("windows") -> "win32"
                    name.startsWith("mac") -> "darwin"
                    else -> "linux"
                }
            val arch =
                when (System.getProperty("os.arch").lowercase()) {
                    "amd64",
                    "x86_64" -> "x64"
                    "aarch64",
                    "arm64" -> "arm64"
                    else -> System.getProperty("os.arch")
                }
            return Platform(os, arch)
        }
    }
}

private fun Path.ancestors(): Sequence<Path> = generateSequence(this) { it.parent }

private fun installed(root: Path, platform: Platform): Path? {
    val launcher =
        root.ancestors().map { it.resolve(LAUNCHER) }.firstOrNull { Files.isDirectory(it) }
            ?: return null
    val real = runCatching { launcher.toRealPath() }.getOrDefault(launcher)
    val sibling =
        real.resolveSibling(platform.packageName).resolve("bin").resolve(platform.binaryName)
    return (sequenceOf(sibling) +
            real.ancestors().map {
                it.resolve(
                    "node_modules/@axle-rs/${platform.packageName}/bin/${platform.binaryName}"
                )
            })
        .firstOrNull { Files.isRegularFile(it) }
}

fun locate(
    setting: String,
    root: Path,
    env: Map<String, String>,
    platform: Platform = Platform.current(),
): Path? {
    if (setting.isNotBlank()) return root.resolve(setting)
    env["AXLE_BINARY"]
        ?.takeIf { it.isNotBlank() }
        ?.let {
            return Path.of(it)
        }
    installed(root, platform)?.let {
        return it
    }
    val path = env["PATH"] ?: env["Path"] ?: ""
    return path
        .split(File.pathSeparatorChar)
        .filter { it.isNotBlank() }
        .map { Path.of(it, platform.binaryName) }
        .firstOrNull { Files.isRegularFile(it) }
}
