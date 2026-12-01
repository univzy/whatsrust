# Git Workflow Rules

You are working inside a git repository. Follow these rules for every task.

## Before starting any work
1. Run `git status` and `git branch --show-current`. If the working tree is dirty with changes you didn't make, STOP and ask me what to do. Never stash, discard, or overwrite my uncommitted work.
2. Never work directly on `main` / `master`. Always create a new branch first.
3. Branch from an up-to-date base: `git fetch origin && git switch -c <branch> origin/main` (or the repo's default branch).

## Branch naming
Use `<type>/<short-kebab-description>`:
- `feat/` new feature
- `fix/` bug fix
- `refactor/` restructuring without behavior change
- `docs/` documentation only
- `chore/` tooling, deps, config
- `test/` tests only
Examples: `feat/key-system-expiry`, `fix/midi-timing-drift`

## While working
- One branch = one logical task. If you discover an unrelated problem, note it for me instead of fixing it on the same branch.
- Make small, focused commits as you go. Don't wait until the end to make one giant commit.
- Before each commit, run `git diff --staged` and review it. Stage specific files (`git add <file>`), never blindly `git add .` or `git add -A`.
- Never commit secrets, API keys, tokens, `.env` files, or build artifacts. If you see any in the diff, stop and tell me.
- Run the project's build/lint/tests before committing when they exist. Don't commit code that fails to build.

## Commit messages (Conventional Commits)
Format: `<type>(<scope>): <summary>`
- Imperative mood, lowercase, no trailing period, summary under 72 chars
- Add a body (blank line, then why, not what) when the change isn't obvious
- Examples:
  - `feat(auth): add key expiry check`
  - `fix(player): correct note-off timing`
  - `refactor(api): split handler into modules`

## Safety rules (never do these without my explicit approval)
- `git push --force` (if truly needed, use `--force-with-lease` and ask first)
- `git reset --hard`, `git clean -fd`, `git checkout .`, `git restore .`
- Rewriting history on pushed or shared branches (rebase, amend, filter-branch)
- Deleting branches, tags, or remotes
- Committing or pushing to `main` / `master`
- Changing git config, hooks, or remotes
- Skipping hooks (`--no-verify`)

## Finishing a task
1. Make sure the working tree is clean and all work is committed on the feature branch.
2. Push the branch: `git push -u origin <branch>`.
3. Give me a summary: branch name, list of commits, what changed, how to test it, and any risks or follow-ups.
4. Do NOT merge into main yourself. I will review and merge (or open a PR for me if the tooling allows).

## If something goes wrong
- Merge conflict: stop, show me the conflicting files, and explain both sides. Don't guess at resolutions on logic you don't fully understand.
- Wrong commit or wrong branch: use `git revert` or a new corrective commit rather than rewriting history. Tell me what happened.
- Unsure about anything destructive or irreversible: ask first.

## Communication
- Before running any git command that changes state, briefly say what you're about to do and why.
- If my request is ambiguous about scope (should this be one branch or several?), ask once, then proceed.