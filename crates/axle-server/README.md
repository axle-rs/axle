# axle-server

A self-hostable remote cache server, so a team and CI share task results. It speaks the HTTP API documented on the website's [remote cache](../../website/src/content/docs/docs/reference/remote-cache.md#the-http-api) page.

- **Storage:** entries are kept in a folder, `AXLE_SERVER_STORAGE`, as `<team>/<first two characters>/<hash>.axle`, written to a temporary file and renamed; or in an S3-compatible bucket given as `s3://bucket/prefix`, through the same client `axle-cache` uses.
- **Access:** `AXLE_SERVER_TOKENS` lists `name:access:token` items, where access is `r` or `rw`, optionally followed by `@` and the teams the token may use, separated by `+`, such as `ci:rw@web+docs:token`. Another team gets `403`. Tokens are kept as SHA-256 digests and compared in constant time. With no tokens the server refuses to start unless `AXLE_SERVER_OPEN=1`.
- **Eviction:** once an hour, entries in a folder that haven't been read for `AXLE_SERVER_MAX_AGE` are removed, then the least recently read above `AXLE_SERVER_MAX_SIZE`. Only `.axle` entries and leftover `.part` files in that layout are removed; other files in the folder are left alone. A read marks an entry as used at most once an hour.
- **Limits:** entries above `AXLE_SERVER_MAX_ENTRY` are refused with `413`. A connection that is slower than `AXLE_SERVER_HEADER_TIMEOUT` (30 seconds) to send its headers is closed, and at most `AXLE_SERVER_MAX_CONNECTIONS` (1,024) are served at once; both are fields of `Config`.
- **Embedding:** the library's `spawn` runs a server on its own thread, which the tests of `axle-cache` and `axle-cli` use.

Run it from source with `pnpm axle:server`, or build the image from the repository root: write the third-party licenses it ships with `cargo about generate --fail about.hbs --output-file THIRD-PARTY-LICENSES.md`, then run `docker build -f crates/axle-server/Dockerfile -t axle-server .`. [.env.example](.env.example) lists every setting with its default; copy it to `.env`, fill in the tokens and pass it with `docker run --env-file .env`.

The design is in [design/10-remote-cache.md](../../docs/design/10-remote-cache.md).
