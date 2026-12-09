using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using System.Xml;
using System.Xml.Linq;

namespace Axle.Plugin.Dotnet;

public sealed record Project(string Name, string Folder, string File, IReadOnlyList<string> References, bool IsTest, bool IsWeb);

public sealed class PluginException(string message) : Exception(message);

public static partial class Projects
{
    public const string Lockfile = "packages.lock.json";

    static readonly string[] ProjectExtensions = [".csproj", ".fsproj"];
    static readonly string[] SolutionExtensions = [".sln", ".slnx"];
    static readonly HashSet<string> TestPackages = new(StringComparer.OrdinalIgnoreCase)
    {
        "Microsoft.NET.Test.Sdk",
        "MSTest",
        "MSTest.TestFramework",
        "xunit",
        "xunit.v3",
        "NUnit",
        "TUnit",
    };

    [GeneratedRegex("""^Project\("[^"]*"\)\s*=\s*"[^"]*"\s*,\s*"([^"]+)"\s*,""", RegexOptions.Multiline)]
    private static partial Regex SolutionProject();

    static bool EndsWithAny(string path, string[] extensions) =>
        extensions.Any(extension => path.EndsWith(extension, StringComparison.OrdinalIgnoreCase));

    static XDocument Read(string root, string path)
    {
        var settings = new XmlReaderSettings { DtdProcessing = DtdProcessing.Prohibit, XmlResolver = null };
        try
        {
            using var reader = XmlReader.Create(Path.Combine(root, path), settings);
            return XDocument.Load(reader);
        }
        catch (XmlException error)
        {
            throw new PluginException($"{path} has a mistake: {error.Message}");
        }
    }

    static IEnumerable<string> Listed(string root, string solution)
    {
        var folder = Files.Parent(solution);
        IEnumerable<string> paths = solution.EndsWith(".slnx", StringComparison.OrdinalIgnoreCase)
            ? Read(root, solution)
                .Descendants()
                .Where(element => element.Name.LocalName == "Project")
                .Select(element => (string?)element.Attribute("Path"))
                .OfType<string>()
            : SolutionProject()
                .Matches(File.ReadAllText(Path.Combine(root, solution)))
                .Select(match => match.Groups[1].Value);
        return paths
            .Select(path => Files.Resolve(folder, path))
            .OfType<string>()
            .Where(path => EndsWithAny(path, ProjectExtensions) && File.Exists(Path.Combine(root, path)));
    }

    static IEnumerable<XElement> Named(XDocument document, string name) =>
        document.Descendants().Where(element => element.Name.LocalName == name);

    static bool Tests(XDocument document)
    {
        var sdk = (string?)document.Root?.Attribute("Sdk") ?? "";
        return sdk.StartsWith("MSTest.Sdk", StringComparison.OrdinalIgnoreCase)
            || Named(document, "Sdk").Any(element =>
                ((string?)element.Attribute("Name"))?.Equals("MSTest.Sdk", StringComparison.OrdinalIgnoreCase) == true)
            || Named(document, "IsTestProject").Any(element =>
                element.Value.Trim().Equals("true", StringComparison.OrdinalIgnoreCase))
            || Named(document, "PackageReference").Any(element =>
                TestPackages.Contains((string?)element.Attribute("Include") ?? ""));
    }

    static Project Load(string root, string file)
    {
        var document = Read(root, file);
        var folder = Files.Parent(file);
        var references = Named(document, "ProjectReference")
            .Select(element => (string?)element.Attribute("Include"))
            .OfType<string>()
            .Select(include => Files.Resolve(folder, include))
            .OfType<string>()
            .ToList();
        var web = ((string?)document.Root?.Attribute("Sdk") ?? "").Equals("Microsoft.NET.Sdk.Web", StringComparison.OrdinalIgnoreCase);
        return new Project(Path.GetFileNameWithoutExtension(file), folder, file, references, Tests(document), web);
    }

    public static List<Project> Find(string root)
    {
        var files = Files.Listed(root);
        var solutions = files.Where(path => EndsWithAny(path, SolutionExtensions)).ToList();
        var projectFiles = solutions.Count > 0
            ? solutions.SelectMany(solution => Listed(root, solution)).Distinct().Order(StringComparer.Ordinal).ToList()
            : files.Where(path => EndsWithAny(path, ProjectExtensions)).ToList();
        foreach (var shared in projectFiles.GroupBy(Files.Parent).Where(group => group.Count() > 1))
        {
            throw new PluginException(
                $"the folder {(shared.Key.Length == 0 ? "at the root" : shared.Key)} has more than one project file, {string.Join(" and ", shared.Select(Files.Name))}; give each project a folder of its own");
        }
        return projectFiles.Select(file => Load(root, file)).ToList();
    }

    public static string LockfileOf(Project project) => Files.Join(project.Folder, Lockfile);

    public static List<(string Name, string Version)> Locked(string root, Project project)
    {
        var path = Path.Combine(root, LockfileOf(project));
        if (!File.Exists(path))
        {
            return [];
        }
        JsonNode? lockfile;
        try
        {
            lockfile = JsonNode.Parse(File.ReadAllText(path));
        }
        catch (JsonException error)
        {
            throw new PluginException($"{LockfileOf(project)} has a mistake: {error.Message}");
        }
        var found = new HashSet<(string Name, string Version)>();
        if (lockfile?["dependencies"] is JsonObject frameworks)
        {
            foreach (var (_, packages) in frameworks)
            {
                foreach (var (name, package) in packages as JsonObject ?? [])
                {
                    if ((string?)package?["type"] != "Project" && (string?)package?["resolved"] is { } version)
                    {
                        found.Add((name, version));
                    }
                }
            }
        }
        return [.. found.OrderBy(entry => entry.Name, StringComparer.Ordinal).ThenBy(entry => entry.Version, StringComparer.Ordinal)];
    }
}
