// [LAYER: UI]
// @sovereign-ignore SPI-203
//! Model Context Protocol (MCP) Stdio Server for Autonomous AI Agents.
//! Exposes HEAV3NS-PRESS capabilities (publishing, search, self-healing, backups, revisions)
//! as first-class native tools over standard JSON-RPC 2.0 stdio protocol.

use std::io::{self, BufRead, Write};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::core::AutonomousEngine;
use crate::domain::content::ContentStatus;
use crate::domain::interfaces::ItemFilter;
use crate::plumbing::time::{now_utc, parse_iso8601};
use crate::ui::formatter::format_bytes;

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    #[allow(dead_code)]
    jsonrpc: String,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Option<Value>,
}

#[derive(Debug, Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Value>,
}

const MAX_MCP_LINE_BYTES: usize = 4 * 1024 * 1024;

fn read_bounded_mcp_line<R: BufRead>(reader: &mut R) -> io::Result<Option<Result<String, usize>>> {
    let mut raw = Vec::new();
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            if raw.is_empty() {
                return Ok(None);
            }
            return Ok(Some(Ok(String::from_utf8_lossy(&raw).into_owned())));
        }
        if let Some(nl_pos) = available.iter().position(|&b| b == b'\n') {
            let take = nl_pos + 1;
            if raw.len() + take > MAX_MCP_LINE_BYTES {
                reader.consume(take);
                return Ok(Some(Err(raw.len() + take)));
            }
            raw.extend_from_slice(&available[..take]);
            reader.consume(take);
            return Ok(Some(Ok(String::from_utf8_lossy(&raw).into_owned())));
        }
        let avail_len = available.len();
        if raw.len() + avail_len > MAX_MCP_LINE_BYTES {
            let mut discarded = raw.len() + avail_len;
            reader.consume(avail_len);
            loop {
                let rest = reader.fill_buf()?;
                if rest.is_empty() {
                    break;
                }
                if let Some(nl_pos) = rest.iter().position(|&b| b == b'\n') {
                    discarded += nl_pos + 1;
                    reader.consume(nl_pos + 1);
                    break;
                }
                let rlen = rest.len();
                discarded += rlen;
                reader.consume(rlen);
            }
            return Ok(Some(Err(discarded)));
        }
        raw.extend_from_slice(available);
        reader.consume(avail_len);
    }
}

/// Runs the Model Context Protocol (MCP) stdio server event loop.
pub fn run_mcp_server(
    engine: Arc<Mutex<AutonomousEngine>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut in_reader = stdin.lock();
    let mut handle = stdout.lock();

    while let Some(line_outcome) = read_bounded_mcp_line(&mut in_reader)? {
        let line = match line_outcome {
            Ok(l) => l,
            Err(sz) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": {
                        "code": -32600,
                        "message": format!("Invalid Request: MCP line exceeded {} bytes ({sz})", MAX_MCP_LINE_BYTES)
                    }
                });
                writeln!(handle, "{}", serde_json::to_string(&err_resp)?)?;
                handle.flush()?;
                continue;
            }
        };

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let req: JsonRpcRequest = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": {
                        "code": -32700,
                        "message": format!("Parse error: {e}")
                    }
                });
                writeln!(handle, "{}", serde_json::to_string(&err_resp)?)?;
                handle.flush()?;
                continue;
            }
        };

        // Notifications don't require responses
        if req.id.is_none() {
            if req.method == "notifications/initialized" {
                // Agent client finished initialization handshake
            }
            continue;
        }

        let req_id = req.id.unwrap_or(Value::Null);

        let response = match req.method.as_str() {
            "initialize" => JsonRpcResponse {
                jsonrpc: "2.0",
                id: req_id,
                result: Some(json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": {
                        "tools": {}
                    },
                    "serverInfo": {
                        "name": "heav3ns-press",
                        "version": "1.0.0"
                    }
                })),
                error: None,
            },

            "ping" => JsonRpcResponse {
                jsonrpc: "2.0",
                id: req_id,
                result: Some(json!({})),
                error: None,
            },

            "tools/list" => JsonRpcResponse {
                jsonrpc: "2.0",
                id: req_id,
                result: Some(json!({
                    "tools": get_tool_definitions()
                })),
                error: None,
            },

            "tools/call" => {
                let params = req.params.unwrap_or(Value::Null);
                let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params.get("arguments").unwrap_or(&Value::Null);

                let result = handle_tool_call(&engine, tool_name, args);
                match result {
                    Ok(text) => JsonRpcResponse {
                        jsonrpc: "2.0",
                        id: req_id,
                        result: Some(json!({
                            "content": [
                                {
                                    "type": "text",
                                    "text": text
                                }
                            ],
                            "isError": false
                        })),
                        error: None,
                    },
                    Err(err) => JsonRpcResponse {
                        jsonrpc: "2.0",
                        id: req_id,
                        result: Some(json!({
                            "content": [
                                {
                                    "type": "text",
                                    "text": format!("Error: {err}")
                                }
                            ],
                            "isError": true
                        })),
                        error: None,
                    },
                }
            }

            _ => JsonRpcResponse {
                jsonrpc: "2.0",
                id: req_id,
                result: None,
                error: Some(json!({
                    "code": -32601,
                    "message": format!("Method '{}' not found", req.method)
                })),
            },
        };

        writeln!(handle, "{}", serde_json::to_string(&response)?)?;
        handle.flush()?;
    }

    Ok(())
}

