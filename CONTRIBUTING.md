# Contributing to WhatsRust

## Report a bug or request a feature

Search open and closed issues first. If you find a match, add any new information to that issue. [Search GitHub issues](https://github.com/univzy/whatsrust/issues?q=is%3Aissue)

Choose **Bug report** for unexpected behavior or incorrect documentation. Include the smallest Rust example, CLI command, HTTP request, or Docker command that reproduces it. Choose **Feature request** to explain what you need and how you would use it. [Open an issue](https://github.com/univzy/whatsrust/issues/new/choose)

Remove phone numbers, chat IDs, message contents, API tokens, pairing QR codes, and link codes from examples and logs. Keep SQLite session files private because they contain linked-device credentials.

## Set up a checkout

Clone `univzy/whatsrust` if you have push access, or fork it and clone your fork. Install the stable Rust toolchain and a native compiler for SQLite. [Build requirements](README.md#requirements)

```sh
rustup component add --toolchain stable rustfmt clippy
cargo +stable build --locked
```

Run `git status` and `git branch --show-current` before editing. If you find uncommitted work you did not make, check with its owner before continuing. Fetch the latest upstream `main` and create one branch for the change. In a direct clone, use `git fetch origin` and branch from `origin/main`. In a fork, run `git fetch https://github.com/univzy/whatsrust.git main` and branch from `FETCH_HEAD`. Name the branch `<type>/<short-kebab-description>`, such as `fix/media-download`. [Git workflow rules](docs/gitrules.md)

## Make and verify the change

- Keep changes focused. Add a regression test when a bug fix changes observable behavior, and update the relevant guide when a public function, command, or endpoint changes. [Project layout](README.md#project-layout)
- Run the checks from the directory containing `Cargo.toml` before you commit. The workspace tests run without a WhatsApp account.

```sh
cargo +stable fmt --all -- --check
cargo +stable clippy --locked -p whatsrust -p whatsrust-proto --all-targets --no-deps -- -D warnings
cargo +stable test --locked --workspace -- --test-threads=1
cargo +stable check --locked -p whatsrust --no-default-features
```

## Submit a pull request

1. Stage specific files and review `git diff --staged` for unintended changes, credentials, and generated artifacts.
2. Keep commits small and use Conventional Commits such as `fix(media): handle truncated downloads`. Keep the subject lowercase, imperative, and under 72 characters, with no trailing period.
3. Push your branch with `git push -u origin <branch>` and open a pull request targeting `univzy/whatsrust:main`. Explain the change, link any related issue, and list the checks you ran and any follow-ups.
4. Address review comments and check the Rust CI results before asking a maintainer to merge. [Rust CI workflow](.github/workflows/ci.yml)
