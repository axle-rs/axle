# Security Policy

Axle runs your build commands, stores their outputs in a cache that machines can share, and downloads and runs the plugins a repository lists. Problems in any of these are serious, and we want to hear about them.

## Supported versions

Only the latest release gets security fixes.

## Reporting a vulnerability

Please don't report security problems in public issues, pull requests or discussions. Use GitHub's private reporting instead: open the repository's **Security** tab and click **Report a vulnerability**. Only the maintainers can see the report.

Include:

- what you found, and the version of Axle and the system you found it on
- the steps, or a small repository, that reproduce it
- what an attacker could do with it

## What to expect

You'll get a reply within a week. We'll confirm the problem, tell you how we plan to fix it, and keep you updated until the fix is released. We then publish a security advisory, and credit you in it unless you'd rather stay anonymous. Please give us the chance to release a fix before you make the problem public.

## What counts

Axle treats these as untrusted, so a way around any of them is a vulnerability:

- **Cache entries.** Restoring an entry, local or remote, must never write outside the outputs it lists, into `.git`, or through a link that leaves the repository. A signed entry that was tampered with must be refused.
- **Plugin downloads.** A plugin whose contents don't match the hash recorded in `axle.toml` must never be unpacked or run.
- **`axle-server`.** A request without a valid token must not read or write entries, and a read-only token must not write.
- **Secrets.** Tokens and keys must never be written into the repository, the cache or Axle's output.
- **The editor extensions.** They must do nothing in a workspace the editor doesn't trust.

These are how Axle is meant to work, so they aren't vulnerabilities:

- A repository's scripts, tasks, hooks, generators and plugins run with your permissions. Running `axle` in a repository means trusting it, as running its package manager does.
- Anyone who can write to a remote cache can change what the people who read from it get. Turn on `signature` so only holders of the key can.
