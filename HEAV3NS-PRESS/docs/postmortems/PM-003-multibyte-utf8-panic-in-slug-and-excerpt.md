<!-- [LAYER: UI] -->
# PM-003: Multibyte UTF-8 Boundary Slice Panics in Slug & Excerpts

- **Date**: 2026-11-08
- **Severity**: SEV-2
- **Affected Subsystem**: `src/plumbing/markdown.rs` & `src/ui/formatter.rs`
- **Related ADR**: [ADR-0001](../adr/0001-autonomous-distillation-and-deploy-and-abandon.md)
- **Resolved By**: Safe character-boundary slicing in excerpt generation and terminal formatters

---

## Summary

When an article title or markdown content contained multibyte UTF-8 characters (emojis, Japanese kanji, Arabic script, accented letters), naive string slicing (e.g. `&s[..160]`) panicked at runtime due to splitting in the middle of a 3-byte or 4-byte UTF-8 sequence, crashing the request worker.

## Root cause

In Rust, string indexing (`&s[..N]`) operates on byte offsets, not unicode scalar values or grapheme clusters. If index `N` falls inside a multi-byte sequence, Rust enforces safety by immediately panicking with `byte index N is not a char boundary`.

## Action items

1. **Immediate Mitigation**: Replaced all naive byte-slicing with character-boundary aware functions (`s.char_indices()` or `s.chars().take(limit)`).
2. **Preventative Engineering**: Added `truncate_utf8_safe` helper in `src/ui/formatter.rs` and character iterator slicing in `src/plumbing/markdown.rs`.
3. **Automated Regression Test**: Implemented `test_multibyte_excerpt_panic` in `src/plumbing/markdown.rs` and `test_truncate_multibyte_utf8` in `src/ui/formatter.rs`.

## Lessons learned

- Never slice raw byte indices on user-supplied strings without verifying `s.is_char_boundary(idx)`.
- Test suites must always include multibyte UTF-8 strings, emojis, and non-Latin alphabets.

