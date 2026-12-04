<!-- [LAYER: DOMAIN] -->
# 01 — Syntax, Header Tags, and Geographic Alignment

## 1. Archetypal Primacy: The `[LAYER: <ZONE>]` Tag

Every source file in a Joyzoned repository must declare its architectural zone near the top of the file using a `[LAYER: <ZONE>]` header tag.

### 1.1 Canonical Zone Identifiers
The `<ZONE>` value is case-insensitive when parsed, always normalized to uppercase in headers and lowercase in metrics:
- `DOMAIN`
- `CORE`
- `INFRASTRUCTURE`
- `PLUMBING` (or `UTILS`, which is a canonical alias that normalizes to `plumbing`)
- `UI`

### 1.2 Canonical Regex Pattern
Validators extract the zone tag using the following case-insensitive regular expression evaluated across the **first 10,000 characters** (`10KB`) of the file:

```regex
/\[LAYER:\s*(DOMAIN|CORE|INFRASTRUCTURE|PLUMBING|UI|UTILS)\s*\]/i
```

Scanning the first 10,000 characters ensures license headers do not hide the `[LAYER: <ZONE>]` declaration while still enforcing top-of-file primacy.

---

## 2. Multi-Language Comment Style Registry

Joyzoning is language-agnostic. The `[LAYER: <ZONE>]` tag uses the idiomatic comment syntax of the host language:

| Style Family | File Extensions | Canonical Header Format |
| :--- | :--- | :--- |
| **`JSDOC`** | `.ts`, `.tsx`, `.js`, `.jsx`, `.mjs`, `.cjs`, `.java` | `/** [LAYER: DOMAIN] */` |
| **`SLASH`** | `.go`, `.rs`, `.c`, `.cpp`, `.cc`, `.h`, `.hpp`, `.proto`, `.grit`, `.swift`, `.kt`, `.cs` | `// [LAYER: CORE]` |
| **`HASH`** | `.py`, `.sh`, `.bash`, `.zsh`, `.rb`, `.yaml`, `.yml`, `.toml`, `.env`, `.dockerfile`, `Dockerfile` | `# [LAYER: INFRASTRUCTURE]` |
| **`DASH`** | `.sql`, `.lua`, `.hs`, `.elm` | `-- [LAYER: PLUMBING]` |
| **`HTML`** | `.md`, `.html`, `.htm`, `.xml`, `.vue`, `.svelte`, `.svg` | `<!-- [LAYER: UI] -->` |

---

## 3. Header Placement & Auto-Healing Rules

When stamping or auto-healing (`--heal`) a `[LAYER: <ZONE>]` tag into a file, respect two structural prefixes:

1. **Shebang Preservation (`#!`)**:
   If a script starts with `#!/usr/bin/env node`, `#!/usr/bin/env python3`, or `#!/bin/sh`, the `#!` line **must remain on Line 1**. Insert the `[LAYER: <ZONE>]` comment immediately on **Line 2**.

2. **YAML Frontmatter Preservation (`---`)**:
   If a Markdown (`.md`) file begins with YAML frontmatter delimited by `---` on Line 1, place the `<!-- [LAYER: <ZONE>] -->` tag immediately **after** the closing `---` delimiter.

3. **Standard Files**:
   For all other files, place the `[LAYER: <ZONE>]` header on **Line 1**.

---

## 4. Principle of Geographic Alignment (PGA)

A file's declared `[LAYER: <ZONE>]` header must match its physical directory path.

### 4.1 Default Canonical Directory Mapping

| Physical Path Segment | Expected Canonical Zone |
| :--- | :--- |
| `/domain/` | `domain` |
| `/core/` | `core` |
| `/infrastructure/`, `/adapters/`, `/services/`, `/integrations/`, `/hosts/` | `infrastructure` |
| `/plumbing/`, `/utils/` | `plumbing` |
| `/ui/`, `/webview-ui/`, `/frontend/`, `/views/`, `/cli/`, `/components/` | `ui` |

### 4.2 Custom Path Mapping (`spider.spec.json` / `stability.config.json`)
Projects with custom directory conventions can declare explicit prefix mappings in `spider.spec.json` or `stability.config.json`.

---

## 5. Content-Based Zone Inference

When migrating an untagged codebase or running `joy-check --heal`, the zone inference algorithm determines the appropriate zone in strict priority order:
1. **Path Geography First**
2. **Content Heuristics Second**

