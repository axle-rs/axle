export const build = (name: string, group: string, app: boolean) => ({
    'settings.gradle.kts': `rootProject.name = "${name}"\n`,
    'gradle.properties': 'org.gradle.configuration-cache=true\n',
    'build.gradle.kts': `plugins {
    ${app ? 'application' : '`java-library`'}
}

group = "${group}"
version = "0.1.0"

repositories {
    mavenCentral()
}

java {
    toolchain {
        languageVersion = JavaLanguageVersion.of(25)
    }
}

dependencies {
    testImplementation(platform("org.junit:junit-bom:6.1.3"))
    testImplementation("org.junit.jupiter:junit-jupiter")
    testRuntimeOnly("org.junit.platform:junit-platform-launcher")
}
${app ? `\napplication {\n    mainClass = "${group}.App"\n}\n` : ''}
tasks.test {
    useJUnitPlatform()
}
`,
    'README.md': `# ${name}\n\nRun \`gradle wrapper\` once to add the Gradle wrapper, then \`./gradlew build\`.\n`,
    '.gitignore': '.gradle/\nbuild/\n',
})
