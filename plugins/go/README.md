# axle-plugin-go

Go support for [Axle](https://axlers.dev), written in Go and run with `go run`. It finds every Go module in a repository and the `go.work` workspaces that use them, the dependencies between them, and the versions each uses from `go.sum`, and gives each module `build`, `test`, `lint` and `format` tasks, `go build`, `go test`, `go vet` and `go fmt` of `./...`, and a program a `dev` task, `go run .`, or the tasks its settings list. It ships the `go:app` and `go:library` generators, in [generators](generators). The [Go page](https://axlers.dev/docs/official-plugins/go/) explains how to use it.

It needs nothing beyond the standard library of Go 1.22, so `go run` compiles it in a second or two the first time, keeps it in Go's build cache, and downloads nothing. Its tests use `go test`:

```sh
go test ./...
go vet ./...
gofmt -d .
```

`pnpm test` and `pnpm lint` at the repository's root run them too, skipping them when Go isn't installed, and `cargo test -p axle-cli --test go_plugin` builds and tests two Go modules with it.

Licensed under MIT or Apache-2.0, at your option.
