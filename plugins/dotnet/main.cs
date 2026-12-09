#!/usr/bin/env dotnet
#:include src/Files.cs
#:include src/Plugin.cs
#:include src/Projects.cs
#:include src/Rpc.cs

Axle.Plugin.Dotnet.Rpc.Run(new Axle.Plugin.Dotnet.Plugin().Handle);