fn get_tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "publish_post",
            "description": "Publish a new article to HEAV3NS-PRESS or schedule it for future publication",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "slug": { "type": "string", "description": "Unique URL slug (e.g. 'autonomous-architecture')" },
                    "title": { "type": "string", "description": "Article title" },
                    "body": { "type": "string", "description": "Full Markdown content" },
                    "author": { "type": "string", "description": "Author name (defaults to 'Agent')" },
                    "publish": { "type": "boolean", "description": "Publish immediately (true) or save as draft (false)" },
                    "schedule": { "type": "string", "description": "Optional future ISO 8601 timestamp for automated publication" }
                },
                "required": ["slug", "title", "body"]
            }
        }),
        json!({
            "name": "list_posts",
            "description": "Query articles managed by HEAV3NS-PRESS with status and limit filtering",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "status": { "type": "string", "description": "Filter by status: 'all', 'published', 'draft', 'scheduled'", "enum": ["all", "published", "draft", "scheduled"] },
                    "limit": { "type": "integer", "description": "Maximum number of items to return" },
                    "offset": { "type": "integer", "description": "Pagination offset" }
                }
            }
        }),
        json!({
            "name": "get_post",
            "description": "Retrieve full content, metadata, and cryptographic hash of a post by slug or ID",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "slug": { "type": "string", "description": "Slug or ID of the content item" }
                },
                "required": ["slug"]
            }
        }),
        json!({
            "name": "search_posts",
            "description": "Full-text keyword search across published articles",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search keyword query" },
                    "limit": { "type": "integer", "description": "Max results" }
                },
                "required": ["query"]
            }
        }),
        json!({
            "name": "list_revisions",
            "description": "Inspect immutable version history and cryptographic hashes for an article",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "slug": { "type": "string", "description": "Slug or ID of the article" }
                },
                "required": ["slug"]
            }
        }),
        json!({
            "name": "rollback_revision",
            "description": "Atomically roll back an article to a historical version number",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "slug": { "type": "string", "description": "Slug or ID of the article" },
                    "target_version": { "type": "integer", "description": "Version number to restore" }
                },
                "required": ["slug", "target_version"]
            }
        }),
        json!({
            "name": "get_diagnostics",
            "description": "Retrieve system health diagnostics, storage stats, uptime, and active alerts",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        }),
        json!({
            "name": "reconcile_and_heal",
            "description": "Trigger immediate state reconciliation, bitrot detection, revision rollback, and quarantine isolation",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        }),
        json!({
            "name": "create_backup",
            "description": "Generate an atomic, cryptographically verified backup with Merkle root verification",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        }),
        json!({
            "name": "list_backups",
            "description": "List all verified cryptographic backups",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        }),
        json!({
            "name": "restore_backup",
            "description": "Restore entire publication state from a verified backup ID",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "backup_id": { "type": "string", "description": "Backup ID to restore from" }
                },
                "required": ["backup_id"]
            }
        }),
        json!({
            "name": "list_quarantine",
            "description": "List corrupted or isolated records currently held in quarantine",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        }),
        json!({
            "name": "run_tick",
            "description": "Execute one supervisor tick: scheduled publishing, state reconciliation, and compaction",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        }),
        json!({
            "name": "get_cache_stats",
            "description": "Retrieve JoyRide execution cache metrics, hit ratio, memory usage, and generation",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        }),
        json!({
            "name": "clear_cache",
            "description": "Purge all entries from the JoyRide execution cache",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        }),
        json!({
            "name": "get_queue_stats",
            "description": "Retrieve BroccoliQueue background task metrics (waiting, active, delayed, completed, failed)",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "queue_name": { "type": "string", "description": "Optional queue namespace filter" }
                }
            }
        }),
        json!({
            "name": "enqueue_task",
            "description": "Enqueue a background job with payload, priority, and optional delay/idempotency key",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "queue_name": { "type": "string", "description": "Queue namespace (e.g. 'syndication', 'media')" },
                    "payload": { "type": "object", "description": "Task JSON payload" },
                    "priority": { "type": "integer", "description": "Task priority (higher executed first)" },
                    "delay_ms": { "type": "integer", "description": "Delay in milliseconds before task is eligible" },
                    "idempotency_key": { "type": "string", "description": "Optional idempotency deduplication key" }
                },
                "required": ["queue_name", "payload"]
            }
        }),
        json!({
            "name": "claim_task",
            "description": "Claim available background tasks for a worker, returning active tasks with fencing tokens",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "worker_id": { "type": "string", "description": "Worker identifier claiming the task" },
                    "queue_name": { "type": "string", "description": "Optional specific queue namespace to claim from" },
                    "limit": { "type": "integer", "description": "Maximum number of tasks to claim (default 1)" }
                },
                "required": ["worker_id"]
            }
        }),
        json!({
            "name": "complete_task",
            "description": "Acknowledge successful completion of a background task using its fencing token",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "job_id": { "type": "string", "description": "ID of the job being completed" },
                    "claim_token": { "type": "string", "description": "Fencing token issued upon claim" },
                    "result": { "type": "object", "description": "Optional result payload" }
                },
                "required": ["job_id", "claim_token"]
            }
        }),
        json!({
            "name": "retry_task",
            "description": "Retry a terminal Failed or Cancelled background task",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "job_id": { "type": "string", "description": "ID of the job to retry" }
                },
                "required": ["job_id"]
            }
        }),
        json!({
            "name": "explain_cache_entry",
            "description": "Explain provenance, validity, TTL, and eviction readiness of a JoyRide cache entry",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "key": { "type": "string", "description": "Cache key to inspect" }
                },
                "required": ["key"]
            }
        }),
        json!({
            "name": "invalidate_cache_prefix",
            "description": "Invalidate cache entries by prefix, tag, or scope",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "prefix": { "type": "string", "description": "Key prefix to invalidate" },
                    "tag": { "type": "string", "description": "Tag to invalidate" },
                    "scope": { "type": "string", "description": "Scope to invalidate" }
                }
            }
        }),
        json!({
            "name": "retry_all_failed_jobs",
            "description": "Retry all terminal Failed jobs in BroccoliQueue",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "queue_name": { "type": "string", "description": "Optional queue name filter" }
                }
            }
        }),
        json!({
            "name": "clear_failed_jobs",
            "description": "Purge all terminal failed jobs from the Dead-Letter Queue",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "queue_name": { "type": "string", "description": "Optional queue name filter" }
                }
            }
        }),
        json!({
            "name": "drain_queue",
            "description": "Drain and discard all waiting jobs from a queue namespace",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "queue_name": { "type": "string", "description": "Queue name to drain" }
                },
                "required": ["queue_name"]
            }
        }),
        json!({
            "name": "update_job_progress",
            "description": "Report intermediate task progress percentage (0-100) and message",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "job_id": { "type": "string", "description": "Job ID" },
                    "claim_token": { "type": "string", "description": "Fencing claim token" },
                    "progress": { "type": "integer", "description": "Progress percentage 0-100" },
                    "message": { "type": "string", "description": "Progress status message" }
                },
                "required": ["job_id", "claim_token", "progress"]
            }
        }),
    ]
}

