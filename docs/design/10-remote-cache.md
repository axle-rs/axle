# Design: remote cache

The [local cache](04-local-cache.md) makes a second run on one machine instant. A remote cache does the same across machines: CI builds a commit once, and every teammate who checks it out gets the results instead of building again.

## What the user sees

```toml
[cache.remote]
url = "https://cache.example.com"
team = "web"
```

- With `[cache.remote]` in the root `axle.toml`, `axle run` looks in the remote cache for any task the local cache misses, and uploads what it stores. A task from the remote cache is copied into the local one, so the next hit needs no network.
- `url` says where the cache lives:
    - `https://…` or `http://…`: an `axle-server`, or any server that speaks its [API](#the-http-api).
    - `s3://bucket/prefix`: a bucket of AWS S3 or any service that speaks its API, such as Cloudflare R2, Google Cloud Storage or MinIO, with the usual `AWS_*` variables for the endpoint, region and credentials.
    - `azure://account/container/prefix`: a container of Azure Blob Storage, with the account key in `AZURE_STORAGE_KEY`, which signs each request with Shared Key, or a shared access signature in `AZURE_STORAGE_SAS_TOKEN`, and `AZURE_STORAGE_ENDPOINT` for an emulator such as Azurite.
    - A folder, such as `//fileserver/axle` or `/mnt/axle-cache`: a network folder that CI and the team share.
- `team` keeps the entries of different teams or repositories apart on one server. It defaults to `default`.
- A token is never written to the repository. It comes from `AXLE_REMOTE_CACHE_TOKEN`, or from `axle login`, which saves it in the user's own configuration folder for that URL.
- `--cache` and `AXLE_CACHE` take a remote part: `local:rw,remote:r` reads both but only writes locally, as a laptop usually should, while CI uses `local:rw,remote:rw`. Without a `remote:` part, a configured remote cache is read and written.
- Every setting also comes from a variable, so CI needs no `axle.toml` change: `AXLE_REMOTE_CACHE_URL`, `AXLE_REMOTE_CACHE_TEAM` and `AXLE_REMOTE_CACHE_TOKEN`.
- A network failure never fails a build. The first one prints a warning, `remote-cache-unreachable`, and the remote cache is left out for the rest of the run, which carries on with the local cache. A request that makes no progress for `timeout` (`AXLE_REMOTE_CACHE_TIMEOUT`, 30 seconds by default) counts as one.
- Uploads happen in the background while other tasks run. At the end of the run Axle waits for those still going, for up to 30 seconds, then warns about any it had to give up.
- `--json` shows where a hit came from, `{ "event": "cache-hit", "source": "remote", … }`, and every stored entry as `{ "event": "cache-stored", "task", "hash", "remote" }`.
- `axle login <url>` asks for a token, checks it against the server and saves it. `axle logout <url>` forgets it. `axle link <url> [--team <team>]` writes `[cache.remote]` into the root `axle.toml`, and `axle unlink` takes it out again.

### Signed and encrypted entries

```toml
[cache.remote]
url = "s3://acme-axle-cache"
signature = true
encryption = true
```

- `signature = true` signs every uploaded entry with HMAC-SHA256 and the key in `AXLE_REMOTE_CACHE_SIGNATURE_KEY`, and refuses any download whose signature doesn't match, with the warning `remote-cache-entry-refused`. Only someone with the key can add entries the team will use.
- `encryption = true` encrypts every entry with XChaCha20-Poly1305 and the key in `AXLE_REMOTE_CACHE_ENCRYPTION_KEY` before it leaves the machine, so the server, the bucket or the folder never sees the contents.
- A key is any text of at least 32 characters; Axle derives the actual keys from it with HKDF-SHA256, so the two can even share one secret.

### `axle-server`

```sh
docker run -p 8080:8080 -v axle-cache:/data -e AXLE_SERVER_TOKENS=ci:rw:$CI_TOKEN,dev:r:$DEV_TOKEN ghcr.io/axle-rs/axle-server
```

- A small HTTP server that stores entries in a folder or in an S3-compatible bucket (`AXLE_SERVER_STORAGE=/data` or `s3://bucket/prefix`).
- Access is by bearer token. `AXLE_SERVER_TOKENS` lists `name:access:token` triples, where access is `r` or `rw`, so CI can write and laptops only read; `name:rw@web+docs:token` limits a token to the teams `web` and `docs`. A server with no tokens refuses to start unless `AXLE_SERVER_OPEN=1` says it's meant to be open, such as on a private network.
- In a folder, entries unused for `AXLE_SERVER_MAX_AGE` (default 14 days) are removed, then the least recently used above `AXLE_SERVER_MAX_SIZE` (default 100 GB). A bucket's own lifecycle rules do this for S3.
- It logs one line per request and serves `GET /v1/health` for load balancers.

### The HTTP API

Documented on the website, so any server can implement it. Every request but `health` carries `Authorization: Bearer <token>`.

| Request                             | Answer                                                                           |
| ----------------------------------- | -------------------------------------------------------------------------------- |
| `GET /v1/health`                    | `200` with `{ "status": "ok", "version" }`                                       |
| `GET /v1/status?team=<team>`        | `200` with `{ "access": "r" or "rw" }`, `401` for a wrong token                  |
| `HEAD /v1/cache/<hash>?team=<team>` | `200` if the entry exists, `404` if not                                          |
| `GET /v1/cache/<hash>?team=<team>`  | `200` with the entry's bytes, `404` if not                                       |
| `PUT /v1/cache/<hash>?team=<team>`  | `201` once stored, `403` for a read-only token or another team, `413` if too big |
| `DELETE /v1/cache?team=<team>`      | `200` with the `{ "entries", "bytes" }` removed, `403` for a read-only token     |

An entry is what Axle stores locally, a `tar.zst` file, wrapped as described under **Entries** in [How it works](#how-it-works). The server never looks inside.

## How it works

- **One `Store` trait.** `axle-cache` has `trait Store { fn get(&self, hash) -> Result<Option<Vec<u8>>>; fn put(&self, hash, bytes) -> Result<()>; fn clean(&self, older_than) -> Result<Removed> }` with four implementations: `Folder`, `Http`, `S3` and `Azure`. `clean` backs `axle cache clean --remote`: a bucket or container lists the team's entries a page at a time and deletes them one by one, and the server deletes them for a `DELETE /v1/cache` from a token that may write. Each is a plain blocking client; Axle's runs are threads already, and the server is the only async code.
- **Remote reads fall back from the local cache.** The cache hook's `check` looks locally first. On a miss it asks the remote store, checks and unwraps the entry, writes it into the local cache, and then restores it as a local hit, so restoring has one code path.
- **Writes go to a background uploader.** `store` writes the local entry, then hands its file to an uploader thread with a small queue, so a slow network never slows the scheduler. The run waits for it at the end.
- **The first failure turns the remote off.** Any network or server error sets a flag that skips the remote for the rest of the run and prints one warning. A refused signature or a damaged entry only skips that entry.
- **Entries.** A remote entry is the local file with a short header: `AXLE`, a format version, and flags for signed and encrypted. A signed entry then carries a 32-byte HMAC of the task's hash and everything after the signature, so an entry can't be moved to another hash; an encrypted one carries a 24-byte nonce, and its body is the sealed file. Locally, entries stay plain.
- **Hashes are already portable.** [Foundations](foundations.md#hashes-and-the-cache) made the hash the same on every machine with the same files and tools, with a test that hashes a fixture from two folders.
- **HTTP.** The client uses `ureq`, a small blocking HTTP client with rustls. The server uses `axum` on `tokio`. Both reach S3 through `rusty-s3`, which signs requests without an SDK.

## Code

- **`axle-cache`:** `Store`, `Folder`, `Http`, `S3`, the entry wrapping with signing and encryption, and `Remote`, which holds a store, its mode and the on/off flag.
- **`axle-config`:** `[cache.remote]` with `url`, `team`, `signature`, `encryption` and `timeout`, a root-only section; the remote part of `cache.mode`.
- **`axle-run`:** `source` on `cache-hit`, and the `cache-stored` event.
- **`axle-engine`:** the cache hook reads from and uploads to the remote, and the settings for it.
- **`axle-cli`:** `axle login`, `axle logout`, `axle link` and `axle unlink`; tokens saved per URL in the user's configuration folder.
- **`axle-server`:** the server, its storage, tokens and eviction, and a `Dockerfile`.
- **Website:** a remote cache page, the HTTP API, and a guide to running `axle-server`.

## Tests

- **Entries:** a round trip plain, signed, encrypted and both; a changed byte, a wrong key or a moved hash is refused.
- **Stores:** `Folder` against a temporary folder; `Http` against a real `axle-server` started on a free port in the test; `S3` against a small fake S3 in the test that checks each request is signed.
- **The hook:** a miss locally and a hit remotely restores the files and copies the entry into the local cache; `remote:r` never uploads; an unreachable server prints one warning and the run passes.
- **End to end:** two copies of a fixture in two folders, each with its own local cache and one shared remote: the first runs and uploads, the second gets every task from the remote cache.
- **The server:** tokens and access, `413`, eviction, and health.

## Footprints

A server may keep, for each task of a repository, the files the task read when it last ran. In CI on Linux, where `axle-task-access` can follow a task with `ptrace`, Axle asks for them before hashing and hashes a task from that list instead of from all it declares.

- **Narrowing:** `axle-hash` keeps a declared file when the footprint says it was read, or when the footprint didn't know the file, so a new file counts until a run shows otherwise. Every `package.json` and `axle.toml` stays, since the task's own process doesn't read what Axle reads for it. Files that were read but not declared are added.
- **One command:** a footprint carries a key made of the command, variant, arguments and system. A footprint with another key is left alone.
- **Recording:** `axle-engine` gives `axle-run` a `Reads` that takes what each passing task opened, keeps the files Axle hashes and the task didn't write, and the CLI sends them when the run ends.
- **Staying correct:** a narrowed task that read a file outside its hash isn't stored. The server only adds to a footprint, so a file one branch reads stays in it for every branch.
- **Where:** only with an `http` remote, only in CI, and only on Linux; elsewhere nothing is asked and nothing changes. `axle-server` answers `404`.

## Out of scope

- A paid hosted cache. It would live in its own repository and speak the same API.
- Uploading only entries that took longer than some threshold, or compressing again on the server. They wait for a measurement.

## Decisions

1. **Blocking clients, async only in the server.** The run loop is threads, so `ureq` keeps the client simple and adds no runtime to the `axle` binary; the server handles many connections, where `axum` and `tokio` fit.
2. **S3 through `rusty-s3`, not the AWS SDK.** Signing requests is all Axle needs, and the SDK would add a large dependency tree and a runtime.
3. **The remote is read and written by default once configured,** and a laptop that shouldn't write says `remote:r`. That matches what most teams set up first: CI and laptops sharing one cache.
4. **Downloads go through the local cache,** so a remote hit is restored by the same code as a local hit and is local the next time.
5. **One signing and one encryption key, from variables, stretched with HKDF,** instead of key files or public-key signatures. A team shares one CI secret, and public-key signing can come later if a team asks for it.
6. **A server with no tokens refuses to start** unless told it's meant to be open, so a forgotten setting never exposes a cache.
7. **Saved tokens.** Tokens saved by `axle login` live in `tokens.json` in the user's configuration folder, or `AXLE_CONFIG_DIR`, readable only by the user on macOS and Linux. `axle login` checks a token with `GET /v1/status` before saving it.
8. **Refusals.** An entry the server or bucket refuses as too large (`413`) only skips that upload, with the warning `remote-cache-upload-rejected`; a read-only token stops only the uploads, with the warning `remote-cache-read-only`, and the run keeps reading; any other refusal, such as a wrong token, turns the remote cache off for the run like a network failure. `axle-server` takes entries up to `AXLE_SERVER_MAX_ENTRY`, 1 GB by default, and listens on `AXLE_SERVER_ADDRESS`, `0.0.0.0:8080` by default.
9. **Bucket addresses.** A bucket uses virtual-hosted addresses on AWS and path-style addresses when `AWS_ENDPOINT_URL` names another service, which every S3-compatible service accepts. The server and the client share one bucket client in `axle-cache`.
10. **Team names.** A team name is lowercase letters, digits, `-`, `_` and `.`, up to 64 characters, not starting or ending with `.` and not a Windows device name such as `con` or `nul`, so it can never leave the cache's folder or bucket prefix, and two teams never share a folder on a file system that ignores case or trailing dots.
11. **Open servers.** `AXLE_SERVER_OPEN` takes only `1` or `0`, and the server refuses to start with both it and tokens, so it's never unclear whether a cache is open. The server checks the token before it reads an upload's body.
12. **Folder addresses.** A folder `url` in `axle.toml` is relative to the repository's root, like `cache.dir`, and a `url` with a scheme Axle doesn't know is an error rather than a folder.
13. **Restoring trusts nothing in an entry.** Restoring an entry writes only the files its metadata lists as outputs, never a path with a `.git` part or one under a linked folder, and refuses a link that points outside the repository, so a writer to a shared cache can't plant files elsewhere in a checkout. A remote entry is restored from its downloaded file before it's kept locally, so a refused one never reaches the local cache. `axle-server` reads at most 8 uploads at once.
14. **One timeout, for lack of progress.** `timeout` under `[cache.remote]`, or `AXLE_REMOTE_CACHE_TIMEOUT`, is how long a request may go without progress: resolving, connecting, and each read and write. It isn't a cap on a whole request, so a large entry on a slow but working network still arrives; the existing five-minute cap on a whole request stays. It defaults to 30 seconds, long enough for a server that stores a large upload in a bucket before it answers, and is written as `30s` or `2m`, the same number-and-unit form as `maxAge`, in units that suit a timeout. A timeout is a network failure: one warning, then the run carries on with the local cache. A shared folder can't cancel a read the operating system has stalled, so Axle reads and writes it on a helper thread and stops waiting after the timeout; the stalled thread ends with the process.
15. **No entry unpacks to more than `maxSize`.** Entries are compressed, so a small entry could unpack to fill a disk or, in its log, the memory. Axle counts every byte it unpacks and stops at the local cache's `maxSize` (10 GB by default), deletes the file it was writing, keeps nothing of the entry and reports `cache-entry-too-large` before running the task. A dedicated setting would be one more number to explain; an entry larger than the whole cache it is kept in can't be a result the cache is meant to hold, and anyone with outputs that large already raises `maxSize`.
16. **Tokens tied to teams.** An item of `AXLE_SERVER_TOKENS` may name the teams its token may use after its access, as `name:rw@web+docs:token`. Access used to be only `r` or `rw`, so the form is new and unambiguous: team names can't hold `@`, `+`, `:` or `,`, and a token's own text, after the second `:`, is untouched. A token without teams still uses every team. Another team gets `403` with the error `the token may not use the team <team>`, which the client shows; a `403` that says `the token may only read`, or says nothing, is still taken as a read-only token.
17. **The server's connection limits are settings.** The header timeout (30 seconds) and the number of connections served at once (1,024) are fields of `Config`, so tests can shorten them, and `AXLE_SERVER_HEADER_TIMEOUT` and `AXLE_SERVER_MAX_CONNECTIONS` set them like the server's other limits.
18. **rustls with ring.** `ureq` uses rustls with the `ring` provider, set on each agent Axle builds, rather than its default of `aws-lc-rs`, a large C library whose build makes cross-compiling the release targets harder. `cargo tree -i aws-lc-rs` finds nothing.
