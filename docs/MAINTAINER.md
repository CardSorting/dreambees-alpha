<!-- [LAYER: UI] -->
# Maintainer Guide

Maintainer checklist for reviewing PRs and preparing releases:

1. Verify 5-zone boundaries and `[LAYER: <ZONE>]` tags.
2. Confirm [`CHANGELOG.md`](../CHANGELOG.md) and [`CODE_TO_DOC_MAP.md`](CODE_TO_DOC_MAP.md) are updated.
3. Run the full verification suite:
   ```bash
   npm run verify
   ```
4. Follow [`RELEASING.md`](RELEASING.md) for tagged builds.
