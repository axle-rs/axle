package axle.gradle;

import axle.plugin.Files;
import axle.plugin.Plugin;
import java.io.IOException;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

final class Gradle extends Plugin {

    private static final List<String> WATCH = List.of(
        "**/settings.gradle",
        "**/settings.gradle.kts",
        "**/build.gradle",
        "**/build.gradle.kts",
        "**/gradlew",
        "**/gradlew.bat",
        "**/gradle.lockfile",
        "**/libs.versions.toml",
        "**/.gitignore"
    );
    private static final List<String> BUILD_INPUTS = List.of(
        "settings.gradle*",
        "build.gradle*",
        "gradle.properties",
        "gradle/*.versions.toml",
        "gradle/wrapper/gradle-wrapper.properties",
        "buildSrc/**",
        "build-logic/**"
    );
    private static final List<String> ENV = List.of("ORG_GRADLE_PROJECT_*");
    private static final List<String> PASS_THROUGH_ENV = List.of(
        "JAVA_HOME",
        "GRADLE_USER_HOME",
        "GRADLE_OPTS",
        "JAVA_OPTS"
    );

    private final Map<String, Builds.GradleProject> found = new HashMap<>();

    @Override
    protected String tool() {
        return "Gradle";
    }

    @Override
    protected String example() {
        return "check --info";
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
        return WATCH;
    }

    @Override
    protected List<Project> projects() throws IOException {
        List<Builds.GradleProject> read = Builds.read(root);
        Map<String, String> names = new HashMap<>();
        for (Builds.GradleProject project : read) {
            names.put(project.build() + project.path(), project.name());
        }
        found.clear();
        List<Project> projects = new ArrayList<>();
        for (Builds.GradleProject project : read) {
            found.put(project.folder(), project);
            List<String> dependencies = project
                .dependencies()
                .stream()
                .map(path -> names.get(project.build() + path))
                .filter(name -> name != null)
                .toList();
            String lockfile = Files.join(project.folder(), Builds.LOCKFILE);
            projects.add(
                new Project(
                    project.name(),
                    project.folder(),
                    dependencies,
                    project.lockfile(),
                    lockfile
                )
            );
        }
        return projects;
    }

    @Override
    protected String command(Project project, Task task) {
        Builds.GradleProject gradle = found.get(project.folder());
        String wrapper = Files.WINDOWS ? "gradlew.bat" : "gradlew";
        String program = Files.exists(root, Files.join(gradle.build(), wrapper))
            ? Files.path(gradle.folder(), gradle.build(), wrapper)
            : "gradle";
        String path = gradle.path().equals(":") ? "" : gradle.path();
        return program + " " + path + ":" + task.first() + task.rest();
    }

    @Override
    protected Map<String, Object> settings(Project project, Task task) {
        String build = found.get(project.folder()).build();
        List<String> inputs = new ArrayList<>(List.of("default", "^default"));
        for (String input : BUILD_INPUTS) {
            inputs.add("{root}/" + Files.join(build, input));
        }
        Map<String, Object> settings = new LinkedHashMap<>();
        settings.put("inputs", inputs);
        settings.put("outputs", List.of());
        settings.put("env", ENV);
        settings.put("passThroughEnv", PASS_THROUGH_ENV);
        return settings;
    }
}
