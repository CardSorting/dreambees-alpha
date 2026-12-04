<!-- [LAYER: DOMAIN] -->
# Spec 06: Microsite Theme & Template System Invariants

This specification defines the normative rules governing portable microsite themes, semantic tokens, page-template blueprints, schema compatibility, and content-preservation boundaries in **HEAV3NS-PRESS + HEAV3NS-MICRO**.

## 1. Separation of Content, Presentation, and Runtime

1. **Theme Ownership Boundary**: A `ThemeManifest` describes presentation tokens (`palette`, `typography`, `visual`), marketplace taxonomy (`ThemeMarketplaceMeta`: genre, professions, industry verticals, collection badges, computed WCAG contrast), layout geometry, reusable component specs, and optional starter `ThemePageTemplate` blueprints. It **never** owns tenant page copy, customer commerce catalogs, orders, or core runtime manifests.
2. **Non-Destructive Theme Application**: Applying, customizing, upgrading, or rolling back a `SiteThemeBinding` on a `CmsAppRecord` **must preserve 100%** of existing user-owned `app.pages` (`slug`, `title`, `badge`, `summary`, `body`, `sections`, `nav_placement`, `nav_group`, `translations`) and locked `press.runtime.json` (`CmsFileLayer::PressCore`) artifacts.
3. **Opt-In Template Seeding**: When `seed_missing_templates: true` is passed to `ApplySiteThemeRequest`, only `ThemePageTemplate` entries whose `slug` does not already exist in `app.pages` may be appended. Existing slugs are never overwritten.

## 2. Schema, Validation, and Security Invariants

1. **Canonical Schema Version**: `ThemeManifest.schema_version` MUST equal `THEME_SCHEMA_VERSION_CURRENT` (`1`). Legacy `schema_version = 0` (`MICRO_THEME`-shaped) inputs are migrated deterministically via `migrate_theme_json`; inputs with `schema_version > 1` are rejected as `IncompatibleMajor`.
2. **SemVer Compatibility**: Every theme declares `version` and `min_engine_version` as `major.minor.patch` (`ThemeSemVer`). Compatible upgrades preserve major version (`new.major == prev.major && new >= prev`) and carry forward valid user overrides.
3. **WCAG AA Legibility Floor**: Validated themes MUST maintain a WCAG 2.1 relative luminance contrast ratio of at least `4.5:1` (`>= 4500` milli-units) between `palette.text` and both `palette.bg` and `palette.surface`.
4. **CSS Injection & CSP Containment**:
   - Every CSS token string and override is validated to reject control characters, `;`, `{`, `}`, `<`, `>`, `\`, `/*`, `*/`, `@import`, `expression(`, `url(`, and `javascript:`.
   - Color tokens must use strict `#RRGGBB` hex (or `rgba(r,g,b,a)` for translucent surfaces/borders).
   - Typography font stacks must be self-contained system/web-safe stacks compatible with `Content-Security-Policy: default-src 'self'; style-src 'self' 'unsafe-inline'` and must emit zero executable `<script>` tags on static SSR site renders.

## 3. Tenant Isolation & Lifecycle Governance

1. Platform builtin themes (`is_builtin = true`) are immutable and readable by all callers; tenant custom theme registration (`POST /v1/cms/themes`) cannot overwrite any builtin `theme_id`.
2. Tenant-registered themes (`is_builtin = false`) are strictly scoped to `owner_tenant_id` and invisible (`404 Not Found`) to other tenants, including across all community, reaction, favorite, and comment endpoints.
3. All site theme mutations (`apply`, `overrides`, `rollback`) enforce Commission 19 three-boundary liveness checks (`check_cms_app_mutable`) and dual-plane RBAC (`accounts:write` in both Rust `roles.rs` and Cloudflare Worker `worker_auth.ts`).
4. **Community Governance & Moderation**:
   - Reading personal saved favorites (`GET /v1/cms/themes/favorites`) and submitting likes/dislikes, bookmarks, star reviews (`1..=5`), replies, or helpful votes requires authenticated platform RBAC (`accounts:read` for favorites reads, `accounts:write` for mutations).
   - User-authored review headlines, display names, and comment bodies MUST be sanitized through `DeterministicSecretRedactor` before storage.
   - Comment/review deletion (`DELETE /v1/cms/themes/:id/comments/:comment_id`) is restricted strictly to the authoring tenant (`403 Forbidden` otherwise) and cascades removal to child replies.
