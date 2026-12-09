package axle.maven;

import axle.plugin.Files;
import axle.plugin.Plugin;
import java.io.IOException;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

final class Maven extends Plugin {

    private static final List<String> WATCH = List.of(
        "**/pom.xml",
        "**/mvnw",
        "**/mvnw.cmd",
        "**/.gitignore"
    );
    private static final List<String> ENV = List.of("MAVEN_ARGS");
    private static final List<String> PASS_THROUGH_ENV = List.of(
        "JAVA_HOME",
        "MAVEN_OPTS",
        "MAVEN_HOME",
        "M2_HOME",
        "MVNW_*"
    );

    private final Map<String, Poms.Pom> poms = new HashMap<>();

    @Override
    protected String tool() {
        return "Maven";
    }

    @Override
    protected String example() {
        return "verify -Pci";
    }

    @Override
    protected Map<String, String> defaults() {
        Map<String, String> defaults = new LinkedHashMap<>();
        defaults.put("build", "package -DskipTests");
        defaults.put("test", "test");
        return defaults;
    }

    @Override
    protected List<String> watch() {
        return WATCH;
    }

    @Override
    protected List<Project> projects() throws IOException {
        List<Poms.Pom> read = Poms.read(root);
        Map<String, String> names = new HashMap<>();
        for (Poms.Pom pom : read) {
            names.put(pom.coordinates().key(), pom.coordinates().artifactId());
        }
        poms.clear();
        List<Project> projects = new ArrayList<>();
        for (Poms.Pom pom : read) {
            poms.put(pom.folder(), pom);
            List<String> dependencies = new ArrayList<>();
            List<Poms.Coordinates> wanted = new ArrayList<>(pom.dependencies());
            if (pom.parent() != null) {
                wanted.add(pom.parent());
            }
            for (Poms.Coordinates coordinates : wanted) {
                String name = names.get(coordinates.key());
                if (name != null) {
                    dependencies.add(name);
                }
            }
            projects.add(
                new Project(
                    pom.coordinates().artifactId(),
                    pom.folder(),
                    dependencies,
                    List.of(),
                    null
                )
            );
        }
        return projects;
    }

    @Override
    protected String command(Project project, Task task) {
        Poms.Pom pom = poms.get(project.folder());
        String wrapper = Files.WINDOWS ? "mvnw.cmd" : "mvnw";
        String maven = Files.exists(root, Files.join(pom.top(), wrapper))
            ? Files.path(pom.folder(), pom.top(), wrapper)
            : "mvn";
        return (
            maven +
            " -f " +
            Files.path(pom.folder(), pom.top(), Poms.MANIFEST) +
            " -pl :" +
            project.name() +
            " -am " +
            task.run()
        );
    }

    @Override
    protected Map<String, Object> settings(Project project, Task task) {
        Poms.Pom pom = poms.get(project.folder());
        List<String> inputs = new ArrayList<>(List.of("default", "^default"));
        String folder = project.folder();
        while (!folder.equals(pom.top()) && Files.inside(folder, pom.top())) {
            folder = Files.parent(folder);
            inputs.add("{root}/" + Files.join(folder, Poms.MANIFEST));
        }
        if (!Files.inside(project.folder(), pom.top())) {
            inputs.add("{root}/" + Files.join(pom.top(), Poms.MANIFEST));
        }
        inputs.add("{root}/" + Files.join(pom.top(), ".mvn/**"));
        Map<String, Object> settings = new LinkedHashMap<>();
        settings.put("inputs", inputs);
        settings.put("env", ENV);
        settings.put("passThroughEnv", PASS_THROUGH_ENV);
        if (task.name().equals("build")) {
            settings.put("outputs", List.of("target/**"));
        }
        if (task.name().equals("test")) {
            if (tasks.stream().anyMatch(other -> other.name().equals("build"))) {
                settings.put("dependsOn", List.of("^test", "build"));
            }
            settings.put("outputs", List.of());
        }
        return settings;
    }
}
