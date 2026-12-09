package axle.gradle;

import static axle.plugin.Check.equal;

import axle.plugin.Check;
import axle.plugin.Files;
import axle.plugin.Json;
import axle.plugin.Plugin.Version;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;

public final class GradleTest {

    private GradleTest() {}

    static final String SETTINGS = """
    pluginManagement {
        repositories { maven { url = uri("https://example.com/maven") } }
    }
    includeBuild("build-logic")
    rootProject.name = "shop"
    // include(":ghost")
    include(":app",
        ":libs:core", /* include(":phantom") */ "libs:util")
    include("legacy")
    project(":legacy").projectDir = file("old/legacy")
    """;

    static Map<String, String> build() {
        return Map.ofEntries(
            Map.entry("java/settings.gradle.kts", SETTINGS),
            Map.entry("java/build.gradle.kts", ""),
            Map.entry("java/gradlew", ""),
            Map.entry("java/gradlew.bat", ""),
            Map.entry("java/build-logic/settings.gradle.kts", "include(\":plugins\")\n"),
            Map.entry(
                "java/app/build.gradle.kts",
                """
                dependencies {
                    implementation(project(":libs:core"))
                    implementation(projects.libs.util)
                    implementation(project(path = ":legacy", configuration = "default"))
                    // implementation(project(":app"))
                }
                """
            ),
            Map.entry(
                "java/app/gradle.lockfile",
                """
                # This is a Gradle generated file for dependency locking.
                com.google.guava:guava:33.0.0-jre=compileClasspath,runtimeClasspath
                empty=annotationProcessor
                """
            ),
            Map.entry("java/libs/core/build.gradle", ""),
            Map.entry(
                "java/libs/util/build.gradle.kts",
                "dependencies { api(project(\":libs:core\")) }\n"
            ),
            Map.entry(
                "java/old/legacy/build.gradle",
                "dependencies { implementation project(path: ':libs:core') }\n"
            ),
            Map.entry("kotlin/settings.gradle", "include 'web-app',\n    'admin'\n"),
            Map.entry(
                "kotlin/web-app/build.gradle",
                "dependencies { implementation projects.admin }\n"
            ),
            Map.entry("kotlin/admin/build.gradle", "")
        );
    }

    static Gradle started(Path root, Object settings) throws Exception {
        Gradle gradle = new Gradle();
        gradle.handle(
            "initialize",
            Json.object("protocol", 1, "root", root.toString(), "settings", settings)
        );
        return gradle;
    }

    static String separated(String path) {
        return Files.WINDOWS ? path.replace('/', '\\').replace("gradlew ", "gradlew.bat ") : path;
    }

