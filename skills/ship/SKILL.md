---
name: ship
description: Commit, push and open a pull request for the current branch. Use when the user says "ship it", "commit and push", "open a PR" or "make a pull request".
---

# Ship

The user's words are the approval: "ship it" means every step below, without stopping to ask. Stop only for a real blocker (not signed in, failing checks, merge conflict) and say what you need.

## Steps

1. **Look first.** `git status` and `git diff`. Note anything that should not be committed: `.env`, keys, logs, generated files, anything gitignored. If a secret is in the diff, stop and tell the user.
2. **Branch.** On `main` or `master`, create a branch with a short descriptive name (`git switch -c add-login-page`). Never commit straight to `main`.
3. **Commit.** Stage the specific files with `git add <files>` (never `git add -A`). One commit, a short subject in the imperative ("Add login page"), and a few bullet lines in the body if the change needs them.
4. **Push.** `git push -u origin <branch>`. Never force-push.
5. **Open the pull request.**
   - If `gh` is installed and signed in (`gh auth status`): `gh pr create --fill`, then show the link.
   - Otherwise print the compare link: `https://github.com/<owner>/<repo>/compare/<branch>?expand=1` (get owner and repo from `git remote get-url origin`) and ask the user to click **Create pull request**.
6. **Merge only if asked** ("ship it and merge"): `gh pr merge --squash --delete-branch`, then `git switch main && git pull`.

## Report

One or two lines: the branch, the commit subject and the pull request link.
