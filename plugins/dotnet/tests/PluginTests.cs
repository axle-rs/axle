using System.Text.Json.Nodes;

namespace Axle.Plugin.Dotnet.Tests;

[TestClass]
public sealed class PluginTests
{
    static Repository Sample() => new(
        ("src/Api/Api.csproj", Repository.Library(@"..\Core\Core.csproj", @"..\..\web\Web.csproj")),
        ("src/Api/packages.lock.json", ProjectsTests.Lock),
        ("src/Core/Core.csproj", Repository.Library()),
        ("tests/Api.Tests/Api.Tests.csproj", """<Project Sdk="MSTest.Sdk/4.5.3"><ItemGroup><ProjectReference Include="..\..\src\Api\Api.csproj" /></ItemGroup></Project>"""),
        ("web/Web.csproj", """<Project Sdk="Microsoft.NET.Sdk.Web"></Project>"""),
        ("Root.csproj", Repository.Library()));

    static Plugin Started(Repository repository, string settings = "{}")
    {
        var plugin = new Plugin();
        Ask(plugin, "initialize", new JsonObject
        {
            ["protocol"] = 1,
            ["axle"] = "0.0.0",
            ["root"] = repository.Root,
            ["settings"] = JsonNode.Parse(settings),
        });
        return plugin;
    }

    static JsonNode Ask(Plugin plugin, string method, JsonNode parameters)
    {
        Assert.IsTrue(plugin.Handle(method, parameters, out var result));
        return result!;
    }

    static JsonObject Known(params string[] folders) => new()
    {
        ["projects"] = new JsonArray([.. folders.Select(folder =>
            (JsonNode)new JsonObject { ["name"] = Files.Name(folder), ["folder"] = folder })]),
    };

    [TestMethod]
    public void FindsProjectsWithTheirDependenciesAndVersions()
    {
        using var repository = Sample();
        var answer = Ask(Started(repository), "discover", Known("web"));
        Assert.AreEqual("""["src/Api/packages.lock.json"]""", answer["lockfiles"]!.ToJsonString());
        Assert.AreEqual(
            """[{"name":"Api","folder":"src/Api","dependencies":["Core"],"lockfile":[{"name":"Humanizer","version":"3.0.1"},{"name":"Newtonsoft.Json","version":"13.0.4"},{"name":"Serilog","version":"4.3.0"}]},"""
            + """{"name":"Core","folder":"src/Core","dependencies":[],"lockfile":[]},"""
            + """{"name":"Api.Tests","folder":"tests/Api.Tests","dependencies":["Api"],"lockfile":[]}]""",
            answer["projects"]!.ToJsonString());
    }

    [TestMethod]
    public void AddsBuildLintAndFormatToEveryProjectTestToTestProjectsAndDevToWebProjects()
    {
        using var repository = Sample();
        var plugin = Started(repository);
        Ask(plugin, "discover", Known());
        var tasks = Ask(plugin, "tasks", Known("src/Api", "tests/Api.Tests", "web"))["tasks"]!.AsArray();
        CollectionAssert.AreEqual(
            new[]
            {
                "Api#build: dotnet build Api.csproj",
                "Api#lint: dotnet format Api.csproj --verify-no-changes",
                "Api#format: dotnet format Api.csproj",
                "Api.Tests#build: dotnet build Api.Tests.csproj",
                "Api.Tests#test: dotnet test Api.Tests.csproj --no-build",
                "Api.Tests#lint: dotnet format Api.Tests.csproj --verify-no-changes",
                "Api.Tests#format: dotnet format Api.Tests.csproj",
                "Web#build: dotnet build Web.csproj",
                "Web#lint: dotnet format Web.csproj --verify-no-changes",
                "Web#format: dotnet format Web.csproj",
                "Web#dev: dotnet watch --project Web.csproj",
            },
            tasks.Select(task => $"{task!["project"]}#{task["name"]}: {task["command"]}").ToArray());
        Assert.AreEqual(
            """{"inputs":["default","^default","{root}/src/Directory.*.props","{root}/src/Directory.*.targets","{root}/src/global.json","{root}/src/[Nn]u[Gg]et.[Cc]onfig","{root}/Directory.*.props","{root}/Directory.*.targets","{root}/global.json","{root}/[Nn]u[Gg]et.[Cc]onfig"],"env":["Configuration","Platform","ContinuousIntegrationBuild"],"passThroughEnv":["DOTNET_*","NUGET_*","MSBUILD*"],"outputs":["bin/**","obj/**"],"dependsOn":["^build"]}""",
            tasks[0]!["settings"]!.ToJsonString());
        Assert.AreEqual("""{"outputs":[],"dependsOn":["build"]}""",
            new JsonObject
            {
                ["outputs"] = tasks[4]!["settings"]!["outputs"]!.DeepClone(),
                ["dependsOn"] = tasks[4]!["settings"]!["dependsOn"]!.DeepClone(),
            }.ToJsonString());
    }

    [TestMethod]
    public void TakesItsTasksFromItsSettings()
    {
        var tasks = Plugin.TasksFrom(JsonNode.Parse(
            """{"tasks":{"build":{"run":"build -c Release","cache":false},"test":false,"lint":false,"dev":false,"format":"format --verify-no-changes","pack":{"run":"pack","outputs":["bin/Release/*.nupkg"]}}}"""));
        CollectionAssert.AreEqual(
            new[]
            {
                """build: dotnet build "My App.csproj" -c Release {"outputs":["bin/**","obj/**"],"dependsOn":["^build"],"cache":false}""",
                """format: dotnet format "My App.csproj" --verify-no-changes {"outputs":[],"cache":false}""",
                """pack: dotnet pack "My App.csproj" {"outputs":["bin/Release/*.nupkg"]}""",
            },
            tasks.Select(task => $"{task.Name}: {task.Command("My App.csproj")} {task.Settings.ToJsonString()}").ToArray());
        Assert.AreEqual("test --no-build", Plugin.TasksFrom(null)[1].Run);
    }

    [TestMethod]
    [DataRow("""{"tasks":[]}""", "tasks in its settings has to be a table of task names")]
    [DataRow("""{"tasks":{"test":3}}""", "the task test in its settings has to be a dotnet command")]
    [DataRow("""{"tasks":{"pack":{"cache":false}}}""", "the task pack in its settings")]
    [DataRow("""{"tasks":{"pack":" "}}""", "the task pack in its settings")]
    [DataRow("""{"tasks":{"pack":null}}""", "the task pack in its settings")]
    public void RefusesSettingsItCannotUse(string settings, string error)
    {
        StringAssert.StartsWith(
            Assert.ThrowsExactly<PluginException>(() => Plugin.TasksFrom(JsonNode.Parse(settings))).Message,
            error);
    }
}
