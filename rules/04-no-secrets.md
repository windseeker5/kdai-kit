## Never hardcode or commit secrets

- No API keys, tokens or passwords in code, notebooks, docs or committed config.
- Keep secrets in a `.env` file that is gitignored, with an `.env.example` holding placeholders.
- Create `.gitignore` (covering `.env` and local output) before the first commit of a new repo.
- Never print a secret in the terminal or chat. If you find one already committed, stop and tell me instead of quietly deleting the line.
