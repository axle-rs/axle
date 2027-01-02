---
title: Remote cache
description: Share task results across machines, teammates and CI, through axle-server, an S3 bucket, an Azure container or a shared folder.
---

```sh
axle link <url> [--team <team>]
axle unlink
axle login [<url>] [--team <team>]
axle logout [<url>]
```

The [local cache](/docs/reference/cache/) makes a second run on one machine instant. A remote cache does the same across machines: CI builds a commit once, and every teammate who checks it out gets the results instead of building again.

```toml
[cache.remote]
url = "https://cache.example.com"
team = "web"
```

With `[cache.remote]` in the root `axle.toml`, `axle run` and `axle watch` look in the remote cache for every task the local cache misses, and upload every result they store. A task from the remote cache is copied into the local cache, so the next hit needs no network, and its output says so:

```text
@acme/web#build  cached remotely, replaying output (6c0d5e93)
```

[Axle Cloud](/docs/cloud/) is a hosted remote cache with a history of every run, for teams that would rather not run one themselves.

## Where the cache lives

`url` says where the entries are kept:

| `url`                                                      | What it is                                                                                                   |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| `https://…` or `http://…`                                  | an [`axle-server`](#running-axle-server), or any server that speaks the [HTTP API](#the-http-api)            |
| `s3://bucket/prefix`                                       | a bucket of AWS S3 or a service that speaks its API, such as Cloudflare R2, Google Cloud Storage or MinIO    |
| `azure://account/container/prefix`                         | a container of Azure Blob Storage, or a service that speaks its API, such as Azurite                         |
| a folder, such as `//fileserver/axle` or `/mnt/axle-cache` | a network folder that CI and the team share; in `axle.toml`, a relative path starts at the repository's root |

`team` keeps the entries of different teams or repositories apart in one place. It defaults to `default`, and may hold up to 64 lowercase letters, digits, `-`, `_` and `.`, but not start or end with `.` or be a Windows device name, such as `con`, `nul`, `aux`, `prn`, `com1` or `lpt1`.

A bucket uses the usual AWS variables: `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` and `AWS_SESSION_TOKEN` for the credentials, and `AWS_REGION` (or `AWS_DEFAULT_REGION`, `us-east-1` without either). For a service other than AWS, `AWS_ENDPOINT_URL_S3` (or `AWS_ENDPOINT_URL` without it) gives its address, such as `https://<account>.r2.cloudflarestorage.com`. The credentials need `s3:GetObject`, `s3:PutObject` and `s3:ListBucket`; without `s3:ListBucket`, AWS answers a missing entry with `403` and Axle takes it for a refusal. Entries are kept as `<prefix>/<team>/<hash>.axle`; a bucket's own lifecycle rules remove old ones.

An Azure container takes the storage account's key in `AZURE_STORAGE_KEY`, which signs each request, or a shared access signature in `AZURE_STORAGE_SAS_TOKEN`, which needs read, write and create permissions. Without either, Axle asks without credentials, which a container only answers if it's public. `AZURE_STORAGE_ENDPOINT` gives the address of a service other than Azure, such as `http://127.0.0.1:10000/devstoreaccount1` for Azurite. Entries are kept as blobs named `<prefix>/<team>/<hash>.axle`; a lifecycle management policy removes old ones.

## Reading and writing

Without a `remote:` part in the [cache mode](/docs/reference/run/#caching), a configured remote cache is read and written. A laptop that shouldn't add entries reads only:

| `--cache`, `AXLE_CACHE` or `mode` | Local cache      | Remote cache     |
| --------------------------------- | ---------------- | ---------------- |
| `local:rw` (the default)          | read and written | read and written |
| `local:rw,remote:r`               | read and written | read only        |
| `local:rw,remote:w`               | read and written | written only     |
| `remote:off`                      | read and written | not used         |
| `none`                            | not used         | not used         |

`--force` reads neither, and still writes both.

Uploads run in the background while other tasks run. When the run ends Axle waits for those still going for up to 30 seconds, then [warns](/docs/messages/remote-cache-upload-unfinished/) about any it had to give up on.

A network failure never fails a build. The first one prints [a warning](/docs/messages/remote-cache-unreachable/), and the run carries on with the local cache alone. A request that makes no progress for `timeout` under `[cache.remote]`, 30 seconds unless set to something like `"10s"` or `"2m"`, counts as a network failure, so a server that has stopped answering costs a run at most that long. A token that [may only read](/docs/messages/remote-cache-read-only/) warns once and the run keeps reading. An entry that can't be used, such as one with a signature that doesn't match, is [skipped](/docs/messages/remote-cache-entry-refused/) and its task runs. Whatever is in the cache, Axle only writes the files an entry lists as its outputs, never inside `.git` or through a linked folder, refuses links that point outside the repository, and [stops unpacking](/docs/messages/cache-entry-too-large/) an entry that grows past the local cache's `maxSize`.

With `--json`, a hit says where it came from, `{ "event": "cache-hit", "task", "hash", "savedMs", "source": "remote" }`, and every stored result is `{ "event": "cache-stored", "task", "hash", "remote" }`, with `remote` true when it was also handed to the remote cache.

## Settings from variables

The address, the team, the timeout and the secrets can come from variables, so CI needs no change to `axle.toml`. A variable wins over the file. `signature` and `encryption` themselves are only set in `axle.toml`, so every machine agrees on them.

| Variable                           | Setting                                                                                             |
| ---------------------------------- | --------------------------------------------------------------------------------------------------- |
| `AXLE_REMOTE_CACHE_URL`            | `url`                                                                                               |
| `AXLE_REMOTE_CACHE_TEAM`           | `team`                                                                                              |
| `AXLE_REMOTE_CACHE_TOKEN`          | the token for an `axle-server`, which wins over one saved by `axle login`                           |
| `AXLE_REMOTE_CACHE_SIGNATURE_KEY`  | the secret entries are signed with                                                                  |
| `AXLE_REMOTE_CACHE_ENCRYPTION_KEY` | the secret entries are encrypted with                                                               |
| `AXLE_REMOTE_CACHE_ID_TOKEN`       | an identity token from the CI, [exchanged for a token](#ci-without-a-stored-token) when none is set |
| `AXLE_REMOTE_CACHE_REPORTS`        | `reports`                                                                                           |
| `AXLE_REMOTE_CACHE_LOGS`           | `logs`                                                                                              |
| `AXLE_REMOTE_CACHE_TIMEOUT`        | `timeout`                                                                                           |

A GitHub Actions job that writes to the team's server, in a repository that uses pnpm; with npm, Yarn, Bun, nub or aube, run `axle` through that package manager instead:

```yaml
- run: pnpm axle run build test --affected
  env:
      AXLE_REMOTE_CACHE_URL: https://cache.example.com
      AXLE_REMOTE_CACHE_TOKEN: ${{ secrets.AXLE_CACHE_TOKEN }}
```

## Connecting a repository

`axle link` writes `[cache.remote]` into the root `axle.toml`, keeping the rest of the file as it is:

```text
$ axle link https://cache.example.com --team web
Linked this repository to the remote cache at https://cache.example.com for the team web and saved the address in axle.toml. Log in with axle login, or set AXLE_REMOTE_CACHE_TOKEN in CI.
```

`axle link <url> --reports` also writes `reports = true`, for a server that keeps [run reports](#run-reports).

`axle unlink` takes `[cache.remote]` out of the root `axle.toml` again, with its `team`, `signature`, `encryption`, `reports` and `timeout`, and `[cache]` too when nothing else is left in it. A token saved with `axle login` stays until `axle logout`.

## Logging in

A token is never written to the repository. `axle login` asks for one, checks it with the server and saves it for that address in your user's configuration folder: `%APPDATA%\axle\tokens.json` on Windows, `~/Library/Application Support/axle/tokens.json` on macOS and `$XDG_CONFIG_HOME/axle/tokens.json` (`~/.config/axle/tokens.json` without it) on Linux, or in `AXLE_CONFIG_DIR` when it's set. On macOS and Linux only your user can read the file.

```text
$ axle login
Token:
Logged in to https://cache.example.com: this token may read from the cache. It's saved in /home/sam/.config/axle/tokens.json.
```

Without an address, both commands use `AXLE_REMOTE_CACHE_URL` or the repository's `url`, and `axle login` checks the token against `AXLE_REMOTE_CACHE_TEAM` or the repository's `team` unless `--team` names another. Only an `axle-server` takes a token: a bucket uses the `AWS_*` variables, a container the `AZURE_STORAGE_*` variables, and a folder needs nothing. The token can also be piped in, such as `echo "$TOKEN" | axle login https://cache.example.com`. `axle logout` forgets it.

## Signed and encrypted entries

```toml
[cache.remote]
url = "s3://acme-axle-cache"
signature = true
encryption = true
```

- `signature = true` signs every uploaded entry with HMAC-SHA256 and the secret in `AXLE_REMOTE_CACHE_SIGNATURE_KEY`, and refuses every download without a matching signature. Only someone with the secret can add entries the team will use, and an entry can't be moved to another task's hash.
- `encryption = true` encrypts every entry with XChaCha20-Poly1305 and the secret in `AXLE_REMOTE_CACHE_ENCRYPTION_KEY` before it leaves the machine, so the server, the bucket or the folder never sees what's inside.
- A secret is any text of at least 32 characters, such as the output of `openssl rand -base64 48`. Axle derives the actual keys from it with HKDF-SHA256, so the two settings can even share one secret. Every machine that shares the cache needs the same settings and secrets. A secret that is [missing](/docs/messages/remote-cache-key-missing/) or [too short](/docs/messages/remote-cache-key-too-short/) stops the run.

The local cache always keeps entries as they are.

### Builds you don't trust

Whoever can write to the cache decides what everyone who reads from it gets: a build of a pull request from a fork could store a result under the hash of a task on `main`. Give such builds a way to read and no way to write:

- with `axle-server`, a token whose access is `r` in `AXLE_SERVER_TOKENS`;
- with a bucket, credentials that may only read, and with a container, a shared access signature with only read permission;
- with either, `AXLE_CACHE=local:rw,remote:r`.

With `signature = true`, keeping `AXLE_REMOTE_CACHE_SIGNATURE_KEY` away from those builds is enough, because Axle refuses every entry that wasn't signed with it.

## Running axle-server

`axle-server` is a small HTTP server for the remote cache, in the Docker image `ghcr.io/axle-rs/axle-server` and as a binary on each GitHub release:

```sh
docker run -p 8080:8080 -v axle-cache:/data \
  -e AXLE_SERVER_TOKENS="ci:rw:$CI_TOKEN,dev:r:$DEV_TOKEN" \
  ghcr.io/axle-rs/axle-server
```

It's set up with variables:

| Variable                      | Meaning                                                                                                                                                                 | Default                   |
| ----------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------- |
| `AXLE_SERVER_TOKENS`          | `name:access:token` items separated by commas, where access is `r` or `rw`, and may name the token's [teams](#tokens-for-some-teams); each token at least 16 characters | none                      |
| `AXLE_SERVER_OPEN`            | `1` lets anyone read and write without a token, such as on a private network; not together with tokens                                                                  | `0`                       |
| `AXLE_SERVER_STORAGE`         | a folder, or `s3://bucket/prefix` with the `AWS_*` variables above                                                                                                      | `data`, `/data` in Docker |
| `AXLE_SERVER_ADDRESS`         | the address and port to listen on                                                                                                                                       | `0.0.0.0:8080`            |
| `AXLE_SERVER_MAX_AGE`         | in a folder, entries unused for this long are removed, such as `14d` or `12h`                                                                                           | `14d`                     |
| `AXLE_SERVER_MAX_SIZE`        | in a folder, above this size the least recently used entries are removed, such as `100GB`                                                                               | `100GB`                   |
| `AXLE_SERVER_MAX_ENTRY`       | entries larger than this are refused with `413`                                                                                                                         | `1GB`                     |
| `AXLE_SERVER_HEADER_TIMEOUT`  | a connection that takes longer than this to send a request's headers is closed, such as `30s` or `2m`                                                                   | `30s`                     |
| `AXLE_SERVER_MAX_CONNECTIONS` | the most connections served at once; more wait until one closes                                                                                                         | `1024`                    |

A server with no tokens refuses to start unless `AXLE_SERVER_OPEN=1` says it's meant to be open, so a forgotten setting never exposes a cache. Tokens are compared in constant time and never logged. The server removes old entries once an hour, logs one line per request, and serves `GET /v1/health` for load balancers. `axle-server --help` lists these variables and `axle-server --version` prints its version. Put it behind a proxy that terminates HTTPS when it's reached over the internet.

### Tokens for some teams

A token without teams may use every team. To keep one to some teams, put them after its access with `@`, separated by `+`:

```sh
AXLE_SERVER_TOKENS="ci:rw:$CI_TOKEN,web-ci:rw@web:$WEB_TOKEN,docs:r@docs+guides:$DOCS_TOKEN"
```

Here `ci` reads and writes every team, `web-ci` reads and writes only `web`, and `docs` only reads `docs` and `guides`. Asked for another team, the server answers `403` with `{ "error": "the token may not use the team api" }`, and Axle [warns](/docs/messages/remote-cache-unreachable/) once and carries on with the local cache.

## CI without a stored token

A server can trust a repository's CI instead of a token kept in its secrets. When no token is set and none is saved by `axle login`, Axle looks for an identity the CI vouches for:

- `AXLE_REMOTE_CACHE_ID_TOKEN`, an identity token the CI put there. On GitLab CI, name it under `id_tokens` with the server's address as `aud`.
- On GitHub Actions, a job with `permissions: id-token: write` lets Axle ask for one itself, with the server's address as the audience.

Axle sends it once as `POST /v1/token?team=<team>` with the body `{ "token": "<identity token>" }`. A server that trusts the repository answers `200` with `{ "token": "<token>" }`, which Axle uses for the rest of the run. Any other answer, such as the `404` of `axle-server`, means the run goes on without a token.

```yaml
permissions:
    contents: read
    id-token: write
```

## Run reports

A server can keep the history of a team's runs: which tasks ran, how long they took, and which came from the cache. `axle-server` only stores cache entries, so this is for a server built for it.

```toml
[cache.remote]
url = "https://cache.example.com"
reports = true
```

With `reports = true`, or `AXLE_REMOTE_CACHE_REPORTS=true`, Axle sends one request when `axle run` or `axle exec` ends, with the same token and team as the cache. The cache's access doesn't matter: `--cache local:rw,remote:off` still sends the report. A report that [can't be sent](/docs/messages/run-report-not-sent/) is a warning, and the run's results and exit code don't change.

The request is `POST /v1/runs?team=<team>` with a JSON body:

| Field         | Meaning                                                                                                                                                                                                                                            |
| ------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `repository`  | the repository's name, such as `acme/shop`: from `AXLE_REPOSITORY`, `GITHUB_REPOSITORY`, `CI_PROJECT_PATH`, `BITBUCKET_REPO_FULL_NAME` or, on Azure Pipelines, `BUILD_REPOSITORY_URI` in CI, else from the `origin` remote, else the folder's name |
| `url`         | the repository's web address, such as `https://github.com/acme/shop`, from the CI's variables or the `origin` remote without its credentials; `null` when there is none                                                                            |
| `branch`      | the branch, from the CI's variables or from git; `null` when there is none, as on a detached commit                                                                                                                                                |
| `commit`      | the commit's hash, from the CI's variables or from git                                                                                                                                                                                             |
| `message`     | the subject line of the last commit that isn't a merge, from git                                                                                                                                                                                   |
| `author`      | that commit's author name, from git                                                                                                                                                                                                                |
| `pullRequest` | the pull or merge request's number in CI, else `null`                                                                                                                                                                                              |
| `build`       | the id of the [distributed build](/docs/reference/distributed-builds/) the run started, else `null`                                                                                                                                                |
| `ci`          | whether `CI` is set                                                                                                                                                                                                                                |
| `report`      | what [`--summarize`](/docs/reference/run/#caching) writes: `formatVersion`, `version`, `title`, `startedAt`, `finishedAt` and `tasks`                                                                                                              |

Any `2xx` answer counts as kept. `404` means the server doesn't keep reports, and `401` and `403` mean what they do for the cache.

The answer may be a JSON object with a `url`, the page that shows the run, and a `summary` in Markdown. Axle prints the `url` after the run, and on GitHub Actions it adds the `summary` to the job's summary.

### Task logs

With `logs = true` as well, or `AXLE_REMOTE_CACHE_LOGS=true`, each task in the report also carries what it printed:

| Field       | Meaning                                                                                              |
| ----------- | ---------------------------------------------------------------------------------------------------- |
| `output`    | the task's output, both streams in the order they arrived; the last 32 KB of it when it printed more |
| `outputCut` | `true` when the start of the output was left out                                                     |

A report carries up to 1 MB of output, failed tasks first; tasks past that go without the two fields. Output can hold secrets that a task prints, so turn this on only for a server you trust with them. It does nothing without `reports`.

## Footprints

A server can keep each task's footprint: the files of the repository the task read when it ran. Axle then hashes the task from that list instead of from all its declared [inputs](/docs/reference/configuration/#inputs). `axle-server` doesn't keep footprints; [Axle Cloud](/docs/cloud/footprints/) does, for repositories that switch them on.

This happens only in CI on Linux, where Axle can follow the files a task opens, and only with a remote cache at an `http://` or `https://` address that runs may read.

Before hashing, Axle sends `POST /v1/footprints/wanted?team=<team>` with the `repository`'s name and the ids of the `tasks` it is about to run. A `200` answer holds `footprints`, an object from task id to:

| Field   | Meaning                                                                             |
| ------- | ----------------------------------------------------------------------------------- |
| `key`   | which command the footprint belongs to: a hash of the command, arguments and system |
| `read`  | the files the task read, from the repository's root                                 |
| `known` | the files the task declared when it was followed, read or not                       |

Any other answer means no footprints, and Axle hashes every task from its declared inputs.

With a `200` answer, a task whose `key` matches is hashed from its declared files that are in `read` or missing from `known`, every `package.json` and `axle.toml` among them, and the other files in `read`. Each task that really runs is followed, and when the run ends Axle sends `POST /v1/footprints?team=<team>` with the `repository` and the `footprints` it recorded, in the same shape. That needs a token that may write. Lists that [can't be sent](/docs/messages/footprints-not-sent/) are a warning.

A followed task that read a file its hash didn't cover isn't stored in the cache on that run.

## The HTTP API

Any server that answers these requests works as a remote cache. Every request but `health` carries `Authorization: Bearer <token>`, and `team` defaults to `default`.

| Request                             | Answer                                                                          |
| ----------------------------------- | ------------------------------------------------------------------------------- |
| `GET /v1/health`                    | `200` with `{ "status": "ok", "version" }`                                      |
| `GET /v1/status?team=<team>`        | `200` with `{ "access": "r" }` or `{ "access": "rw" }`, `401` for a wrong token |
| `HEAD /v1/cache/<hash>?team=<team>` | `200` if the entry exists, `404` if not                                         |
| `GET /v1/cache/<hash>?team=<team>`  | `200` with the entry's bytes, `404` if not                                      |
| `PUT /v1/cache/<hash>?team=<team>`  | `201` once stored, `403` for a read-only token, `413` if it's too large         |
| `DELETE /v1/cache?team=<team>`      | `200` with the `{ "entries", "bytes" }` removed, `403` for a read-only token    |

`DELETE` takes `olderThan=<seconds>` to remove only the entries not used for that long, as [`axle cache clean --remote`](/docs/reference/cache/#the-remote-cache) does. `<hash>` is 64 lowercase hexadecimal characters, and a wrong hash or team is `400`. A token that may not use the team gets `403` for every request. Errors carry `{ "error": "…" }`; Axle shows the error of a `403`, and takes a `403` to an upload as a read-only token unless its error says otherwise. An entry is a file the server never looks inside: `AXLE`, a format version and flags for signing and encryption, then the signature and nonce when there are any, then the compressed entry.
