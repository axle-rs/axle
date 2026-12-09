# axle-hash

Hashes each task's inputs into the key its cached result is stored under.

`files` gives every file in the repository the ID Git gives its content, with `+x` after it for an executable file, asking Git for the files that haven't changed and hashing the rest the way Git would store them, through one `git hash-object`. Outside a Git repository it walks the folder, following `.gitignore`. `inputs` then collects, for each task in a plan, its files or only those its `inputs` name, the files outside every package, except the lockfiles plugins name, or only the `globalInputs`, the package versions it uses, from the lockfile or a plugin, its variables, the output of the commands among its inputs, the hashes of the tasks it waits for, or with `^outputs` the files they wrote, and where it runs, and `Inputs::hash` turns them into the key. `differences` says what changed between two sets of inputs, for `axle why miss`.

The rules are in the [design](../../docs/design/04-local-cache.md#what-goes-into-the-hash).
