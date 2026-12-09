package axle.plugin;

import static axle.plugin.Check.equal;
import static axle.plugin.Check.fails;
import static axle.plugin.Check.that;

import java.io.BufferedReader;
import java.io.StringReader;
import java.io.StringWriter;
import java.nio.file.Path;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

public final class SharedTest {

    private SharedTest() {}

    static final class Sample extends Plugin {

        @Override
        protected String tool() {
            return "Sample";
        }

        @Override
        protected String example() {
            return "check --all";
        }

        @Override
        protected Map<String, String> defaults() {
            Map<String, String> defaults = new LinkedHashMap<>();
            defaults.put("build", "assemble");
            defaults.put("test", "test");
            return defaults;
        }

        @Override
        protected List<String> watch() {
            return List.of("**/sample.txt");
        }

        @Override
        protected List<Project> projects() {
            return List.of(
                new Project("root", "", List.of(), List.of(), null),
                new Project(
                    "api",
                    "apps/api",
                    List.of("core", "web", "api"),
                    List.of(new Version("g:x", "1.0")),
                    "apps/api/sample.lock"
                ),
                new Project("core", "libs/core", List.of(), List.of(), "libs/core/sample.lock"),
                new Project("web", "apps/web", List.of(), List.of(), null)
            );
        }

        @Override
        protected String command(Project project, Task task) {
            return "sample " + project.name() + ":" + task.first() + task.rest();
        }

        @Override
        protected Map<String, Object> settings(Project project, Task task) {
            return Json.object("outputs", List.of(), "inputs", List.of("default"));
        }
    }

    private static String serve(String input) throws Exception {
        StringWriter output = new StringWriter();
        Rpc.serve(
            new BufferedReader(new StringReader(input)),
            output,
            (method, params) ->
                switch (method) {
                    case "echo" -> params;
                    case "fail" -> throw new IllegalArgumentException("it broke");
                    default -> Rpc.UNKNOWN;
                }
        );
        return output.toString();
    }

