using System.Diagnostics;

namespace Axle.Plugin.Dotnet;

public static class Files
{
    static readonly HashSet<string> Skipped = [".git", ".axle", "node_modules", "bin", "obj"];

    public static string Join(string folder, string name) => folder.Length == 0 ? name : $"{folder}/{name}";

    public static string Parent(string path)
    {
        var slash = path.LastIndexOf('/');
        return slash < 0 ? "" : path[..slash];
    }

    public static string Name(string path) => path[(path.LastIndexOf('/') + 1)..];

    public static string? Resolve(string folder, string relative)
    {
        var parts = new List<string>();
        foreach (var part in Join(folder, relative.Replace('\\', '/')).Split('/'))
        {
            if (part is "" or ".")
            {
                continue;
            }
            if (part == "..")
            {
                if (parts.Count == 0)
                {
                    return null;
                }
                parts.RemoveAt(parts.Count - 1);
                continue;
            }
            parts.Add(part);
        }
        return string.Join('/', parts);
    }

    static bool Kept(string path) => !path.Split('/').SkipLast(1).Any(Skipped.Contains);

    static List<string>? Tracked(string root)
    {
        var start = new ProcessStartInfo("git")
        {
            WorkingDirectory = root,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            StandardOutputEncoding = System.Text.Encoding.UTF8,
        };
        foreach (var argument in new[] { "ls-files", "--cached", "--others", "--exclude-standard", "-z" })
        {
            start.ArgumentList.Add(argument);
        }
        try
        {
            using var git = Process.Start(start);
            if (git is null)
            {
                return null;
            }
            _ = git.StandardError.ReadToEndAsync();
            var listed = git.StandardOutput.ReadToEnd();
            git.WaitForExit();
            if (git.ExitCode != 0)
            {
                return null;
            }
            return listed
                .Split('\0', StringSplitOptions.RemoveEmptyEntries)
                .Where(path => Kept(path) && File.Exists(Path.Combine(root, path)))
                .ToList();
        }
        catch (System.ComponentModel.Win32Exception)
        {
            return null;
        }
    }

    static void Walk(string root, string folder, List<string> found)
    {
        var path = Path.Combine(root, folder);
        foreach (var file in Directory.EnumerateFiles(path))
        {
            found.Add(Join(folder, Path.GetFileName(file)));
        }
        foreach (var child in Directory.EnumerateDirectories(path))
        {
            var name = Path.GetFileName(child);
            if (!Skipped.Contains(name))
            {
                Walk(root, Join(folder, name), found);
            }
        }
    }

    public static List<string> Listed(string root)
    {
        var found = Tracked(root);
        if (found is null)
        {
            found = [];
            Walk(root, "", found);
        }
        found.Sort(StringComparer.Ordinal);
        return found.Distinct().ToList();
    }
}