fn handle_tool_call(
    engine: &Arc<Mutex<AutonomousEngine>>,
    name: &str,
    args: &Value,
) -> Result<String, String> {
    match name {
        "publish_post" => {
            let slug = args
                .get("slug")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'slug'")?;
            let title = args
                .get("title")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'title'")?;
            let body = args
                .get("body")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'body'")?;
            let author = args
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("Agent");
            let publish = args
                .get("publish")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let schedule_str = args.get("schedule").and_then(|v| v.as_str());

            let eng = engine.lock().map_err(|e| e.to_string())?;
            let content_svc = eng.content_service();

            let item = match content_svc.get_by_slug(slug)? {
                Some(existing) => {
                    content_svc.update_content(&existing.slug, title, body, author)?
                }
                None => content_svc.create_draft(slug, title, body, author)?,
            };

            if let Some(sched) = schedule_str {
                let dt = parse_iso8601(sched)?;
                let scheduled = content_svc.schedule_publication(&item.slug, dt)?;
                if let Ok(mut c) = eng.cache().lock() {
                    c.advance_generation();
                    c.invalidate_tag(&format!("post:{}", scheduled.slug));
                }
                Ok(serde_json::to_string_pretty(&scheduled).unwrap_or_default())
            } else if publish {
                let pub_item = content_svc.publish_now(&item.slug)?;
                if let Ok(mut c) = eng.cache().lock() {
                    c.advance_generation();
                    c.invalidate_tag(&format!("post:{}", pub_item.slug));
                }
                Ok(serde_json::to_string_pretty(&pub_item).unwrap_or_default())
            } else {
                if let Ok(mut c) = eng.cache().lock() {
                    c.advance_generation();
                    c.invalidate_tag(&format!("post:{}", item.slug));
                }
                Ok(serde_json::to_string_pretty(&item).unwrap_or_default())
            }
        }

        "list_posts" => {
            let status_filter = args.get("status").and_then(|v| v.as_str()).unwrap_or("all");
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .map(|v| v as usize);
            let offset = args
                .get("offset")
                .and_then(|v| v.as_u64())
                .map(|v| v as usize);

            let eng = engine.lock().map_err(|e| e.to_string())?;
            let content_svc = eng.content_service();

            let filter_status = match status_filter {
                "published" => Some(ContentStatus::Published(now_utc())),
                "draft" => Some(ContentStatus::Draft),
                "scheduled" => Some(ContentStatus::Scheduled(now_utc())),
                _ => None,
            };

            let filter = ItemFilter {
                status: filter_status,
                limit,
                offset,
                ..Default::default()
            };

            let items = content_svc.list_all(Some(&filter))?;
            Ok(serde_json::to_string_pretty(&items).unwrap_or_default())
        }

        "get_post" => {
            let slug = args
                .get("slug")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'slug'")?;
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let content_svc = eng.content_service();

            let item = content_svc
                .get_by_slug(slug)?
                .or_else(|| content_svc.get_by_id(slug).ok().flatten())
                .ok_or_else(|| format!("Post '{slug}' not found"))?;

            Ok(serde_json::to_string_pretty(&item).unwrap_or_default())
        }

        "search_posts" => {
            let query = args
                .get("query")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'query'")?;
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .map(|v| v as usize)
                .unwrap_or(20);

            let eng = engine.lock().map_err(|e| e.to_string())?;
            let items = eng.content_service().search(query, limit)?;
            Ok(serde_json::to_string_pretty(&items).unwrap_or_default())
        }

        "list_revisions" => {
            let slug = args
                .get("slug")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'slug'")?;
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let content_svc = eng.content_service();

            let item = content_svc
                .get_by_slug(slug)?
                .or_else(|| content_svc.get_by_id(slug).ok().flatten())
                .ok_or_else(|| format!("Post '{slug}' not found"))?;

            let revisions = content_svc.get_revisions(&item.id)?;
            Ok(serde_json::to_string_pretty(&revisions).unwrap_or_default())
        }

        "rollback_revision" => {
            let slug = args
                .get("slug")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'slug'")?;
            let target_version = args
                .get("target_version")
                .and_then(|v| v.as_u64())
                .ok_or("Missing required 'target_version'")?;

            let eng = engine.lock().map_err(|e| e.to_string())?;
            let restored = eng
                .content_service()
                .rollback_to_revision(slug, target_version)?;
            if let Ok(mut c) = eng.cache().lock() {
                c.advance_generation();
                c.invalidate_tag(&format!("post:{}", restored.slug));
            }
            Ok(serde_json::to_string_pretty(&restored).unwrap_or_default())
        }

        "get_diagnostics" => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let diag = eng.diagnostics()?;
            let mut val = serde_json::to_value(&diag).unwrap_or_default();
            if let Some(obj) = val.as_object_mut() {
                obj.insert(
                    "storage_human".to_string(),
                    Value::String(format_bytes(diag.total_storage_bytes)),
                );
            }
            Ok(serde_json::to_string_pretty(&val).unwrap_or_default())
        }

        "reconcile_and_heal" => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let (report, logs) = eng.self_healing().reconcile_and_heal()?;
            let result = json!({
                "audit_report": report,
                "action_logs": logs
            });
            Ok(serde_json::to_string_pretty(&result).unwrap_or_default())
        }

        "create_backup" => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let bkp_id = eng.preservation().create_verified_backup()?;
            let result = json!({
                "backup_id": bkp_id,
                "verified": true,
                "message": "Atomic cryptographically verified backup created"
            });
            Ok(serde_json::to_string_pretty(&result).unwrap_or_default())
        }

        "list_backups" => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let bkp = eng.backup_engine();
            let b = bkp.lock().map_err(|e| e.to_string())?;
            let list = b.list_backups()?;
            Ok(serde_json::to_string_pretty(&list).unwrap_or_default())
        }

        "restore_backup" => {
            let backup_id = args
                .get("backup_id")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'backup_id'")?;
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let count = eng.preservation().restore_from_backup(backup_id)?;
            if let Ok(mut c) = eng.cache().lock() {
                c.clear();
            }
            let result = json!({
                "restored_items_count": count,
                "backup_id": backup_id,
                "status": "success"
            });
            Ok(serde_json::to_string_pretty(&result).unwrap_or_default())
        }

        "list_quarantine" => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let rec = eng.reconciler();
            let r = rec.lock().map_err(|e| e.to_string())?;
            let entries = r.list_quarantine()?;
            Ok(serde_json::to_string_pretty(&entries).unwrap_or_default())
        }

        "run_tick" => {
            let mut eng = engine.lock().map_err(|e| e.to_string())?;
            eng.tick()?;
            let diag = eng.diagnostics()?;
            let result = json!({
                "status": "tick_completed",
                "uptime_seconds": diag.uptime_seconds,
                "total_items": diag.total_items,
                "published_items": diag.published_items,
                "autonomous_ticks_total": diag.autonomous_ticks_total
            });
            Ok(serde_json::to_string_pretty(&result).unwrap_or_default())
        }

        "get_cache_stats" => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let cache = eng.cache();
            let c = cache.lock().map_err(|e| e.to_string())?;
            let stats = c.stats();
            Ok(serde_json::to_string_pretty(&stats).unwrap_or_default())
        }

        "clear_cache" => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let cache = eng.cache();
            let mut c = cache.lock().map_err(|e| e.to_string())?;
            c.clear();
            let result = json!({ "status": "cache_purged" });
            Ok(serde_json::to_string_pretty(&result).unwrap_or_default())
        }

        "get_queue_stats" => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let queue = eng.queue();
            let q = queue.lock().map_err(|e| e.to_string())?;
            let q_name = args.get("queue_name").and_then(|v| v.as_str());
            let stats = q.stats(q_name);
            Ok(serde_json::to_string_pretty(&stats).unwrap_or_default())
        }

        "enqueue_task" => {
            let queue_name = args
                .get("queue_name")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'queue_name'")?;
            let payload = args.get("payload").cloned().unwrap_or(Value::Null);
            let priority = args
                .get("priority")
                .and_then(|v| v.as_i64())
                .map(|p| p as i32);
            let delay_ms = args.get("delay_ms").and_then(|v| v.as_u64());
            let idempotency_key = args.get("idempotency_key").and_then(|v| v.as_str());

            let eng = engine.lock().map_err(|e| e.to_string())?;
            let queue = eng.queue();
            let mut q = queue.lock().map_err(|e| e.to_string())?;
            let job_id = q.enqueue(queue_name, payload, priority, delay_ms, idempotency_key)?;
            let result = json!({ "job_id": job_id, "status": "enqueued" });
            Ok(serde_json::to_string_pretty(&result).unwrap_or_default())
        }

        "claim_task" => {
            let worker_id = args
                .get("worker_id")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'worker_id'")?;
            let queue_name = args.get("queue_name").and_then(|v| v.as_str());
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .map(|l| l as usize)
                .unwrap_or(1);

            let eng = engine.lock().map_err(|e| e.to_string())?;
            let queue = eng.queue();
            let mut q = queue.lock().map_err(|e| e.to_string())?;
            let claimed = if let Some(qn) = queue_name {
                q.claim_from_queue(qn, worker_id, limit)?
            } else {
                q.claim(worker_id, limit)?
            };
            Ok(serde_json::to_string_pretty(&claimed).unwrap_or_default())
        }

        "complete_task" => {
            let job_id = args
                .get("job_id")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'job_id'")?;
            let claim_token = args
                .get("claim_token")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'claim_token'")?;
            let result_val = args.get("result").cloned();

            let eng = engine.lock().map_err(|e| e.to_string())?;
            let queue = eng.queue();
            let mut q = queue.lock().map_err(|e| e.to_string())?;
            q.complete(job_id, claim_token, result_val)?;
            let res = json!({ "job_id": job_id, "status": "completed" });
            Ok(serde_json::to_string_pretty(&res).unwrap_or_default())
        }

        "retry_task" => {
            let job_id = args
                .get("job_id")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'job_id'")?;

            let eng = engine.lock().map_err(|e| e.to_string())?;
            let queue = eng.queue();
            let mut q = queue.lock().map_err(|e| e.to_string())?;
            let job = q.retry(job_id)?;
            let res = json!({ "job_id": job.id, "status": "retried" });
            Ok(serde_json::to_string_pretty(&res).unwrap_or_default())
        }

        "explain_cache_entry" => {
            let key = args
                .get("key")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'key'")?;

            let eng = engine.lock().map_err(|e| e.to_string())?;
            let cache = eng.cache();
            let c = cache.lock().map_err(|e| e.to_string())?;
            let expl = c.explain(key);
            Ok(serde_json::to_string_pretty(&expl).unwrap_or_default())
        }

        "invalidate_cache_prefix" => {
            let prefix = args.get("prefix").and_then(|v| v.as_str());
            let tag = args.get("tag").and_then(|v| v.as_str());
            let scope = args.get("scope").and_then(|v| v.as_str());

            let eng = engine.lock().map_err(|e| e.to_string())?;
            let cache = eng.cache();
            let mut c = cache.lock().map_err(|e| e.to_string())?;
            let count = if let Some(p) = prefix {
                c.invalidate_prefix(p)
            } else if let Some(t) = tag {
                c.invalidate_tag(t)
            } else if let Some(s) = scope {
                c.invalidate_scope(s)
            } else {
                0
            };
            let res = json!({ "invalidated_count": count, "status": "invalidated" });
            Ok(serde_json::to_string_pretty(&res).unwrap_or_default())
        }

        "retry_all_failed_jobs" => {
            let queue_name = args.get("queue_name").and_then(|v| v.as_str());
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let queue = eng.queue();
            let mut q = queue.lock().map_err(|e| e.to_string())?;
            let count = q.retry_all_failed(queue_name)?;
            let res = json!({ "retried_count": count, "status": "retried" });
            Ok(serde_json::to_string_pretty(&res).unwrap_or_default())
        }

        "clear_failed_jobs" => {
            let queue_name = args.get("queue_name").and_then(|v| v.as_str());
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let queue = eng.queue();
            let mut q = queue.lock().map_err(|e| e.to_string())?;
            let count = q.clear_failed(queue_name)?;
            let res = json!({ "cleared_count": count, "status": "cleared" });
            Ok(serde_json::to_string_pretty(&res).unwrap_or_default())
        }

        "drain_queue" => {
            let queue_name = args
                .get("queue_name")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'queue_name'")?;
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let queue = eng.queue();
            let mut q = queue.lock().map_err(|e| e.to_string())?;
            let count = q.drain(queue_name)?;
            let res = json!({ "queue": queue_name, "drained_count": count, "status": "drained" });
            Ok(serde_json::to_string_pretty(&res).unwrap_or_default())
        }

        "update_job_progress" => {
            let job_id = args
                .get("job_id")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'job_id'")?;
            let claim_token = args
                .get("claim_token")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'claim_token'")?;
            let progress = args
                .get("progress")
                .and_then(|v| v.as_u64())
                .ok_or("Missing required 'progress'")? as u8;
            let message = args.get("message").and_then(|v| v.as_str());

            let eng = engine.lock().map_err(|e| e.to_string())?;
            let queue = eng.queue();
            let mut q = queue.lock().map_err(|e| e.to_string())?;
            q.update_progress(job_id, claim_token, progress, message)?;
            let res = json!({ "job_id": job_id, "progress": progress, "status": "updated" });
            Ok(serde_json::to_string_pretty(&res).unwrap_or_default())
        }

        _ => Err(format!("Unknown tool '{name}'")),
    }
}