    public static void main(String[] arguments) throws Exception {
        Check check = new Check();
        check.test("reads the projects a settings file includes", () -> {
            equal(
                List.of(":app", ":libs:core", ":libs:util", ":legacy"),
                Builds.included(Builds.withoutComments(SETTINGS))
            );
            equal(List.of(":a", ":b"), Builds.included("include 'a',\n  ':b'\ninclude\n"));
            equal("libs.myUtil", Builds.accessor(":libs:my-util"));
            equal(
                List.of(new Version("com.google.guava:guava", "33.0.0-jre")),
                Builds.locked("# x\ncom.google.guava:guava:33.0.0-jre=compileClasspath\nempty=\n")
            );
        });
        check.test("finds projects and the dependencies their build files name", () -> {
            Path root = check.repository(build());
            Object found = started(root, Map.of()).handle(
                "discover",
                Json.object("projects", List.of())
            );
            equal(
                "{\"projects\":[" +
                    "{\"name\":\"shop\",\"folder\":\"java\",\"dependencies\":[],\"lockfile\":[]}," +
                    "{\"name\":\"app\",\"folder\":\"java/app\",\"dependencies\":[\"core\",\"legacy\",\"util\"]," +
                    "\"lockfile\":[{\"name\":\"com.google.guava:guava\",\"version\":\"33.0.0-jre\"}]}," +
                    "{\"name\":\"core\",\"folder\":\"java/libs/core\",\"dependencies\":[],\"lockfile\":[]}," +
                    "{\"name\":\"util\",\"folder\":\"java/libs/util\",\"dependencies\":[\"core\"],\"lockfile\":[]}," +
                    "{\"name\":\"legacy\",\"folder\":\"java/old/legacy\",\"dependencies\":[\"core\"],\"lockfile\":[]}," +
                    "{\"name\":\"kotlin\",\"folder\":\"kotlin\",\"dependencies\":[],\"lockfile\":[]}," +
                    "{\"name\":\"web-app\",\"folder\":\"kotlin/web-app\",\"dependencies\":[\"admin\"],\"lockfile\":[]}," +
                    "{\"name\":\"admin\",\"folder\":\"kotlin/admin\",\"dependencies\":[],\"lockfile\":[]}" +
                    "],\"lockfiles\":[\"java/app/gradle.lockfile\"]}",
                Json.write(found)
            );
        });
        check.test("runs tasks through the wrapper by their project's path", () -> {
            Path root = check.repository(build());
            Gradle gradle = started(
                root,
                Json.parse("{\"tasks\":{\"test\":false,\"lint\":\"check --info\"}}")
            );
            gradle.handle("discover", Json.object("projects", List.of()));
            Object tasks = gradle.handle(
                "tasks",
                Json.object(
                    "projects",
                    List.of(
                        Json.object("name", "shop", "folder", "java"),
                        Json.object("name", "legacy", "folder", "java/old/legacy"),
                        Json.object("name", "admin", "folder", "kotlin/admin")
                    )
                )
            );
            List<?> listed = Json.array(Json.get(tasks, "tasks"));
            List<Object> commands = listed
                .stream()
                .map(task -> Json.get(task, "command"))
                .toList();
            equal(
                List.of(
                    separated(Files.WINDOWS ? "gradlew :assemble" : "./gradlew :assemble"),
                    separated(Files.WINDOWS ? "gradlew :check --info" : "./gradlew :check --info"),
                    separated("../../gradlew :legacy:assemble"),
                    separated("../../gradlew :legacy:check --info"),
                    "gradle :admin:assemble",
                    "gradle :admin:check --info"
                ),
                commands
            );
            equal(
                "{\"inputs\":[\"default\",\"^default\",\"{root}/java/settings.gradle*\",\"{root}/java/build.gradle*\"," +
                    "\"{root}/java/gradle.properties\",\"{root}/java/gradle/*.versions.toml\"," +
                    "\"{root}/java/gradle/wrapper/gradle-wrapper.properties\",\"{root}/java/buildSrc/**\"," +
                    "\"{root}/java/build-logic/**\"],\"outputs\":[],\"env\":[\"ORG_GRADLE_PROJECT_*\"]," +
                    "\"passThroughEnv\":[\"JAVA_HOME\",\"GRADLE_USER_HOME\",\"GRADLE_OPTS\",\"JAVA_OPTS\"]}",
                Json.write(Json.get(listed.get(2), "settings"))
            );
        });
        check.test("speaks the protocol on standard input and output", () -> {
            Path root = check.repository(
                Map.of("café/settings.gradle", "include 'app'\n", "café/app/build.gradle", "")
            );
            Check.git(root, "init", "--quiet");
            List<String> answers = Check.talk(
                "src/axle/gradle/Main.java",
                List.of(
                    Json.object(
                        "jsonrpc",
                        "2.0",
                        "id",
                        1,
                        "method",
                        "initialize",
                        "params",
                        Json.object(
                            "protocol",
                            1,
                            "axle",
                            "0",
                            "root",
                            root.resolve("café").toString(),
                            "settings",
                            Map.of()
                        )
                    ),
                    Json.object(
                        "jsonrpc",
                        "2.0",
                        "id",
                        2,
                        "method",
                        "discover",
                        "params",
                        Json.object("projects", List.of())
                    ),
                    Json.object("jsonrpc", "2.0", "method", "exit")
                )
            );
            equal(
                "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"projects\":[{\"name\":\"app\",\"folder\":\"app\"," +
                    "\"dependencies\":[],\"lockfile\":[]}],\"lockfiles\":[]}}",
                answers.get(1)
            );
            equal(2, answers.size());
        });
        check.finish();
    }
}
