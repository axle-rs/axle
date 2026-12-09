# axle-java-shared

Not a plugin: the code the [Gradle](../gradle) and [Maven](../maven) plugins share. Its Java code in `src` reads and writes JSON, speaks JSON-RPC over standard input and output, finds files the way the other official plugins do, and reads the `tasks` in a plugin's settings. `generators/java.ts` writes the Java sources and tests their app and library generators create.

The plugins run with the JDK's source launcher, which only finds source files under the folder of the file it starts, so each plugin needs these files in its own `src`, and npm packs only what is inside a plugin's folder. `scripts/java-shared.ts` copies `src` and `generators` into the plugin before the plugin's tests run and before it's packed; the copies aren't tracked by Git. Its tests use only the JDK:

```sh
pnpm --filter axle-java-shared test
```

Licensed under MIT or Apache-2.0, at your option.
