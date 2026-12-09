using System.Text.Json.Nodes;

namespace Axle.Plugin.Dotnet;

public sealed record PluginTask(string Name, string Run, JsonObject Settings)
{
    public string Command(string projectFile)
    {
        var parts = Run.Split(' ', 2);
        var file = projectFile.Contains(' ') ? $"\"{projectFile}\"" : projectFile;
        var place = parts[0] == "watch" ? $"--project {file}" : file;
        return $"dotnet {parts[0]} {place} {(parts.Length > 1 ? parts[1] : "")}".TrimEnd();
    }
}

public sealed class Plugin
{
    const string TestTask = "test";
    const string DevTask = "dev";
    static readonly string[] Watch =
    [
        "**/*.csproj",
        "**/*.fsproj",
        "**/*.sln",
        "**/*.slnx",
        "**/packages.lock.json",
        "**/.gitignore",
    ];
    static readonly (string Name, string Run, string Settings)[] Defaults =
    [
        ("build", "build", """{"outputs":["bin/**","obj/**"],"dependsOn":["^build"]}"""),
        (TestTask, "test --no-build", """{"outputs":[],"dependsOn":["build"]}"""),
        ("lint", "format --verify-no-changes", """{"outputs":[]}"""),
        ("format", "format", """{"outputs":[],"cache":false}"""),
        (DevTask, "watch", """{"persistent":true,"ready":{"log":"Now listening on"}}"""),
    ];
    static readonly string[] Env = ["Configuration", "Platform", "ContinuousIntegrationBuild"];
    static readonly string[] PassThroughEnv = ["DOTNET_*", "NUGET_*", "MSBUILD*"];
    static readonly string[] Configuration =
    [
        "Directory.*.props",
        "Directory.*.targets",
        "global.json",
        "[Nn]u[Gg]et.[Cc]onfig",
    ];

    string root = "";
    List<PluginTask> tasks = [];
    readonly Dictionary<string, Project> found = [];

    public bool Handle(string method, JsonNode? parameters, out JsonNode? result)
    {
        Func<JsonNode?, JsonNode?>? answer = method switch
        {
            "initialize" => Initialize,
            "discover" => Discover,
            "tasks" => Tasks,
            "shutdown" => _ => null,
            _ => null,
        };
        result = answer?.Invoke(parameters);
        return answer is not null;
    }

    static JsonArray Strings(IEnumerable<string> items) => [.. items.Select(item => (JsonNode)item)];

    public static List<PluginTask> TasksFrom(JsonNode? settings)
    {
        var given = settings?["tasks"] switch
        {
            null => [],
            JsonObject table => table,
            _ => throw new PluginException("tasks in its settings has to be a table of task names"),
        };
        var names = Defaults.Select(task => task.Name)
            .Concat(given.Select(entry => entry.Key).Where(name => Defaults.All(task => task.Name != name)));
        var chosen = new List<PluginTask>();
        foreach (var name in names)
        {
            var known = Defaults.FirstOrDefault(task => task.Name == name);
            var settingsOf = known.Name is null ? [] : JsonNode.Parse(known.Settings)!.AsObject();
            var wrong = new PluginException(
                $"the task {name} in its settings has to be a dotnet command such as \"test --no-build\", a table with one in run, or false");
            var value = given[name];
            string? run;
            switch (value)
            {
                case null when given.ContainsKey(name):
                    throw wrong;
                case null:
                    run = known.Run;
                    break;
                case JsonValue flag when flag.TryGetValue(out bool enabled) && !enabled:
                    continue;
                case JsonValue text when text.TryGetValue(out string? command):
                    run = command;
                    break;
                case JsonObject table:
                    run = table["run"] switch
                    {
                        null => known.Run,
                        JsonValue command when command.TryGetValue(out string? words) => words,
                        _ => throw wrong,
                    };
                    foreach (var (key, setting) in table)
                    {
                        if (key != "run")
                        {
                            settingsOf[key] = setting?.DeepClone();
                        }
                    }
                    break;
                default:
                    throw wrong;
            }
            if (string.IsNullOrWhiteSpace(run))
            {
                throw wrong;
            }
            chosen.Add(new PluginTask(name, run.Trim(), settingsOf));
        }
        return chosen;
    }

