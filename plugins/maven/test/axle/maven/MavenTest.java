package axle.maven;

import static axle.plugin.Check.equal;
import static axle.plugin.Check.fails;
import static axle.plugin.Check.that;

import axle.plugin.Check;
import axle.plugin.Files;
import axle.plugin.Json;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;

public final class MavenTest {

    private MavenTest() {}

    static String pom(String parent, String body) {
        return (
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n" +
            "<project xmlns=\"http://maven.apache.org/POM/4.0.0\">\n" +
            "  <modelVersion>4.0.0</modelVersion>\n" +
            (parent.isEmpty() ? "" : "  <parent>" + parent + "</parent>\n") +
            body +
            "</project>\n"
        );
    }

    static String dependency(String groupId, String artifactId) {
        return (
            "<dependency><groupId>" +
            groupId +
            "</groupId><artifactId>" +
            artifactId +
            "</artifactId><version>1.0</version></dependency>"
        );
    }

    static final String PARENT =
        "<groupId>com.acme</groupId><artifactId>parent</artifactId><version>1.0</version>";

    static Map<String, String> build() {
        return Map.of(
            "java/pom.xml",
            pom(
                "",
                PARENT +
                    "<packaging>pom</packaging><modules><module>api</module>" +
                    "<module>libs/core</module></modules>"
            ),
            "java/api/pom.xml",
            pom(
                PARENT,
                "<artifactId>api</artifactId><dependencies>" +
                    dependency("${project.groupId}", "core") +
                    dependency("org.junit", "junit") +
                    "</dependencies><dependencyManagement><dependencies>" +
                    dependency("com.acme", "tools") +
                    "</dependencies></dependencyManagement>"
            ),
            "java/libs/core/pom.xml",
            pom(
                PARENT + "<relativePath>../../pom.xml</relativePath>",
                "<artifactId>core</artifactId>"
            ),
            "java/libs/core/src/test/resources/sample/pom.xml",
            "<project",
            "java/mvnw",
            "",
            "java/mvnw.cmd",
            "",
            "tools/pom.xml",
            pom(
                "",
                "<groupId>com.acme</groupId><artifactId>tools</artifactId>" +
                    "<version>1.0</version>"
            ),
            "pom.xml",
            pom(
                "",
                "<groupId>com.acme</groupId><artifactId>everything</artifactId>" +
                    "<version>1.0</version><modules><module>tools</module></modules>"
            )
        );
    }

    static Maven started(Path root, Object settings) throws Exception {
        Maven maven = new Maven();
        maven.handle(
            "initialize",
            Json.object("protocol", 1, "root", root.toString(), "settings", settings)
        );
        return maven;
    }

    static String separated(String path) {
        return Files.WINDOWS ? path.replace('/', '\\') : path;
    }

