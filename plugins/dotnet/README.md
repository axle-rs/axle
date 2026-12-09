# axle-plugin-dotnet

.NET support for [Axle](https://axlers.dev), written in C# and run with `dotnet run`. It finds the projects the repository's solutions list, or every `.csproj` and `.fsproj` when it has none, the dependencies between them from their `ProjectReference` items, and the versions each uses from its `packages.lock.json`, and gives each a `build`, `lint` and `format` task, each test project a `test` task and each web project a `dev` task, run as `dotnet <command> <project file>`, or the tasks its settings list. It ships the `dotnet:app` and `dotnet:library` generators, in [generators](generators). The [.NET page](https://axlers.dev/docs/official-plugins/dotnet/) explains how to use it.

It's a file-based app, `main.cs` with the files of `src/` included, that needs nothing beyond .NET's standard library and the .NET 11 SDK. The SDK compiles it outside the plugin's folder the first time it starts, in a few seconds, and later starts take about half a second. Its tests use MSTest:

```sh
dotnet test tests
dotnet format tests --verify-no-changes
```

`pnpm test` and `pnpm lint` at the repository's root run them too, when `dotnet` is installed, and `cargo test -p axle-cli --test dotnet_plugin` builds two projects with it.

Licensed under MIT or Apache-2.0, at your option.
