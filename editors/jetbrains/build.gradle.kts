import org.jetbrains.intellij.platform.gradle.TestFrameworkType

plugins {
    id("org.jetbrains.kotlin.jvm") version "2.5.0"
    id("org.jetbrains.intellij.platform") version "2.20.1"
    id("com.diffplug.spotless") version "8.12.0"
}

group = "dev.axlers"

version = providers.gradleProperty("pluginVersion").get()

repositories {
    mavenCentral()
    intellijPlatform {
        defaultRepositories()
    }
}

dependencies {
    intellijPlatform {
        intellijIdea(providers.gradleProperty("platformVersion"))
        bundledPlugin("com.intellij.modules.json")
        bundledPlugin("com.intellij.modules.jcef")
        testFramework(TestFrameworkType.Platform)
    }
    testImplementation("junit:junit:4.13.2")
}

object ChangeNotes {
    private fun inline(text: String): String =
        text
            .replace("&", "&amp;")
            .replace("<", "&lt;")
            .replace(">", "&gt;")
            .replace(Regex("""\*\*(.+?)\*\*"""), "<b>$1</b>")
            .replace(Regex("`([^`]+)`"), "<code>$1</code>")
            .replace(
                Regex("""\[([^\]]+)]\(/([^)]*)\)"""),
                """<a href="https://axlers.dev/$2">$1</a>""",
            )
            .replace(Regex("""\[([^\]]+)]\(([^)]+)\)"""), """<a href="$2">$1</a>""")

    fun html(changelog: String, version: String): String {
        val lines = changelog.lines()
        val start = lines.indexOf("## $version")
        if (start < 0)
            throw GradleException(
                "editors/vscode/CHANGELOG.md has no ## $version section for the plugin's change notes"
            )
        val end =
            lines
                .drop(start + 1)
                .indexOfFirst { it.startsWith("## ") }
                .let { if (it < 0) lines.size else start + 1 + it }
        val html = StringBuilder()
        var list = false
        for (line in lines.subList(start + 1, end).filter { it.isNotBlank() }) {
            val item = line.startsWith("- ")
            if (list && !item) html.append("</ul>")
            if (!list && item) html.append("<ul>")
            list = item
            when {
                item -> html.append("<li>").append(inline(line.removePrefix("- "))).append("</li>")
                line.startsWith("### ") ->
                    html.append("<h3>").append(inline(line.removePrefix("### "))).append("</h3>")
                else -> html.append("<p>").append(inline(line)).append("</p>")
            }
        }
        if (list) html.append("</ul>")
        return html.toString()
    }
}

intellijPlatform {
    instrumentCode = false
    pluginConfiguration {
        ideaVersion {
            sinceBuild = "263"
        }
        changeNotes =
            providers
                .fileContents(layout.projectDirectory.file("../vscode/CHANGELOG.md"))
                .asText
                .zip(providers.gradleProperty("pluginVersion"), ChangeNotes::html)
    }
    signing {
        certificateChain = providers.environmentVariable("JETBRAINS_CERTIFICATE_CHAIN")
        privateKey = providers.environmentVariable("JETBRAINS_PRIVATE_KEY")
        password = providers.environmentVariable("JETBRAINS_PRIVATE_KEY_PASSWORD")
    }
    publishing {
        token = providers.environmentVariable("JETBRAINS_MARKETPLACE_TOKEN")
    }
}

kotlin {
    jvmToolchain(25)
    compilerOptions {
        allWarningsAsErrors = true
    }
}

spotless {
    kotlin {
        target("src/**/*.kt")
        ktfmt("0.64").kotlinlangStyle().configure { it.setMaxWidth(100) }
    }
    kotlinGradle {
        target("*.gradle.kts")
        ktfmt("0.64").kotlinlangStyle().configure { it.setMaxWidth(100) }
    }
}

val axleBinary =
    providers
        .environmentVariable("AXLE_BINARY")
        .orElse(
            layout.projectDirectory
                .file(
                    "../../target/debug/axle${if (System.getProperty("os.name").startsWith("Windows")) ".exe" else ""}"
                )
                .asFile
                .absolutePath
        )

tasks.test {
    environment("AXLE_BINARY", axleBinary.get())
}