    public static void main(String[] arguments) throws Exception {
        Check check = new Check();
        check.test("finds modules, their parents and the dependencies between them", () -> {
            Path root = check.repository(build());
            Object found = started(root, Map.of()).handle(
                "discover",
                Json.object("projects", List.of())
            );
            equal(
                "{\"projects\":[" +
                    "{\"name\":\"tools\",\"folder\":\"tools\",\"dependencies\":[],\"lockfile\":[]}," +
                    "{\"name\":\"parent\",\"folder\":\"java\",\"dependencies\":[],\"lockfile\":[]}," +
                    "{\"name\":\"api\",\"folder\":\"java/api\",\"dependencies\":[\"core\",\"parent\"],\"lockfile\":[]}," +
                    "{\"name\":\"core\",\"folder\":\"java/libs/core\",\"dependencies\":[\"parent\"],\"lockfile\":[]}" +
                    "],\"lockfiles\":[]}",
                Json.write(found)
            );
        });
        check.test("reaches a parent outside the modules through its relative path", () -> {
            Path root = check.repository(
                Map.of(
                    "app/pom.xml",
                    pom(
                        "<groupId>com.acme</groupId><artifactId>base</artifactId><version>1</version>" +
                            "<relativePath>../base</relativePath>",
                        "<artifactId>app</artifactId>"
                    ),
                    "base/pom.xml",
                    pom(
                        "",
                        "<groupId>com.acme</groupId><artifactId>base</artifactId><version>1</version>"
                    )
                )
            );
            List<Poms.Pom> poms = Poms.read(root);
            equal(
                List.of("app/pom.xml", "base/pom.xml"),
                poms.stream().map(Poms.Pom::file).toList()
            );
            equal("com.acme:app", poms.getFirst().coordinates().key());
            equal("base", poms.get(1).top());
        });
        check.test("runs goals through the wrapper for the module and what it needs", () -> {
            Path root = check.repository(build());
            Maven maven = started(root, Map.of());
            maven.handle("discover", Json.object("projects", List.of()));
            Object tasks = maven.handle(
                "tasks",
                Json.object(
                    "projects",
                    List.of(
                        Json.object("name", "api", "folder", "java/api"),
                        Json.object("name", "tools", "folder", "tools")
                    )
                )
            );
            List<?> listed = Json.array(Json.get(tasks, "tasks"));
            String wrapper = Files.WINDOWS ? "../mvnw.cmd" : "../mvnw";
            equal(
                separated(wrapper + " -f ../pom.xml -pl :api -am package -DskipTests"),
                Json.get(listed.get(0), "command")
            );
            equal(
                separated(wrapper + " -f ../pom.xml -pl :api -am test"),
                Json.get(listed.get(1), "command")
            );
            equal(
                separated("mvn -f ../pom.xml -pl :tools -am package -DskipTests"),
                Json.get(listed.get(2), "command")
            );
            equal(
                "{\"inputs\":[\"default\",\"^default\",\"{root}/java/pom.xml\",\"{root}/java/.mvn/**\"]," +
                    "\"env\":[\"MAVEN_ARGS\"],\"passThroughEnv\":[\"JAVA_HOME\",\"MAVEN_OPTS\",\"MAVEN_HOME\",\"M2_HOME\",\"MVNW_*\"]," +
                    "\"outputs\":[\"target/**\"]}",
                Json.write(Json.get(listed.get(0), "settings"))
            );
            equal(
                List.of("^test", "build"),
                Json.get(Json.get(listed.get(1), "settings"), "dependsOn")
            );
            equal(List.of(), Json.get(Json.get(listed.get(1), "settings"), "outputs"));
        });
        check.test("takes its goals from its settings", () -> {
            Path root = check.repository(build());
            Maven maven = started(
                root,
                Json.parse(
                    "{\"tasks\":{\"build\":false,\"verify\":{\"run\":\"verify -Pci\",\"cache\":false}}}"
                )
            );
            maven.handle("discover", Json.object("projects", List.of()));
            Object tasks = maven.handle(
                "tasks",
                Json.object(
                    "projects",
                    List.of(Json.object("name", "core", "folder", "java/libs/core"))
                )
            );
            List<?> listed = Json.array(Json.get(tasks, "tasks"));
            String wrapper = Files.WINDOWS ? "../../mvnw.cmd" : "../../mvnw";
            equal(
                separated(wrapper + " -f ../../pom.xml -pl :core -am verify -Pci"),
                Json.get(listed.get(1), "command")
            );
            equal(null, Json.get(Json.get(listed.get(0), "settings"), "dependsOn"));
            equal(false, Json.get(Json.get(listed.get(1), "settings"), "cache"));
            equal(
                "[\"default\",\"^default\",\"{root}/java/libs/pom.xml\",\"{root}/java/pom.xml\",\"{root}/java/.mvn/**\"]",
                Json.write(Json.get(Json.get(listed.get(1), "settings"), "inputs"))
            );
        });
        check.test("names the pom it can't read and refuses doctypes", () -> {
            Path broken = check.repository(Map.of("app/pom.xml", "<project>"));
            that(
                fails(() -> Poms.read(broken)).startsWith("app/pom.xml has a mistake: "),
                "the file is named"
            );
            Path doctype = check.repository(
                Map.of(
                    "app/pom.xml",
                    "<?xml version=\"1.0\"?><!DOCTYPE project [<!ENTITY x SYSTEM \"file:///etc/passwd\">]><project><artifactId>&x;</artifactId></project>"
                )
            );
            that(fails(() -> Poms.read(doctype)).contains("DOCTYPE"), "a doctype is refused");
            Path nameless = check.repository(Map.of("app/pom.xml", pom("", "")));
            equal("app/pom.xml has no artifactId", fails(() -> Poms.read(nameless)));
        });
        check.test("speaks the protocol on standard input and output", () -> {
            Path root = check.repository(
                Map.of(
                    "café/app/pom.xml",
                    pom("", "<groupId>g</groupId><artifactId>app</artifactId><version>1</version>")
                )
            );
            Check.git(root, "init", "--quiet");
            List<String> answers = Check.talk(
                "src/axle/maven/Main.java",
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
                    Json.object("jsonrpc", "2.0", "id", 3, "method", "shutdown"),
                    Json.object("jsonrpc", "2.0", "method", "exit")
                )
            );
            equal(
                "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"protocol\":1,\"capabilities\":[\"discover\",\"tasks\"]," +
                    "\"watch\":[\"**/pom.xml\",\"**/mvnw\",\"**/mvnw.cmd\",\"**/.gitignore\"]}}",
                answers.get(0)
            );
            equal(
                "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"projects\":[{\"name\":\"app\",\"folder\":\"app\"," +
                    "\"dependencies\":[],\"lockfile\":[]}],\"lockfiles\":[]}}",
                answers.get(1)
            );
            equal("{\"jsonrpc\":\"2.0\",\"id\":3,\"result\":null}", answers.get(2));
            equal(3, answers.size());
        });
        check.finish();
    }
}
