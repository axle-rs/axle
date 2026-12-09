import type { GeneratorInput } from '@axle-rs/plugin/generators'
export default function generate({
    variables,
}: GeneratorInput<{ name: string; kind: 'console' | 'webapi' }>) {
    const { name } = variables
    const web = variables.kind === 'webapi'
    return {
        [`${name}.csproj`]: `<Project Sdk="${web ? 'Microsoft.NET.Sdk.Web' : 'Microsoft.NET.Sdk'}">

  <PropertyGroup>
${web ? '' : '    <OutputType>Exe</OutputType>\n'}    <TargetFramework>net11.0</TargetFramework>
    <ImplicitUsings>enable</ImplicitUsings>
    <Nullable>enable</Nullable>
  </PropertyGroup>

</Project>
`,
        'Program.cs': web
            ? `var builder = WebApplication.CreateBuilder(args);
var app = builder.Build();

app.MapGet("/", () => new { Message = "Hello from ${name}" });

app.Run();
`
            : `Console.WriteLine("Hello from ${name}");
`,
        '.gitignore': 'bin/\nobj/\n',
    }
}
