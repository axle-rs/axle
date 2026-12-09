# Design: inputs from a command's output

A build often depends on a tool that isn't a file in the repository: the version of Node.js, of the Go compiler or of `protoc` on the machine. Hashing `node` is built in, but nothing else is. An entry in `inputs` that names a command makes the command's output one of the task's inputs.

## What the user sees

```toml
[inputs]
toolchain = [{ command = "go version" }, { command = "protoc --version" }]

[tasks.build]
inputs = ["default", "toolchain"]
```

- An entry of a task's `inputs`, or of a set in `[inputs]`, is either a string, as before, or a table `{ command = "..." }`. Sets carry commands to every task that names them, also through `^set`.
- The task runs again when the command's output changes. `axle why miss` says so:

```text
web#build will run because its inputs changed since its last cached run, 2 hours ago:

  the output of `go version` changed
```

- `axle show` lists the entry as written, `{ command = "go version" }`, with the other inputs, and `--summarize` lists the commands each task hashes.
- A command that can't start, or exits with a code other than 0, stops the run before any task starts:

```text
error: the input command `protoc --version` failed with exit code 127, so Axle can't hash the tasks that use it: sh: 1: protoc: not found
hint: Run the command by itself at the repository root to see what went wrong, or fix it in inputs in axle.toml.
```

- `--affected` ignores command entries.

## How it works

- `axle-config` reads each entry as `Input::Glob` or `Input::Command`, and `Config::expand` returns the commands with the patterns, without repeats.
- `axle-engine` gathers the distinct commands of every task it hashes and runs them, at the same time, before hashing. Each runs once per run, through the system's shell (`sh -c` or `cmd /c`), at the repository root, with standard input closed.
- Its standard output and standard error are kept together; `axle-hash` stores a digest of them under the command, in a `commands` map of the task's inputs. The map is left out of the stored inputs when it is empty, so tasks without command inputs keep their hashes.

## Decisions

- **A table in the same list.** A string would need a prefix that could clash with a file name, and a separate key such as `commandInputs` would split what a task reads in two and leave sets out. A table is plain TOML, the JSON Schema describes it as one of two shapes, so editors complete and check it, and every place that reads inputs already goes through `Config::expand`.
- **The repository root, not the package.** A command such as `node --version` gives the same answer for every package, and running it once per run is the point. A command that depends on the package can say so with a path from the root.
- **The environment tasks get.** In strict mode, the variables every task gets and the global ones; in loose mode, all of them. A command shouldn't see a variable a task can't, or its output could depend on something no hash covers. Task-level `env` doesn't apply, since one run of the command serves every task.
- **Standard error counts.** Some tools print their version there, such as `java -version`. Output that changes on every run, such as a time, would miss every time, which `axle why miss` makes plain.
- **A failure stops the run.** Hashing without the output would hit a cache entry made with another tool, which is the mistake the input is there to prevent.
- **Not part of `--affected`.** Affected compares two commits; a command's output belongs to the machine, not to a commit, and running commands at an old commit isn't possible.
- **No caching of the output between runs.** Unlike the version of `node`, which Axle remembers until the program changes, a command can read anything, so there is nothing safe to key a remembered answer on.
