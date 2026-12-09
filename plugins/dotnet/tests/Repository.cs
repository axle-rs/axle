using System.Diagnostics;

namespace Axle.Plugin.Dotnet.Tests;

public sealed class Repository : IDisposable
{
    public string Root { get; } = Directory.CreateTempSubdirectory("axle-plugin-dotnet-").FullName;

    public Repository(params (string Path, string Text)[] files) => Write(files);

    public void Write(params (string Path, string Text)[] files)
    {
        foreach (var (path, text) in files)
        {
            var full = Path.Combine(Root, path);
            Directory.CreateDirectory(Path.GetDirectoryName(full)!);
            File.WriteAllText(full, text);
        }
    }

    public void Git(params string[] arguments)
    {
        var start = new ProcessStartInfo("git") { WorkingDirectory = Root };
        foreach (var argument in arguments)
        {
            start.ArgumentList.Add(argument);
        }
        using var git = Process.Start(start)!;
        git.WaitForExit();
        Assert.AreEqual(0, git.ExitCode);
    }

    public void Dispose() => Directory.Delete(Root, true);

    public static string Library(params string[] references) =>
        $"""
        <Project Sdk="Microsoft.NET.Sdk">
          <ItemGroup>
        {string.Concat(references.Select(reference => $"    <ProjectReference Include=\"{reference}\" />\n"))}  </ItemGroup>
        </Project>
        """;
}
