# axle-plugin-maven

Maven support for [Axle](https://axlers.dev), written in Java and run with the JDK's source launcher, `java src/axle/maven/Main.java`, so nothing has to be built first. It finds the modules of every Maven build from their `pom.xml` files, through `<modules>` and `<parent>`, and the dependencies between them by group and artifact, and gives each a `build` and a `test` task run through Maven or the Maven wrapper as `mvn -pl :<module> -am`, or the tasks its settings list. It ships the `maven:app` and `maven:library` generators, in [generators](generators). The [Maven page](https://axlers.dev/docs/official-plugins/maven/) explains how to use it.

It needs JDK 22 or newer and nothing beyond its standard library. The code it shares with the Gradle plugin lives in [java-shared](../java-shared) and is copied into `src` and `generators` by `pnpm test` and before it's packed. Its tests use only the JDK:

```sh
pnpm test
```

`pnpm test` at the repository's root runs them too, and `cargo test -p axle-cli --test maven_plugin` lists a Maven build with it, and builds it twice when `mvn` is installed.

Licensed under MIT or Apache-2.0, at your option.