    JsonNode Initialize(JsonNode? parameters)
    {
        root = (string?)parameters?["root"] ?? throw new PluginException("initialize has no root");
        tasks = TasksFrom(parameters?["settings"]);
        return new JsonObject
        {
            ["protocol"] = 1,
            ["capabilities"] = Strings(["discover", "tasks"]),
            ["watch"] = Strings(Watch),
        };
    }

    static IEnumerable<(string Name, string Folder)> Known(JsonNode? parameters) =>
        (parameters?["projects"] as JsonArray ?? [])
            .Select(project => ((string?)project?["name"], (string?)project?["folder"]))
            .Where(project => project.Item1 is not null && project.Item2 is not null)
            .Select(project => (project.Item1!, project.Item2!));

    JsonNode Discover(JsonNode? parameters)
    {
        var taken = Known(parameters).Select(project => project.Folder).ToHashSet();
        var projects = Projects.Find(root)
            .Where(project => project.Folder.Length > 0 && !taken.Contains(project.Folder))
            .ToList();
        var byFile = projects.ToDictionary(project => project.File);
        found.Clear();
        var answered = new JsonArray();
        foreach (var project in projects)
        {
            found[project.Folder] = project;
            var dependencies = project.References
                .Select(reference => byFile.GetValueOrDefault(reference)?.Name)
                .OfType<string>()
                .Where(name => name != project.Name)
                .Distinct()
                .Order(StringComparer.Ordinal);
            answered.Add((JsonNode)new JsonObject
            {
                ["name"] = project.Name,
                ["folder"] = project.Folder,
                ["dependencies"] = Strings(dependencies),
                ["lockfile"] = new JsonArray(
                [
                    .. Projects.Locked(root, project).Select(entry =>
                        (JsonNode)new JsonObject { ["name"] = entry.Name, ["version"] = entry.Version }),
                ]),
            });
        }
        var lockfiles = projects
            .Select(Projects.LockfileOf)
            .Where(path => File.Exists(Path.Combine(root, path)))
            .Order(StringComparer.Ordinal);
        return new JsonObject { ["projects"] = answered, ["lockfiles"] = Strings(lockfiles) };
    }

    static IEnumerable<string> Inputs(Project project)
    {
        yield return "default";
        yield return "^default";
        var folder = project.Folder;
        while (folder.Length > 0)
        {
            folder = Files.Parent(folder);
            foreach (var name in Configuration)
            {
                yield return $"{{root}}/{Files.Join(folder, name)}";
            }
        }
    }

    JsonObject Settings(Project project, PluginTask task)
    {
        var settings = new JsonObject
        {
            ["inputs"] = Strings(Inputs(project)),
            ["env"] = Strings(Env),
            ["passThroughEnv"] = Strings(PassThroughEnv),
        };
        foreach (var (key, value) in task.Settings)
        {
            settings[key] = value?.DeepClone();
        }
        return settings;
    }

    JsonNode Tasks(JsonNode? parameters)
    {
        var answered = new JsonArray();
        foreach (var (_, folder) in Known(parameters))
        {
            if (!found.TryGetValue(folder, out var project))
            {
                continue;
            }
            foreach (var task in tasks.Where(task => (task.Name != TestTask || project.IsTest) && (task.Name != DevTask || project.IsWeb)))
            {
                answered.Add((JsonNode)new JsonObject
                {
                    ["project"] = project.Name,
                    ["name"] = task.Name,
                    ["command"] = task.Command(Files.Name(project.File)),
                    ["settings"] = Settings(project, task),
                });
            }
        }
        return new JsonObject { ["tasks"] = answered };
    }
}