    public static void main(String[] arguments) throws Exception {
        Check check = new Check();
        check.test("reads and writes every kind of value", () -> {
            Object value = Json.parse(
                " {\"a\":[1,-2.5e3,true,false,null],\"b\":\"x\\\"y\\\\z\\n\\u00e9\\ud83d\\ude00\",\"c\":{}} "
            );
            equal("x\"y\\z\né😀", Json.get(value, "b"));
            equal(
                "{\"a\":[1,-2.5e3,true,false,null],\"b\":\"x\\\"y\\\\z\\né😀\",\"c\":{}}",
                Json.write(value)
            );
            equal("\"a\\u0001b\\t\"", Json.write("a\u0001b\t"));
        });
        check.test("refuses what is not JSON", () -> {
            for (String text : List.of(
                "",
                "{",
                "[1,",
                "{\"a\" 1}",
                "nul",
                "\"open",
                "1 2",
                "{1:2}",
                "\"\\u12\""
            )) {
                fails(() -> Json.parse(text));
            }
        });
        check.test("answers each request on its own line", () -> {
            String input = String.join(
                "\n",
                "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"echo\",\"params\":[\"é\"]}",
                "",
                "{\"jsonrpc\":\"2.0\",\"method\":\"echo\"}",
                "{\"jsonrpc\":\"2.0\",\"id\":\"two\",\"method\":\"fail\"}",
                "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"dependencies\"}",
                "{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":[\"echo\"]}",
                "[1,2]",
                "not json",
                "{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}",
                "{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"echo\"}"
            );
            equal(
                String.join(
                    "\n",
                    "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":[\"é\"]}",
                    "{\"jsonrpc\":\"2.0\",\"id\":\"two\",\"error\":{\"code\":-32000,\"message\":\"it broke\"}}",
                    "{\"jsonrpc\":\"2.0\",\"id\":3,\"error\":{\"code\":-32601,\"message\":\"the plugin can't answer dependencies\"}}",
                    "{\"jsonrpc\":\"2.0\",\"id\":4,\"error\":{\"code\":-32601,\"message\":\"the plugin can't answer that\"}}",
                    "{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{\"code\":-32600,\"message\":\"the message is not an object\"}}",
                    "{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{\"code\":-32700,\"message\":\"the line is not JSON\"}}",
                    ""
                ),
                serve(input)
            );
        });
        check.test("works with folders relative to the root", () -> {
            equal("pom.xml", Files.join("", "pom.xml"));
            equal("java/app", Files.parent("java/app/pom.xml"));
            equal("", Files.parent("java"));
            that(
                Files.inside("java/app", "java") && Files.inside("java", ""),
                "folders are inside"
            );
            that(!Files.inside("java-old/app", "java"), "a sibling isn't inside");
            equal("java/core", Files.normalize("java/app/../core/./"));
            equal("../lib", Files.normalize("../lib"));
            String separator = Files.WINDOWS ? "\\" : "/";
            equal(
                String.join(separator, "..", "..", "mvnw"),
                Files.path("java/apps/api", "java", "mvnw")
            );
            equal(String.join(separator, "..", "tools", "x"), Files.path("apps", "tools", "x"));
            equal(Files.WINDOWS ? "pom.xml" : "./pom.xml", Files.path("java", "java", "pom.xml"));
            equal(
                String.join(separator, "\"..", "my build", "w\""),
                Files.path("a", "my build", "w")
            );
        });
        check.test("finds files by name leaving out what git ignores", () -> {
            Path root = check.repository(
                Map.of(
                    ".gitignore",
                    "vendor/\n",
                    "pom.xml",
                    "",
                    "app/pom.xml",
                    "",
                    "app/target/classes/pom.xml",
                    "",
                    "app/build/x/pom.xml",
                    "",
                    "vendor/lib/pom.xml",
                    "",
                    "web/node_modules/x/pom.xml",
                    ""
                )
            );
            equal(
                List.of("app/pom.xml", "pom.xml", "vendor/lib/pom.xml"),
                Files.listed(root, java.util.Set.of("pom.xml"))
            );
            Check.git(root, "init", "--quiet");
            equal(
                List.of("app/pom.xml", "pom.xml"),
                Files.listed(root, java.util.Set.of("pom.xml"))
            );
        });
        check.test("finds projects and adds their tasks", () -> {
            Path root = check.repository(Map.of("libs/core/sample.lock", ""));
            Sample sample = new Sample();
            sample.handle(
                "initialize",
                Json.object("protocol", 1, "root", root.toString(), "settings", Map.of())
            );
            Object discovered = sample.handle(
                "discover",
                Json.object("projects", List.of(Json.object("name", "web", "folder", "apps/web")))
            );
            equal(
                "{\"projects\":[{\"name\":\"api\",\"folder\":\"apps/api\",\"dependencies\":[\"core\"],\"lockfile\":[{\"name\":\"g:x\",\"version\":\"1.0\"}]}," +
                    "{\"name\":\"core\",\"folder\":\"libs/core\",\"dependencies\":[],\"lockfile\":[]}],\"lockfiles\":[\"libs/core/sample.lock\"]}",
                Json.write(discovered)
            );
            Object tasks = sample.handle(
                "tasks",
                Json.object(
                    "projects",
                    List.of(
                        Json.object("name", "web", "folder", "apps/web"),
                        Json.object("name", "core", "folder", "libs/core")
                    )
                )
            );
            equal(
                "{\"tasks\":[{\"project\":\"core\",\"name\":\"build\",\"command\":\"sample core:assemble\",\"settings\":{\"outputs\":[],\"inputs\":[\"default\"]}}," +
                    "{\"project\":\"core\",\"name\":\"test\",\"command\":\"sample core:test\",\"settings\":{\"outputs\":[],\"inputs\":[\"default\"]}}]}",
                Json.write(tasks)
            );
            equal(Rpc.UNKNOWN, sample.handle("dependencies", null));
            equal(null, sample.handle("shutdown", null));
        });
        check.test("takes its tasks from its settings", () -> {
            List<Plugin.Task> tasks = new Sample().tasksFrom(
                Json.parse(
                    "{\"tasks\":{\"build\":false,\"test\":{\"cache\":false},\"lint\":\"check --info\",\"docs\":{\"run\":\" javadoc \",\"outputs\":[\"build/docs/**\"]}}}"
                )
            );
            equal(
                List.of(
                    new Plugin.Task("test", "test", Map.of("cache", false)),
                    new Plugin.Task("docs", "javadoc", Map.of("outputs", List.of("build/docs/**"))),
                    new Plugin.Task("lint", "check --info", Map.of())
                ),
                tasks
            );
            equal(" --info", tasks.get(2).rest());
            equal("", tasks.get(0).rest());
        });
        check.test("refuses settings it cannot use", () -> {
            Sample sample = new Sample();
            equal(
                "tasks in its settings has to be a table of task names",
                fails(() -> sample.tasksFrom(Json.parse("{\"tasks\":[]}")))
            );
            equal(
                "the task test in its settings has to be a Sample command such as \"check --all\", a table with one in run, or false",
                fails(() -> sample.tasksFrom(Json.parse("{\"tasks\":{\"test\":3}}")))
            );
            fails(() -> sample.tasksFrom(Json.parse("{\"tasks\":{\"docs\":{\"cache\":false}}}")));
            fails(() -> sample.tasksFrom(Json.parse("{\"tasks\":{\"docs\":\" \"}}")));
            equal("initialize has no root", fails(() -> sample.handle("initialize", Map.of())));
        });
        check.finish();
    }
}
