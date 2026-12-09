using System.Diagnostics;
using System.Text;
using System.Text.Json.Nodes;

namespace Axle.Plugin.Dotnet.Tests;

[TestClass]
public sealed class ProcessTests
{
    static string PluginFolder()
    {
        var folder = new DirectoryInfo(AppContext.BaseDirectory);
        while (!File.Exists(Path.Combine(folder.FullName, "axle-plugin.toml")))
        {
            folder = folder.Parent ?? throw new InvalidOperationException("the plugin's folder isn't above the tests");
        }
        return folder.FullName;
    }

    [TestMethod]
    [Timeout(300_000, CooperativeCancellation = true)]
    public void SpeaksTheProtocolOnStandardInputAndOutput()
    {
        using var repository = new Repository(("café/Api/Api.csproj", Repository.Library()));
        var start = new ProcessStartInfo("dotnet")
        {
            WorkingDirectory = PluginFolder(),
            RedirectStandardInput = true,
            RedirectStandardOutput = true,
            StandardInputEncoding = new UTF8Encoding(false),
            StandardOutputEncoding = Encoding.UTF8,
        };
        foreach (var argument in new[] { "run", "--file", "main.cs" })
        {
            start.ArgumentList.Add(argument);
        }
        start.Environment["DOTNET_CLI_TELEMETRY_OPTOUT"] = "1";
        start.Environment["DOTNET_NOLOGO"] = "1";
        using var plugin = Process.Start(start)!;
        var initialize = new JsonObject
        {
            ["jsonrpc"] = "2.0",
            ["id"] = 1,
            ["method"] = "initialize",
            ["params"] = new JsonObject
            {
                ["protocol"] = 1,
                ["axle"] = "0",
                ["root"] = Path.Combine(repository.Root, "café"),
                ["settings"] = new JsonObject(),
            },
        };
        plugin.StandardInput.Write(initialize.ToJsonString(Rpc.Written) + "\n");
        plugin.StandardInput.Write("""{"jsonrpc":"2.0","id":2,"method":"discover","params":{"projects":[]}}""" + "\n");
        plugin.StandardInput.Write("""{"jsonrpc":"2.0","id":3,"method":"shutdown"}""" + "\n");
        plugin.StandardInput.Write("""{"jsonrpc":"2.0","method":"exit"}""" + "\n");
        plugin.StandardInput.Close();
        var output = plugin.StandardOutput.ReadToEnd();
        plugin.WaitForExit();
        Assert.AreEqual(0, plugin.ExitCode);
        Assert.DoesNotContain("\r", output);
        var answers = output.Split('\n', StringSplitOptions.RemoveEmptyEntries);
        Assert.HasCount(3, answers);
        Assert.AreEqual(
            """{"protocol":1,"capabilities":["discover","tasks"],"watch":["**/*.csproj","**/*.fsproj","**/*.sln","**/*.slnx","**/packages.lock.json","**/.gitignore"]}""",
            JsonNode.Parse(answers[0])!["result"]!.ToJsonString());
        Assert.AreEqual(
            """{"projects":[{"name":"Api","folder":"Api","dependencies":[],"lockfile":[]}],"lockfiles":[]}""",
            JsonNode.Parse(answers[1])!["result"]!.ToJsonString());
        Assert.AreEqual("""{"jsonrpc":"2.0","id":3,"result":null}""", answers[2]);
    }
}
