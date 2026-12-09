# axle-plugin-gradle

Gradle support for [Axle](https://axlers.dev), written in Java and run with the JDK's source launcher, `java src/axle/gradle/Main.java`, so nothing has to be built first. It finds the projects each `settings.gradle` or `settings.gradle.kts` includes, the dependencies their build files name with `project(":x")` or `projects.x`, and the versions in each `gradle.lockfile`, and gives each a `build` and a `test` task run through the Gradle wrapper, or the tasks its settings list. It ships the `gradle:app` and `gradle:library` generators, in [generators](generators). The [Gradle page](https://axlers.dev/docs/official-plugins/gradle/) explains how to use it.

It reads the build files as text rather than running Gradle, which keeps it fast and means it can't see dependencies added by convention plugins in `buildSrc` or `build-logic`, in `subprojects` or `allprojects` blocks, or computed in code, projects included in a loop, or builds joined with `includeBuild`.

It needs JDK 22 or newer and nothing beyond its standard library. It's written in Java rather than Kotlin so that running it needs only the JDK, not a Kotlin compiler. The code it shares with the Maven plugin lives in [java-shared](../java-shared) and is copied into `src` and `generators` by `pnpm test` and before it's packed. Its tests use only the JDK:

```sh
pnpm test
```

`pnpm test` at the repository's root runs them too, and `cargo test -p axle-cli --test gradle_plugin` lists a Gradle build with it, and builds it twice when `gradle` is installed.

Licensed under MIT or Apache-2.0, at your option.
