<!-- [LAYER: UI] -->
# Releasing

1. Ensure `npm run verify` passes on a clean working tree.
2. Archive [`docs/changelog/unreleased.md`](changelog/unreleased.md) into a versioned slice and update [`CHANGELOG.md`](../CHANGELOG.md).
3. Bump version in [`Cargo.toml`](../Cargo.toml), [`package.json`](../package.json), and [`frontend/package.json`](../frontend/package.json).
4. Tag the release commit (`vX.Y.Z`).
