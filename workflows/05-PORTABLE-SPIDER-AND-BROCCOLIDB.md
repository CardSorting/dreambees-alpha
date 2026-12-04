<!-- [LAYER: CORE] -->
# 05 — Operational Playbook: Portable Spider, JoyRide, and Storage

This workflow defines how coding agents and CI pipelines combine JoyRide, Spider, and storage substrates into a self-verifying execution loop.

---

## 1. Fast Pre-Edit Check & Structural Verification

Before editing a high-coupling module:
```bash
cargo test
node bin/joy-check.mjs . --theme strict
```

---

## 2. Governed Proof-Before-Mutation Pipeline

1. **Audit First**: Verify current layer alignment and compiler health before editing.
2. **Execute Inward**: Implement pure Domain and Plumbing changes before modifying Core or UI callers.
3. **Verify Post-Edit**: Confirm zero compiler errors and 100% Joyzoning conformance.

