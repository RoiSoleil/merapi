# Claude instructions

When investigating or fixing compiler behavior in this repository, read
[docs/local-tools.md](docs/local-tools.md) first. On the development machine it describes
the local tools installed in `~/.local/bin`:

- `merapi-probe` to compare javac, Merapi (`--mode=javac`, `--mode=ecj`) and ECJ;
- `merapi-upstream` to search the local javac and ECJ sources;
- `merapi-quick` to run the fixture oracle on selected fixtures;
- `merapi-triage` for differential scans, log clustering and reproducer reduction;
- `merapi-claim`, `merapi-status` and `merapi-cleanup` for coordination;
- `merapi-build` for shared release builds.

If the checkout contains local `AGENTS.md`, `CURRENT.md` or `HANDOFF-OPENCODE.md`, read
them for machine-specific state and rules. Do not commit those local files.
