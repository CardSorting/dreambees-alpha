<!-- [LAYER: CORE] -->
# Workflow 03 — Adopting HEAV3NS-PRESS in Existing Systems

## 1. Incremental Brownfield Adoption

Migrating to **HEAV3NS-PRESS** from existing CMS platforms (WordPress, Ghost, Hugo, Jekyll) proceeds in three non-disruptive stages:

```
[Stage 1: Content Export] -> [Stage 2: Schema Normalization] -> [Stage 3: Verification & Ingestion]
```

### Stage 1: Export to Portable Markdown
Export existing posts and pages to standard Markdown with YAML frontmatter:
```markdown
---
title: "Article Title"
slug: "article-slug"
date: "2026-11-09T08:00:00Z"
tags: ["tech", "publishing"]
status: "published"
---

Body content goes here in standard CommonMark format.
```

### Stage 2: Mass Import into HEAV3NS-PRESS
Run the native importer:
```bash
heav3ns-press import ./exported-content --dir .heav3ns
```

### Stage 3: Verification & Integrity Audit
Audit the imported items, verify that CAS blobs were created, and seal a baseline Merkle backup:
```bash
heav3ns-press heal --dir .heav3ns
heav3ns-press backup --dir .heav3ns
```

---

## 2. Replacing External Web Servers & Daemons

1. Point your DNS records (`A` / `CNAME`) or reverse proxy (Caddy / Nginx / Cloudflare) to port `8080`.
2. Terminate legacy MySQL, PostgreSQL, PHP, or Node background daemons.
3. Start `heav3ns-press serve --port 8080 --dir /var/lib/heav3ns`.
