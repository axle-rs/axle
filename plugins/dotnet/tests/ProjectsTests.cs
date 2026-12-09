namespace Axle.Plugin.Dotnet.Tests;

[TestClass]
public sealed class ProjectsTests
{
    internal const string Lock = """
        {
          "version": 1,
          "dependencies": {
            "net11.0": {
              "Newtonsoft.Json": { "type": "Direct", "requested": "[13.0.4, )", "resolved": "13.0.4" },
              "Serilog": { "type": "Transitive", "resolved": "4.3.0" },
              "core": { "type": "Project" }
            },
            "net10.0": {
              "Newtonsoft.Json": { "type": "Direct", "resolved": "13.0.4" },
              "Humanizer": { "type": "Transitive", "resolved": "3.0.1" }
            }
          }
        }
        """;

    static Project Named(List<Project> projects, string name) => projects.Single(project => project.Name == name);

    [TestMethod]
    public void FindsEveryProjectFileWithItsReferencesWhenThereIsNoSolution()
    {
        using var repository = new Repository(
            ("src/Api/Api.csproj", Repository.Library(@"..\Core\Core.csproj", "../Lib/Lib.fsproj")),
            ("src/Core/Core.csproj", Repository.Library()),
            ("src/Lib/Lib.fsproj", Repository.Library()),
            ("src/Api/bin/Debug/Copy.csproj", Repository.Library()),
            ("web/node_modules/thing/Thing.csproj", Repository.Library()));
        var projects = Projects.Find(repository.Root);
        CollectionAssert.AreEqual(
            new[] { "src/Api/Api.csproj", "src/Core/Core.csproj", "src/Lib/Lib.fsproj" },
            projects.Select(project => project.File).ToArray());
        var api = Named(projects, "Api");
        Assert.AreEqual("src/Api", api.Folder);
        CollectionAssert.AreEqual(new[] { "src/Core/Core.csproj", "src/Lib/Lib.fsproj" }, api.References.ToArray());
        Assert.IsFalse(api.IsTest);
    }

    [TestMethod]
    public void TakesOnlyTheProjectsTheSolutionsList()
    {
        using var repository = new Repository(
            ("App.sln", """
                Microsoft Visual Studio Solution File, Format Version 12.00
                Project("{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}") = "Api", "src\Api\Api.csproj", "{11111111-1111-1111-1111-111111111111}"
                EndProject
                Project("{2150E333-8FDC-42A3-9474-1A3956D46DE8}") = "src", "src", "{22222222-2222-2222-2222-222222222222}"
                EndProject
                """),
            ("tools/Tools.slnx", """
                <Solution>
                  <Folder Name="/build/">
                    <Project Path="Build/Build.csproj" />
                  </Folder>
                </Solution>
                """),
            ("src/Api/Api.csproj", Repository.Library()),
            ("tools/Build/Build.csproj", Repository.Library()),
            ("tests/assets/Sample/Sample.csproj", "not even XML"));
        CollectionAssert.AreEqual(
            new[] { "src/Api/Api.csproj", "tools/Build/Build.csproj" },
            Projects.Find(repository.Root).Select(project => project.File).ToArray());
    }

    [TestMethod]
    public void RecognisesTestProjects()
    {
        using var repository = new Repository(
            ("a/A.csproj", """<Project Sdk="MSTest.Sdk/4.5.3" />"""),
            ("b/B.csproj", """<Project><Sdk Name="MSTest.Sdk" Version="4.5.3" /></Project>"""),
            ("c/C.csproj", """<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><IsTestProject>true</IsTestProject></PropertyGroup></Project>"""),
            ("d/D.csproj", """<Project Sdk="Microsoft.NET.Sdk"><ItemGroup><PackageReference Include="xunit.v3" Version="4.0.4" /></ItemGroup></Project>"""),
            ("e/E.fsproj", """<Project Sdk="Microsoft.NET.Sdk"><ItemGroup><PackageReference Include="NUnit" /></ItemGroup></Project>"""),
            ("f/F.csproj", """<Project Sdk="Microsoft.NET.Sdk"><ItemGroup><PackageReference Include="Serilog" /></ItemGroup></Project>"""));
        CollectionAssert.AreEqual(
            new[] { "A", "B", "C", "D", "E" },
            Projects.Find(repository.Root).Where(project => project.IsTest).Select(project => project.Name).ToArray());
    }

    [TestMethod]
    public void RefusesTwoProjectFilesInOneFolder()
    {
        using var repository = new Repository(
            ("src/App/App.csproj", Repository.Library()),
            ("src/App/App.Legacy.csproj", Repository.Library()));
        var error = Assert.ThrowsExactly<PluginException>(() => Projects.Find(repository.Root));
        Assert.AreEqual(
            "the folder src/App has more than one project file, App.Legacy.csproj and App.csproj; give each project a folder of its own",
            error.Message);
    }

    [TestMethod]
    public void NamesTheFileWithAMistakeAndRefusesDocumentTypes()
    {
        using var broken = new Repository(("src/App/App.csproj", "<Project"));
        StringAssert.StartsWith(
            Assert.ThrowsExactly<PluginException>(() => Projects.Find(broken.Root)).Message,
            "src/App/App.csproj has a mistake: ");
        using var entities = new Repository(
            ("src/App/App.csproj", """<!DOCTYPE Project [<!ENTITY x SYSTEM "file:///etc/passwd">]><Project>&x;</Project>"""));
        StringAssert.StartsWith(
            Assert.ThrowsExactly<PluginException>(() => Projects.Find(entities.Root)).Message,
            "src/App/App.csproj has a mistake: ");
    }

    [TestMethod]
    public void LeavesOutWhatGitIgnores()
    {
        using var repository = new Repository(
            (".gitignore", "vendor/\n"),
            ("src/App/App.csproj", Repository.Library()),
            ("vendor/Other/Other.csproj", Repository.Library()));
        repository.Git("init", "--quiet");
        CollectionAssert.AreEqual(
            new[] { "App" },
            Projects.Find(repository.Root).Select(project => project.Name).ToArray());
    }

    [TestMethod]
    public void ReadsTheVersionsOfEveryFrameworkFromPackagesLockJson()
    {
        using var repository = new Repository(("src/Api/packages.lock.json", Lock));
        var api = new Project("Api", "src/Api", "src/Api/Api.csproj", [], false, false);
        CollectionAssert.AreEqual(
            new[] { ("Humanizer", "3.0.1"), ("Newtonsoft.Json", "13.0.4"), ("Serilog", "4.3.0") },
            Projects.Locked(repository.Root, api).ToArray());
        var core = new Project("Core", "src/Core", "src/Core/Core.csproj", [], false, false);
        Assert.IsEmpty(Projects.Locked(repository.Root, core));
    }
}
