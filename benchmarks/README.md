# axle-comparison

Times Axle, Turborepo and Nx on the same generated monorepos. It needs only Node.js, pnpm and Git: it installs the latest `turbo` and `nx` into the repositories it generates, outside this workspace.

```sh
cargo build --release -p axle-cli
pnpm --filter axle-comparison bench
```

It writes `results/<system>.json`, such as `results/windows.json`: the date, the machine, the exact versions, and every timed run with its median, mean, range and standard deviation. Run it on a machine that is otherwise idle; it records how busy the system was before each size.

| Option            | Default                                            | What it does                                                          |
| ----------------- | -------------------------------------------------- | --------------------------------------------------------------------- |
| `--sizes <list>`  | `10,100,1000`                                      | the numbers of packages in the generated repositories                 |
| `--tools <list>`  | `axle,turbo,nx`                                    | which tools to time                                                   |
| `--runs <count>`  | 20 for start-up, 10, or 5 above 999 packages       | timed runs of each scenario, after one warm-up run that isn't counted |
| `--axle <path>`   | `target/release/axle`                              | the `axle` binary to time                                             |
| `--work <folder>` | `axle-comparison` in the system's temporary folder | where the repositories are generated                                  |
| `--out <file>`    | `results/<system>.json`                            | where the results go                                                  |
| `--commit <id>`   | the current commit                                 | the commit Axle was built from, for the results                       |

## What it does

| File          | Job                                                                                                        |
| ------------- | ---------------------------------------------------------------------------------------------------------- |
| `generate.ts` | plans a repository of a given size from a fixed seed and writes it: packages, sources and the build script |
| `tools.ts`    | each tool's settings, commands and how to read from its output how many tasks ran and came from the cache  |
| `stats.ts`    | the median, mean, range and standard deviation of the samples                                              |
| `run.ts`      | generates and installs a repository per tool and size, times each scenario and writes the results          |

Every repository has the same packages. The first 5% form a core that about half of the dependencies point at, and every other package depends on one to four packages, either from that core or from the packages just before it. Each package's `build` runs a shared script that reads its sources and its dependencies' built output, so it fails if a dependency hasn't been built, hashes them for a few milliseconds and writes `dist/index.js`. Each tool is set up the same way: `build` depends on `^build`, its outputs are `dist/**`, remote caching is off and everything else is at its defaults. Axle's cache is kept in the repository with `dir = ".axle/cache"`, like the others, so that repositories of different sizes don't share it.

| Scenario   | What is timed                                                                                  |
| ---------- | ---------------------------------------------------------------------------------------------- |
| `version`  | `--version`                                                                                    |
| `cold`     | `build` in every package with an empty cache and no outputs                                    |
| `hit`      | `build` again when nothing changed, so every task comes from the cache                         |
| `leaf`     | `build` after changing a package nothing depends on                                            |
| `root`     | `build` after changing the core package, which every other package depends on, directly or not |
| `affected` | `build` of only what changed since `HEAD`, when nothing has                                    |

Each tool runs as many tasks at once as the machine has threads. The scenarios take turns between the tools, run by run, so a change in the machine's load affects them alike. After each run the script checks the tool's own summary of how many tasks ran and came from the cache against what the scenario expects, and that every package's output holds the source it was built from, and stops if anything is off. On Linux it also runs the scenarios that start no tasks once more under `/usr/bin/time` for the peak memory: the largest resident set of any process the tool waited for.

```sh
pnpm --filter axle-comparison typecheck
pnpm --filter axle-comparison test
```
