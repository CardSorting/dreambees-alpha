<!-- [LAYER: UI] -->
# Documentation Guide

This guide defines the documentation system for **Dreambees Omega**, adapted from GALXAI's Diátaxis-inspired conventions.

## Principles

1. **Documentation follows implementation.** Claims about behavior link to the owning code or test.
2. **Use relative links.** Internal Markdown links must resolve within the repository and must never use `file:///Users/...` paths.
3. **Make indexes complete.** Every document in `docs/` is linked from [`docs/README.md`](README.md).
4. **Treat documentation as a change surface.** Update [`CODE_TO_DOC_MAP.md`](CODE_TO_DOC_MAP.md) and [`CHANGELOG.md`](../CHANGELOG.md) when behavior changes.

## Required Style

- Start every Markdown file in `docs/` and the repo root with `<!-- [LAYER: UI] -->`.
- Use one H1 title, sentence-case section headings, short paragraphs, and tables for structured comparisons.
- Use fenced code blocks with explicit language identifiers (`bash`, `rust`, `json`, `toml`).
- Document environment variables with their defaults and security implications.
