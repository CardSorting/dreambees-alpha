<!-- [LAYER: UI] -->
# Getting Started with HEAV3NS-PRESS

<p align="center">
  <a href="README.md">Docs Hub</a> ·
  <a href="OPERATIONS.md">Operations</a> ·
  <a href="MCP_GUIDE.md">MCP Guide</a> ·
  <a href="api/cli.md">CLI Reference</a>
</p>

A hands-on, 10-minute guide to building, configuring, publishing content, and running the autonomous daemon with **HEAV3NS-PRESS**.

---

## 1. Prerequisites & Compilation

HEAV3NS-PRESS requires standard Rust (1.75+ or newer).

```bash
# Clone and enter the repository
cd HEAV3NS-PRESS

# Build optimized release binary
cargo build --release

# Run the complete test suite
cargo test --all-targets
```

Binary location: `./target/release/heav3ns-press`.

---

## 2. Bootstrapping a Publishing Root

Bootstrap your publishing environment into a target directory (defaults to `.heav3ns`):

```bash
./target/release/heav3ns-press init --dir .heav3ns
```

Output:
```
--> HEAV3NS-PRESS initialized successfully at .heav3ns
    Default configuration generated.
    Welcome post seeded: welcome-to-heav3ns-press
    Storage directory and CAS initialized.
```

This creates:
- `.heav3ns/config.json`: Local engine configuration.
- `.heav3ns/storage/`: State snapshot storage and WAL.
- `.heav3ns/cas/`: Sharded Content-Addressable Storage.
- `.heav3ns/backups/`: Snapshot directory for Merkle backups.
- `.heav3ns/quarantine/`: Isolated bitrot and corruption directory.

---

## 3. Publishing Content

### Option A: Publish via CLI
```bash
./target/release/heav3ns-press publish "My First Article" \
  --slug "my-first-article" \
  --body "# Hello World\nThis is autonomous publishing." \
  --tags "announcement,tech" \
  --dir .heav3ns
```

### Option B: Publish from a Markdown File
```bash
echo -e "# Title\n\nArticle body written in pure markdown." > article.md
./target/release/heav3ns-press publish article.md --dir .heav3ns
```

### Option C: Schedule a Post
```bash
./target/release/heav3ns-press publish "Future Insights" \
  --slug "future-insights" \
  --body "Autonomous publishing arrives." \
  --schedule "2026-12-01T00:00:00Z" \
  --dir .heav3ns
```

---

## 4. Inspecting Content & Immutable Revisions

```bash
# List all published items
./target/release/heav3ns-press list --dir .heav3ns

# Inspect metadata and SHA-256 hash of an item
./target/release/heav3ns-press get my-first-article --dir .heav3ns

# View immutable version history
./target/release/heav3ns-press revisions my-first-article --dir .heav3ns

# Roll back to a previous revision
./target/release/heav3ns-press rollback my-first-article 1 --dir .heav3ns
```

---

## 5. Launching the Autonomous Server

Start the background daemon, HTTP web engine, and automated supervisor:

```bash
./target/release/heav3ns-press serve --port 8080 --dir .heav3ns
```

Now open:
- Web Homepage: `http://127.0.0.1:8080`
- Article Detail: `http://127.0.0.1:8080/posts/welcome-to-heav3ns-press`
- Atom Feed: `http://127.0.0.1:8080/feed.atom`
- LLM Index: `http://127.0.0.1:8080/llms.txt`
- Prometheus Metrics: `http://127.0.0.1:8080/metrics`
- System Diagnostics: `http://127.0.0.1:8080/diagnostics`

---

## 6. Connecting AI Agents via MCP

AI coding agents (Claude Desktop, Cursor, Antigravity) connect directly over stdio:

```bash
./target/release/heav3ns-press mcp --dir .heav3ns
```

See [docs/MCP_GUIDE.md](MCP_GUIDE.md) for full configuration.

