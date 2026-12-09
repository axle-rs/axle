package dev.axlers.axle

enum class Manager(val command: String, val oneOff: List<String>) {
    PNPM("pnpm", listOf("pnpm", "dlx", "@axle-rs/axle", "init")),
    NPM("npm", listOf("npx", "--yes", "@axle-rs/axle", "init")),
    YARN("yarn", listOf("yarn", "dlx", "@axle-rs/axle", "init")),
    BUN("bun", listOf("bunx", "@axle-rs/axle", "init")),
}

private val LOCKFILES =
    listOf(
        "pnpm-lock.yaml" to Manager.PNPM,
        "bun.lock" to Manager.BUN,
        "bun.lockb" to Manager.BUN,
        "yarn.lock" to Manager.YARN,
        "package-lock.json" to Manager.NPM,
    )

private val FIELDS = listOf("dependencies", "devDependencies", "optionalDependencies")

data class Manifest(
    val packageManager: String? = null,
    val dependencies: Map<String, String>? = null,
    val devDependencies: Map<String, String>? = null,
    val optionalDependencies: Map<String, String>? = null,
) {
    fun field(name: String): Map<String, String>? =
        when (name) {
            "dependencies" -> dependencies
            "devDependencies" -> devDependencies
            else -> optionalDependencies
        }
}

fun packageManager(manifest: Manifest, files: List<String>): Manager {
    val named = manifest.packageManager?.substringBefore('@')
    return Manager.entries.find { it.command == named }
        ?: LOCKFILES.find { (file) -> file in files }?.second
        ?: Manager.NPM
}

fun needsSetup(manifest: Manifest?, files: List<String>): Boolean {
    if (manifest == null || "axle.toml" in files) return false
    return FIELDS.none { manifest.field(it)?.containsKey("@axle-rs/axle") == true }
}

fun steps(manager: Manager, binary: String?): List<List<String>> {
    val init = if (binary != null) listOf(binary, "init") else manager.oneOff
    return listOf(init, listOf(manager.command, "install"))
}
