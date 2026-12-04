<!-- [LAYER: UI] -->
# Contributing to Dreambees Omega

Thank you for contributing! Please follow the 5-zone architecture rules in [`AGENTS.md`](AGENTS.md) and the documentation rules in [`docs/DOCS_GUIDE.md`](docs/DOCS_GUIDE.md).

## Workflow

1. Read [`AGENTS.md`](AGENTS.md) and [`docs/CODEBASE_STANDARDS.md`](docs/CODEBASE_STANDARDS.md).
2. Add the required `[LAYER: <ZONE>]` header to every new or modified file.
3. Add unit/integration tests for any new behavior or bug fix.
4. Run the full verification gate before opening a PR:
   ```bash
   npm run verify
   ```
