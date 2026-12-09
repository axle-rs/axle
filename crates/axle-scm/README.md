# axle-scm

Reads Git to find which files changed between two references, through Git's command line. It compares the merge base of the base and the head with the head, or with the working tree including new files, and reads files as they were at either end.

It finds the default base from `--base`, `AXLE_SCM_BASE`, the branch a pull request targets on GitHub Actions, GitLab CI, Bitbucket Pipelines, Azure Pipelines or Buildkite, as `origin/<branch>`, then the branch `origin/HEAD` points at, then `main`, `origin/main`, `master` or `origin/master`, the first that exists, and tells a shallow clone apart from a missing reference.

It also lists the index, with each file's ID and whether it is executable, and hashes files the way Git would store them, many in one `git hash-object` call.
