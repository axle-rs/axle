package axle.plugin;

import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;
import java.util.stream.Collectors;

public abstract class Plugin implements Rpc.Handler {

    public record Task(String name, String run, Map<String, Object> settings) {
        public String first() {
            return run.split(" ", 2)[0];
        }

        public String rest() {
            String[] parts = run.split(" ", 2);
            return parts.length > 1 ? " " + parts[1] : "";
        }
    }

    public record Version(String name, String version) {}

    public record Project(
        String name,
        String folder,
        List<String> dependencies,
        List<Version> lockfile,
        String lockfileName
    ) {}

    private static final String PROTOCOL = "1";

    protected Path root = Path.of("");
    protected List<Task> tasks = List.of();
    private final Map<String, Project> found = new LinkedHashMap<>();

    protected abstract String tool();

    protected abstract String example();

    protected abstract Map<String, String> defaults();

    protected abstract List<String> watch();

    protected abstract List<Project> projects() throws Exception;

    protected abstract String command(Project project, Task task);

    protected abstract Map<String, Object> settings(Project project, Task task);

    @Override
    public Object handle(String method, Object params) throws Exception {
        return switch (method) {
            case "initialize" -> initialize(params);
            case "discover" -> discover(params);
            case "tasks" -> tasks(params);
            case "shutdown" -> null;
            default -> Rpc.UNKNOWN;
        };
    }

    public List<Task> tasksFrom(Object settings) {
        Object tasks = Json.get(settings, "tasks");
        if (tasks != null && !(tasks instanceof Map<?, ?>)) {
            throw new IllegalArgumentException(
                "tasks in its settings has to be a table of task names"
            );
        }
        Map<String, Object> given = new TreeMap<>();
        if (tasks instanceof Map<?, ?> table) {
            table.forEach((name, task) -> given.put((String) name, task));
        }
        Set<String> chosen = new LinkedHashSet<>(defaults().keySet());
        chosen.addAll(given.keySet());
        List<Task> found = new ArrayList<>();
        for (String name : chosen) {
            Object fallback = defaults().get(name);
            Object task = given.getOrDefault(name, fallback);
            if (Boolean.FALSE.equals(task)) {
                continue;
            }
            String run = Json.string(task);
            Map<String, Object> taskSettings = new LinkedHashMap<>();
            if (task instanceof Map<?, ?> table) {
                table.forEach((key, value) -> taskSettings.put((String) key, value));
                run = Json.string(
                    taskSettings.containsKey("run") ? taskSettings.remove("run") : fallback
                );
            }
            if (run == null || run.isBlank()) {
                throw new IllegalArgumentException(
                    "the task " +
                        name +
                        " in its settings has to be a " +
                        tool() +
                        " command such as \"" +
                        example() +
                        "\", a table with one in run, or false"
                );
            }
            found.add(new Task(name, run.strip(), taskSettings));
        }
        return found;
    }

    private Object initialize(Object params) {
        String folder = Json.string(Json.get(params, "root"));
        if (folder == null) {
            throw new IllegalArgumentException("initialize has no root");
        }
        root = Path.of(folder);
        tasks = tasksFrom(Json.get(params, "settings"));
        return Json.object(
            "protocol",
            new Json.Number(PROTOCOL),
            "capabilities",
            List.of("discover", "tasks"),
            "watch",
            watch()
        );
    }

    private static List<Map<?, ?>> known(Object params) {
        return Json.array(Json.get(params, "projects"))
            .stream()
            .<Map<?, ?>>mapMulti((project, keep) -> {
                if (project instanceof Map<?, ?> known) {
                    keep.accept(known);
                }
            })
            .toList();
    }

    private Object discover(Object params) throws Exception {
        Set<Object> taken = known(params)
            .stream()
            .map(project -> project.get("folder"))
            .collect(Collectors.toSet());
        List<Project> projects = projects()
            .stream()
            .filter(project -> !project.folder().isEmpty() && !taken.contains(project.folder()))
            .toList();
        Set<String> names = projects.stream().map(Project::name).collect(Collectors.toSet());
        found.clear();
        List<Object> answered = new ArrayList<>();
        Set<String> lockfiles = new TreeSet<>();
        for (Project project : projects) {
            found.put(project.folder(), project);
            if (project.lockfileName() != null && Files.exists(root, project.lockfileName())) {
                lockfiles.add(project.lockfileName());
            }
            answered.add(
                Json.object(
                    "name",
                    project.name(),
                    "folder",
                    project.folder(),
                    "dependencies",
                    project
                        .dependencies()
                        .stream()
                        .filter(name -> names.contains(name) && !name.equals(project.name()))
                        .collect(Collectors.toCollection(TreeSet::new)),
                    "lockfile",
                    project
                        .lockfile()
                        .stream()
                        .map(version ->
                            Json.object("name", version.name(), "version", version.version())
                        )
                        .toList()
                )
            );
        }
        return Json.object("projects", answered, "lockfiles", lockfiles);
    }

    private Object tasks(Object params) {
        List<Object> answered = new ArrayList<>();
        for (Map<?, ?> known : known(params)) {
            Project project = found.get(known.get("folder"));
            if (project == null) {
                continue;
            }
            for (Task task : tasks) {
                Map<String, Object> settings = new LinkedHashMap<>(settings(project, task));
                settings.putAll(task.settings());
                answered.add(
                    Json.object(
                        "project",
                        project.name(),
                        "name",
                        task.name(),
                        "command",
                        command(project, task),
                        "settings",
                        settings
                    )
                );
            }
        }
        return Json.object("tasks", answered);
    }
}
