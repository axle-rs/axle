# axle-repository

Finds a repository's root, its package manager and its packages, with their scripts and the workspace packages they depend on. It also joins in the projects listed in `axle.toml` and those plugins find, with the versions a plugin resolved for each and the lockfiles they came from, with their tags and the dependencies `implicitDependencies` adds or removes, and checks that every name is unique.
