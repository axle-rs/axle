# axle-frameworks

Recognises frameworks from a package's dependencies and the environment variables they build into the code.

`detect` finds the frameworks a package uses, such as Next.js from `next` or Vite from `vite`. `variables` picks the variables they build into the code, such as `NEXT_PUBLIC_*` and `VITE_*`, which then become inputs of the package's tasks. `env_files` lists the package's `.env` files, which these frameworks read even though Git usually ignores them. Each framework also names its cache folders, such as `.next/cache`, which never count as outputs.

The rules are in the [design](../../docs/design/04-local-cache.md#environment).
