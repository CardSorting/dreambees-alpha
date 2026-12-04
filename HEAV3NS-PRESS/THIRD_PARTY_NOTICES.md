<!-- [LAYER: UI] -->
# Third-Party Notices & Licenses

**HEAV3NS-PRESS** is licensed under the MIT License.

This project relies on several open-source Rust crates. Below is a summary of external crates and their corresponding licenses.

---

## Direct Rust Dependencies

| Crate | Version | License | Role / Purpose |
| :--- | :---: | :--- | :--- |
| `tokio` | `1.x` | MIT | Async runtime for Axum HTTP and autonomous task scheduling |
| `axum` | `0.7.x` | MIT | High-performance web framework for HTTP routes and REST API |
| `serde` & `serde_json` | `1.x` | MIT / Apache-2.0 | Serialization/deserialization of domain entities, WAL, and JSON-RPC |
| `sha2` | `0.10.x` | MIT / Apache-2.0 | Cryptographic SHA-256 implementation for CAS and Merkle trees |
| `chrono` | `0.4.x` | MIT / Apache-2.0 | ISO-8601 UTC timestamp handling |
| `pulldown-cmark` | `0.10.x` | MIT | Fast CommonMark markdown parser |
| `regex` | `1.x` | MIT / Apache-2.0 | Regular expression engine for slug validation |
| `clap` | `4.x` | MIT / Apache-2.0 | Command-line argument parsing and CLI engine |
| `thiserror` | `1.x` | MIT / Apache-2.0 | Strongly typed error derivation |
| `uuid` | `1.x` | MIT / Apache-2.0 | High-entropy unique identifier generation |

All dependencies are statically compiled into the single `heav3ns-press` binary with zero runtime dynamically loaded shared libraries required.

