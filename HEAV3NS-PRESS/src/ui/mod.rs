// [LAYER: UI]
//! UI layer: CLI command definitions, output formatters, and native HTTP web views.
//! Routes actions to core and domain abstractions.

pub mod cli;
pub mod formatter;
pub mod http;
pub mod mcp;
pub mod views;

pub use self::cli::{Cli, Commands};
pub use self::formatter::{
    format_bytes, format_content_table, format_doctor_report, format_quarantine_table,
    format_revisions_table, format_status_summary,
};
pub use self::http::{create_router, create_router_with_token};
pub use self::mcp::run_mcp_server;
pub use self::views::*;
