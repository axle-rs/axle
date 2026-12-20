import type { GeneratedFiles, GeneratorInput } from '@axle-rs/plugin/generators'
export default function generate({
    variables,
}: GeneratorInput<{ name: string; test: 'true' | 'false' }>) {
    const { name } = variables
    const files: GeneratedFiles = {
        'README.md': `# ${name}\n\nBuild it with \`dotnet build src/${name}\`.\n`,
        [`src/${name}/${name}.csproj`]: `<Project Sdk="Microsoft.NET.Sdk">

  <PropertyGroup>
    <TargetFramework>net11.0</TargetFramework>
    <ImplicitUsings>enable</ImplicitUsings>
    <Nullable>enable</Nullable>
  </PropertyGroup>

</Project>
`,
        [`src/${name}/Greeter.cs`]: `namespace ${name};

public static class Greeter
{
    public static string Greet(string name) => $"Hello, {name}";
}
`,
        '.gitignore': 'bin/\nobj/\n',
    }
    if (variables.test === 'true') {
        files[`tests/${name}.Tests/${name}.Tests.csproj`] = `<Project Sdk="Microsoft.NET.Sdk">

  <PropertyGroup>
    <TargetFramework>net11.0</TargetFramework>
    <ImplicitUsings>enable</ImplicitUsings>
    <Nullable>enable</Nullable>
    <OutputType>Exe</OutputType>
    <IsPackable>false</IsPackable>
  </PropertyGroup>

  <ItemGroup>
    <PackageReference Include="xunit.v3" Version="4.0.4" />
  </ItemGroup>

  <ItemGroup>
    <Using Include="Xunit" />
  </ItemGroup>

  <ItemGroup>
    <ProjectReference Include="../../src/${name}/${name}.csproj" />
  </ItemGroup>

</Project>
`
        files['global.json'] = { json: { test: { runner: 'Microsoft.Testing.Platform' } } }
        files[`tests/${name}.Tests/GreeterTests.cs`] = `namespace ${name}.Tests;

public class GreeterTests
{
    [Fact]
    public void GreetsByName() => Assert.Equal("Hello, Ada", Greeter.Greet("Ada"));
}
`
    }
    return files
}
