# Instructions for AI coding agents

Read [CONTRIBUTING.md](CONTRIBUTING.md) first; its house rules apply to you too. [docs/architecture.md](docs/architecture.md) shows how the repository is laid out. These rules come on top:

- Put code in the crate or package that already owns the job. A new one needs a README and a row in `docs/architecture.md`.
- Every error and warning has a page under `website/src/content/docs/docs/messages/`.
- On the website, show package manager commands with the `PackageManagerCommand` component.
- Update the website, `docs/`, the READMEs and `CHANGELOG.md` along with the code they describe.
- Before calling a change finished, run `pnpm check`, `pnpm build`, `pnpm test` and `cargo deny check`.
- Don't rewrite history or force-push unless the maintainer asks for it.
