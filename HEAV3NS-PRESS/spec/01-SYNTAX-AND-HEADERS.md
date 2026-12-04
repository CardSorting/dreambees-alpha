<!-- [LAYER: DOMAIN] -->
# 01 — Syntax, Headers, & Placement Rules

## 1. Header Tag Format

Every source file in HEAV3NS-PRESS must include a standardized layer tag within the first line (or directly beneath the shebang for scripts):

### Rust Source Files (`.rs`)
```rust
// [LAYER: <ZONE>]
```
Where `<ZONE>` is one of `DOMAIN`, `CORE`, `INFRASTRUCTURE`, `PLUMBING`, or `UI`.

### Markdown Documents (`.md`)
```markdown
<!-- [LAYER: <ZONE>] -->
```

### Shell Scripts (`.sh`)
```bash
#!/usr/bin/env bash
# [LAYER: UI]
```

---

## 2. Principle of Geographic Alignment (PGA)

Physical path determines expected zone:

| Directory Pattern | Expected Header |
| :--- | :--- |
| `src/domain/**`, `spec/**` | `[LAYER: DOMAIN]` |
| `src/core/**`, `workflows/**` | `[LAYER: CORE]` |
| `src/infrastructure/**` | `[LAYER: INFRASTRUCTURE]` |
| `src/plumbing/**` | `[LAYER: PLUMBING]` |
| `src/ui/**`, `docs/**`, `templates/**`, `scripts/**` | `[LAYER: UI]` |

---

## 3. Placement Exceptions

Composition roots (`src/main.rs`, `src/lib.rs`) and repository root documentation are classified under `UI` as the presentation and entrypoint layer.

