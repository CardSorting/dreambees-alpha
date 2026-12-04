// [LAYER: UI]
// @sovereign-ignore SPI-203
//! HEAV3NS-PRESS - Main CLI, Autonomous Server, and MCP Entrypoint.
//! Primary Composition Root wiring Infrastructure into Core and UI.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use clap::Parser;
use serde_json::json;
use tokio::net::TcpListener;

use heav3ns_press::core::AutonomousEngine;
use heav3ns_press::domain::policy::{PublishingPolicy, ResourceLimits, RetentionPolicy};
use heav3ns_press::domain::quarantine::QuarantineResolution;
use heav3ns_press::infrastructure::{
    BackupManager, CasStore, FileContentStore, StateReconciler, SysInspector,
};
use heav3ns_press::plumbing::markdown::extract_frontmatter;
use heav3ns_press::plumbing::time::{format_iso8601, parse_iso8601};
use heav3ns_press::ui::cli::{
    CacheCommands, Cli, Commands, QuarantineCommands, QueueCommands, ServeArgs,
};
use heav3ns_press::ui::formatter::{
    format_content_table, format_doctor_report, format_quarantine_table, format_revisions_table,
    format_status_summary,
};
use heav3ns_press::ui::http::{create_router, create_router_with_token};
use heav3ns_press::ui::mcp::run_mcp_server;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let base_dir = PathBuf::from(&cli.dir);

    // Instantiate Infrastructure Adapters
    let cas_dir = base_dir.join("cas");
    let data_dir = base_dir.join("data");
    let backup_dir = base_dir.join("backups");
    let quarantine_dir = base_dir.join("quarantine");

    fs::create_dir_all(&base_dir)?;

    let cas = Arc::new(Mutex::new(CasStore::new(&cas_dir)?));
    let store = Arc::new(Mutex::new(FileContentStore::new(&data_dir)?));
    let backup = Arc::new(Mutex::new(BackupManager::new(&backup_dir)?));
    let reconciler = Arc::new(Mutex::new(StateReconciler::new(&quarantine_dir)?));
    let validator = Arc::new(SysInspector::new(&base_dir));

    let policy = PublishingPolicy::default();
    let retention = RetentionPolicy::default();
    let limits = ResourceLimits::default();

    // Wire into Autonomous Engine
    let engine = Arc::new(Mutex::new(AutonomousEngine::new(
        store, cas, backup, validator, reconciler, policy, retention, limits,
    )));

    match cli.command {
        Commands::Init => {
            let mut eng = engine.lock().map_err(|e| e.to_string())?;
            eng.bootstrap()?;
            let diag = eng.diagnostics()?;
            if cli.json {
                println!(
                    "{}",
                    json!({
                        "status": "bootstrapped",
                        "state": diag.state,
                        "data_dir": data_dir,
                        "cas_dir": cas_dir
                    })
                );
            } else {
                println!("Bootstrapping HEAV3NS-PRESS in {base_dir:?}...");
                println!("Bootstrap complete! System state: {:?}", diag.state);
                println!("Data directory: {data_dir:?}");
                println!("CAS directory:  {cas_dir:?}");
            }
        }

        Commands::Serve(args) => {
            run_server(engine, args).await?;
        }

        Commands::Status => {
            let mut eng = engine.lock().map_err(|e| e.to_string())?;
            eng.tick()?;
            let diag = eng.diagnostics()?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&diag)?);
            } else {
                print!("{}", format_status_summary(&diag));
            }
        }

        Commands::Publish(args) => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let content_svc = eng.content_service();

            let target_path = Path::new(&args.target);
            let (slug, title, body, author, parsed_tags) =
                if target_path.exists() && target_path.is_file() {
                    let text = fs::read_to_string(target_path)?;
                    let (fm_opt, md_body) = extract_frontmatter(&text);
                    let default_slug = target_path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("untitled");

                    let mut s = default_slug.to_string();
                    let mut t = default_slug.to_string();
                    let mut a = args.author.clone();
                    let mut tags = Vec::new();

                    if let Some(fm) = fm_opt {
                        for line in fm.lines() {
                            let parts: Vec<&str> = line.splitn(2, ':').collect();
                            if parts.len() == 2 {
                                let k = parts[0].trim();
                                let v = parts[1].trim();
                                if k == "title" {
                                    t = v.to_string();
                                } else if k == "slug" {
                                    s = v.to_string();
                                } else if k == "author" {
                                    a = v.to_string();
                                } else if k == "tags" {
                                    let clean = v.trim_matches(['[', ']']);
                                    for tag in clean.split(',') {
                                        let t_trimmed = tag.trim().trim_matches('"');
                                        if !t_trimmed.is_empty() {
                                            tags.push(t_trimmed.to_string());
                                        }
                                    }
                                }
                            }
                        }
                    }
                    (s, args.title.unwrap_or(t), md_body, a, tags)
                } else {
                    let s = args.target.clone();
                    let t = args.title.unwrap_or_else(|| s.clone());
                    let b = args.body.unwrap_or_else(|| "Empty content.".to_string());
                    let mut tags = Vec::new();
                    if let Some(ref tag_str) = args.tags {
                        for tag in tag_str.split(',') {
                            let t_clean = tag.trim();
                            if !t_clean.is_empty() {
                                tags.push(t_clean.to_string());
                            }
                        }
                    }
                    (s, t, b, args.author.clone(), tags)
                };

            let mut item = match content_svc.get_by_slug(&slug)? {
                Some(existing) => {
                    content_svc.update_content(&existing.slug, &title, &body, &author)?
                }
                None => content_svc.create_draft(&slug, &title, &body, &author)?,
            };
            if !parsed_tags.is_empty() {
                item = content_svc.update_tags(&item.slug, parsed_tags)?;
            }

            let result_item = if let Some(ref sched_str) = args.schedule {
                let dt = parse_iso8601(sched_str)?;
                content_svc.schedule_publication(&item.slug, dt)?
            } else if !args.draft {
                content_svc.publish_now(&item.slug)?
            } else {
                item
            };

            if cli.json {
                println!("{}", serde_json::to_string_pretty(&result_item)?);
            } else if let Some(ref sched_str) = args.schedule {
                println!(
                    "Successfully scheduled '{}' for publication at {}",
                    result_item.slug, sched_str
                );
            } else if !args.draft {
                println!(
                    "Successfully published '{}' (ID: {})",
                    result_item.slug, result_item.id
                );
            } else {
                println!(
                    "Created draft '{}' (ID: {})",
                    result_item.slug, result_item.id
                );
            }
        }

        Commands::List(args) => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let content_svc = eng.content_service();

            let items = if args.all {
                content_svc.list_all(None)?
            } else {
                content_svc.list_public(args.limit, 0)?
            };

            if cli.json {
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else {
                print!("{}", format_content_table(&items));
            }
        }

        Commands::Get(args) => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let content_svc = eng.content_service();

            let item = content_svc
                .get_by_slug(&args.slug)?
                .or_else(|| content_svc.get_by_id(&args.slug).ok().flatten())
                .ok_or_else(|| format!("Content '{}' not found", args.slug))?;

            if cli.json {
                println!("{}", serde_json::to_string_pretty(&item)?);
            } else {
                println!("ID:         {}", item.id);
                println!("Slug:       {}", item.slug);
                println!("Title:      {}", item.title);
                println!("Author:     {}", item.author);
                println!("Status:     {:?}", item.status);
                println!("Version:    {}", item.version);
                println!("SHA-256:    {}", item.sha256_hash);
                println!("Created At: {}", format_iso8601(&item.created_at));
                println!("Updated At: {}", format_iso8601(&item.updated_at));
                println!("--------------------------------------------------");
                println!("{}", item.body);
            }
        }

        Commands::Search(args) => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let results = eng.content_service().search(&args.query, args.limit)?;

            if cli.json {
                println!("{}", serde_json::to_string_pretty(&results)?);
            } else {
                print!("{}", format_content_table(&results));
            }
        }

        Commands::Revisions(args) => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let content_svc = eng.content_service();

            let item = content_svc
                .get_by_slug(&args.slug)?
                .or_else(|| content_svc.get_by_id(&args.slug).ok().flatten())
                .ok_or_else(|| format!("Content '{}' not found", args.slug))?;

            let revisions = content_svc.get_revisions(&item.id)?;

            if cli.json {
                println!("{}", serde_json::to_string_pretty(&revisions)?);
            } else {
                print!("{}", format_revisions_table(&revisions));
            }
        }

        Commands::Rollback(args) => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let rolled_back = eng
                .content_service()
                .rollback_to_revision(&args.slug, args.version)?;

            if cli.json {
                println!("{}", serde_json::to_string_pretty(&rolled_back)?);
            } else {
                println!(
                    "Successfully rolled back '{}' to version {} (now at version {})",
                    rolled_back.slug, args.version, rolled_back.version
                );
            }
        }

        Commands::Doctor => {
            let mut eng = engine.lock().map_err(|e| e.to_string())?;
            eng.tick()?;
            let diag = eng.diagnostics()?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&diag)?);
            } else {
                print!("{}", format_doctor_report(&diag));
            }
        }

        Commands::Heal => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let (report, logs) = eng.self_healing().reconcile_and_heal()?;
            if cli.json {
                println!(
                    "{}",
                    json!({
                        "audit_report": report,
                        "action_logs": logs
                    })
                );
            } else {
                println!("Starting autonomous state reconciliation and self-healing...");
                println!("Reconciliation Report:");
                println!("  Total Audited:   {}", report.total_audited);
                println!("  Intact Records:  {}", report.intact_count);
                println!("  Corrupted Found: {}", report.corrupted_count);
                for log in logs {
                    println!("  [{:?}] {:?} - {}", log.outcome, log.action, log.details);
                }
            }
        }

        Commands::Backup(args) => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            if let Some(restore_id) = args.restore {
                let count = eng.preservation().restore_from_backup(&restore_id)?;
                if cli.json {
                    println!(
                        "{}",
                        json!({
                            "status": "restored",
                            "backup_id": restore_id,
                            "restored_items_count": count
                        })
                    );
                } else {
                    println!("Successfully restored {count} items from backup '{restore_id}'");
                }
            } else if args.list {
                let bkp_engine = eng.backup_engine();
                let b = bkp_engine.lock().map_err(|e| e.to_string())?;
                let list = b.list_backups()?;
                if cli.json {
                    println!("{}", serde_json::to_string_pretty(&list)?);
                } else {
                    println!(
                        "{:<36} | {:<25} | {:<10} | VERIFIED",
                        "BACKUP ID", "CREATED AT", "ITEMS"
                    );
                    println!("{:-<36}-+-{:-<25}-+-{:-<10}-+-{:-<8}", "", "", "", "");
                    for item in list {
                        println!(
                            "{:<36} | {:<25} | {:<10} | {}",
                            item.backup_id,
                            format_iso8601(&item.created_at),
                            item.item_count,
                            item.verified
                        );
                    }
                }
            } else {
                let bkp_id = eng.preservation().create_verified_backup()?;
                if cli.json {
                    println!(
                        "{}",
                        json!({
                            "status": "created_and_verified",
                            "backup_id": bkp_id
                        })
                    );
                } else {
                    println!("Backup created and verified: {bkp_id}");
                }
            }
        }

        Commands::Quarantine(args) => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let rec = eng.reconciler();
            let mut r = rec.lock().map_err(|e| e.to_string())?;

            match args.command.unwrap_or(QuarantineCommands::List) {
                QuarantineCommands::List => {
                    let list = r.list_quarantine()?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&list)?);
                    } else {
                        print!("{}", format_quarantine_table(&list));
                    }
                }
                QuarantineCommands::Inspect { id } => {
                    let list = r.list_quarantine()?;
                    let entry = list
                        .iter()
                        .find(|e| e.id == id)
                        .ok_or_else(|| format!("Quarantine entry '{id}' not found"))?;
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(entry)?);
                    } else {
                        println!("ID:          {}", entry.id);
                        println!("Item ID:     {}", entry.item_id);
                        println!("Reason:      {:?}", entry.reason);
                        println!("Quarantined: {}", format_iso8601(&entry.isolated_at));
                        println!("Resolution:  {:?}", entry.resolution);
                        println!("--------------------------------------------------");
                        println!("{}", entry.raw_payload);
                    }
                }
                QuarantineCommands::Resolve { id, action } => {
                    let resolution = match action.to_lowercase().as_str() {
                        "restore" => QuarantineResolution::RestoredFromRevision {
                            revision_id: "manual".to_string(),
                        },
                        _ => QuarantineResolution::PreservedForForensics,
                    };
                    let success = r.resolve_quarantine(&id, resolution)?;
                    if cli.json {
                        println!("{}", json!({ "id": id, "resolved": success }));
                    } else if success {
                        println!("Quarantine entry '{id}' marked as resolved ({action})");
                    } else {
                        println!("Quarantine entry '{id}' not found");
                    }
                }
            }
        }

        Commands::Export(args) => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let count = eng.preservation().export_to_portable_directory(&args.out)?;
            if cli.json {
                println!(
                    "{}",
                    json!({ "status": "exported", "count": count, "out_dir": args.out })
                );
            } else {
                println!(
                    "Exported {count} content items successfully to {:?}.",
                    args.out
                );
            }
        }

        Commands::Import(args) => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let count = eng
                .preservation()
                .import_from_portable_directory(&args.from)?;
            if cli.json {
                println!(
                    "{}",
                    json!({ "status": "imported", "count": count, "from_dir": args.from })
                );
            } else {
                println!(
                    "Imported {count} content items successfully from {:?}.",
                    args.from
                );
            }
        }

        Commands::Tick => {
            let mut eng = engine.lock().map_err(|e| e.to_string())?;
            eng.tick()?;
            let diag = eng.diagnostics()?;
            if cli.json {
                println!(
                    "{}",
                    json!({
                        "status": "tick_completed",
                        "ticks_total": diag.autonomous_ticks_total,
                        "state": diag.state,
                        "total_items": diag.total_items,
                        "published_items": diag.published_items
                    })
                );
            } else {
                println!(
                    "Autonomous tick executed: state={:?}, total_items={}, published={}",
                    diag.state, diag.total_items, diag.published_items
                );
            }
        }

        Commands::Cache(args) => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let cache_arc = eng.cache();
            let mut cache = cache_arc.lock().map_err(|e| e.to_string())?;

            match args.command.unwrap_or(CacheCommands::Stats) {
                CacheCommands::Stats => {
                    let st = cache.stats();
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&st)?);
                    } else {
                        println!("======================================================================");
                        println!("  JOYRIDE BOUNDED EXECUTION CACHE METRICS");
                        println!("======================================================================");
                        println!("  Total Entries:      {}", st.total_entries);
                        println!("  Total Memory Bytes: {}", st.total_bytes);
                        println!("  Hits:               {}", st.hits);
                        println!("  Misses:             {}", st.misses);
                        println!("  Hit Ratio:          {:.2}%", st.hit_ratio * 100.0);
                        println!("  Evictions:          {}", st.evictions);
                        println!("  Pressure Drops:     {}", st.pressure_drops);
                        println!("  Invalidations:      {}", st.invalidations);
                        println!("  Current Generation: {}", st.current_generation);
                        println!("======================================================================");
                    }
                }
                CacheCommands::Clear => {
                    cache.clear();
                    if cli.json {
                        println!("{}", json!({ "status": "cleared" }));
                    } else {
                        println!("JoyRide execution cache purged successfully.");
                    }
                }
                CacheCommands::Pressure { target_bytes } => {
                    let evicted = cache.handle_memory_pressure(target_bytes);
                    if cli.json {
                        println!(
                            "{}",
                            json!({ "status": "pressure_handled", "evicted": evicted })
                        );
                    } else {
                        println!("Memory pressure pass complete: evicted {evicted} cache entries.");
                    }
                }
                CacheCommands::Explain { key } => {
                    if let Some(expl) = cache.explain(&key) {
                        if cli.json {
                            println!("{}", serde_json::to_string_pretty(&expl)?);
                        } else {
                            println!("======================================================================");
                            println!("  JOYRIDE ENTRY EXPLANATION: {}", expl.key);
                            println!("======================================================================");
                            println!("  Tier / Kind:         {:?}", expl.kind);
                            println!("  Scope:               {}", expl.scope);
                            println!(
                                "  Owner Task:          {}",
                                expl.owner_task_id.as_deref().unwrap_or("none")
                            );
                            println!("  Reusable:            {}", expl.reusable);
                            println!("  Stale:               {}", expl.is_stale);
                            println!("  Expired:             {}", expl.is_expired);
                            println!("  TTL (seconds):       {}", expl.ttl_seconds);
                            println!("  Estimated Bytes:     {}", expl.estimated_bytes);
                            println!("  Eviction Priority:   {}", expl.eviction_priority);
                            println!("  Access Count:        {}", expl.access_count);
                            if !expl.invalidation_reasons.is_empty() {
                                println!(
                                    "  Invalidation:        {}",
                                    expl.invalidation_reasons.join("; ")
                                );
                            }
                            println!("======================================================================");
                        }
                    } else {
                        eprintln!("Entry '{key}' not found in JoyRide cache.");
                        std::process::exit(1);
                    }
                }
                CacheCommands::Invalidate {
                    key,
                    prefix,
                    tag,
                    scope,
                } => {
                    let count = if let Some(k) = key {
                        if cache.invalidate(&k) {
                            1
                        } else {
                            0
                        }
                    } else if let Some(p) = prefix {
                        cache.invalidate_prefix(&p)
                    } else if let Some(t) = tag {
                        cache.invalidate_tag(&t)
                    } else if let Some(s) = scope {
                        cache.invalidate_scope(&s)
                    } else {
                        0
                    };
                    if cli.json {
                        println!(
                            "{}",
                            json!({ "invalidated_count": count, "status": "invalidated" })
                        );
                    } else {
                        println!("Invalidated {count} cache entries.");
                    }
                }
            }
        }

        Commands::Queue(args) => {
            let eng = engine.lock().map_err(|e| e.to_string())?;
            let queue_arc = eng.queue();
            let mut queue = queue_arc.lock().map_err(|e| e.to_string())?;

            match args.command.unwrap_or(QueueCommands::Stats { name: None }) {
                QueueCommands::Stats { name } => {
                    let st = queue.stats(name.as_deref());
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&st)?);
                    } else {
                        println!("======================================================================");
                        println!(
                            "  BROCCOLIQUEUE BACKGROUND TASK ENGINE METRICS [{}]",
                            st.queue_name
                        );
                        println!("======================================================================");
                        println!("  Waiting:         {}", st.waiting);
                        println!("  Active (Leased): {}", st.active);
                        println!("  Delayed:         {}", st.delayed);
                        println!("  Completed:       {}", st.completed);
                        println!("  Failed:          {}", st.failed);
                        println!("  Cancelled:       {}", st.cancelled);
                        println!("  Total Processed: {}", st.total_processed);
                        println!("======================================================================");
                    }
                }
                QueueCommands::List { name, state, limit } => {
                    let state_filter = match state.as_deref() {
                        Some("waiting") => Some(heav3ns_press::domain::queue::JobState::Waiting),
                        Some("active") => Some(heav3ns_press::domain::queue::JobState::Active),
                        Some("delayed") => Some(heav3ns_press::domain::queue::JobState::Delayed),
                        Some("completed") => {
                            Some(heav3ns_press::domain::queue::JobState::Completed)
                        }
                        Some("failed") => Some(heav3ns_press::domain::queue::JobState::Failed),
                        Some("cancelled") => {
                            Some(heav3ns_press::domain::queue::JobState::Cancelled)
                        }
                        _ => None,
                    };
                    let list = queue.list_jobs(name.as_deref(), state_filter, limit);
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&list)?);
                    } else {
                        println!(
                            "{:<32} | {:<12} | {:<10} | {:<5} | ID",
                            "QUEUE", "STATE", "ATTEMPTS", "PRIO"
                        );
                        println!(
                            "{:-<32}-+-{:-<12}-+-{:-<10}-+-{:-<5}-+-{:-<20}",
                            "", "", "", "", ""
                        );
                        for j in list {
                            println!(
                                "{:<32} | {:<12} | {}/{}      | {:<5} | {}",
                                j.queue_name,
                                j.state.as_str(),
                                j.attempts,
                                j.max_attempts,
                                j.priority,
                                j.id
                            );
                        }
                    }
                }
                QueueCommands::Enqueue {
                    name,
                    payload,
                    priority,
                    delay_ms,
                    idempotency_key,
                } => {
                    let val: serde_json::Value = serde_json::from_str(&payload)
                        .unwrap_or(serde_json::Value::String(payload));
                    let job_id = queue.enqueue(
                        &name,
                        val,
                        priority,
                        delay_ms,
                        idempotency_key.as_deref(),
                    )?;
                    if cli.json {
                        println!("{}", json!({ "job_id": job_id, "status": "enqueued" }));
                    } else {
                        println!("Enqueued job '{job_id}' in queue '{name}'");
                    }
                }
                QueueCommands::Claim {
                    worker,
                    name,
                    limit,
                } => {
                    let claimed = if let Some(q_name) = &name {
                        queue.claim_from_queue(q_name, &worker, limit)?
                    } else {
                        queue.claim(&worker, limit)?
                    };
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(&claimed)?);
                    } else {
                        println!("Worker '{worker}' claimed {} jobs", claimed.len());
                        for j in claimed {
                            println!(
                                "  - [{}] token={} available={}",
                                j.id,
                                j.claim_token.unwrap_or_default(),
                                j.available_at
                            );
                        }
                    }
                }
                QueueCommands::Purge {
                    retention_ms,
                    limit,
                } => {
                    let pruned = queue.prune_terminal_jobs(retention_ms, limit)?;
                    if cli.json {
                        println!("{}", json!({ "pruned": pruned, "status": "purged" }));
                    } else {
                        println!("Pruned {pruned} terminal jobs older than {retention_ms}ms");
                    }
                }
                QueueCommands::Retry { id } => {
                    let job = queue.retry(&id)?;
                    if cli.json {
                        println!("{}", json!({ "job_id": job.id, "status": "retried" }));
                    } else {
                        println!("Job '{}' reset to Waiting state for retry.", job.id);
                    }
                }
                QueueCommands::RetryAll { name } => {
                    let count = queue.retry_all_failed(name.as_deref())?;
                    if cli.json {
                        println!("{}", json!({ "retried_count": count, "status": "retried" }));
                    } else {
                        println!("Retried {count} failed jobs.");
                    }
                }
                QueueCommands::ClearFailed { name } => {
                    let count = queue.clear_failed(name.as_deref())?;
                    if cli.json {
                        println!("{}", json!({ "cleared_count": count, "status": "cleared" }));
                    } else {
                        println!("Cleared {count} failed jobs from Dead-Letter Queue.");
                    }
                }
                QueueCommands::PromoteDelayed { name } => {
                    let count = queue.promote_delayed(name.as_deref())?;
                    if cli.json {
                        println!(
                            "{}",
                            json!({ "promoted_count": count, "status": "promoted" })
                        );
                    } else {
                        println!("Promoted {count} delayed jobs to Waiting state.");
                    }
                }
                QueueCommands::Drain { name } => {
                    let count = queue.drain(&name)?;
                    if cli.json {
                        println!(
                            "{}",
                            json!({ "queue": name, "drained_count": count, "status": "drained" })
                        );
                    } else {
                        println!("Drained {count} waiting/delayed jobs from queue '{name}'.");
                    }
                }
                QueueCommands::Progress {
                    id,
                    token,
                    percent,
                    message,
                } => {
                    queue.update_progress(&id, &token, percent, message.as_deref())?;
                    if cli.json {
                        println!(
                            "{}",
                            json!({ "job_id": id, "progress": percent, "status": "updated" })
                        );
                    } else {
                        println!("Job '{id}' progress updated to {percent}%.");
                    }
                }
                QueueCommands::Pause { name } => {
                    queue.pause(&name);
                    if cli.json {
                        println!("{}", json!({ "queue": name, "status": "paused" }));
                    } else {
                        println!("Queue '{name}' paused: workers will not claim new jobs.");
                    }
                }
                QueueCommands::Resume { name } => {
                    queue.resume(&name);
                    if cli.json {
                        println!("{}", json!({ "queue": name, "status": "resumed" }));
                    } else {
                        println!("Queue '{name}' resumed: worker claims enabled.");
                    }
                }
            }
        }

        Commands::Mcp => {
            run_mcp_server(engine)?;
        }
    }

    Ok(())
}

async fn run_server(
    engine: Arc<Mutex<AutonomousEngine>>,
    args: ServeArgs,
) -> Result<(), Box<dyn std::error::Error>> {
    // 1. Ensure bootstrap
    {
        let mut eng = engine.lock().map_err(|e| e.to_string())?;
        eng.bootstrap()?;
    }

    // 2. Launch Background Autonomous Supervisor Loop
    let engine_worker = engine.clone();
    let tick_interval = Duration::from_secs(args.tick_interval_secs);

    tokio::spawn(async move {
        let mut interval = tokio::time::interval(tick_interval);
        loop {
            interval.tick().await;
            if let Ok(mut eng) = engine_worker.lock() {
                if let Err(e) = eng.tick() {
                    eprintln!("[AUTONOMOUS SUPERVISOR ERROR] Tick failed: {e}");
                }
            }
        }
    });

    // 3. Bind TCP listener and serve Axum router (fail-closed admin auth by default)
    let addr = format!("{}:{}", args.host, args.port);
    let listener = TcpListener::bind(&addr).await?;
    let has_env_token = std::env::var("HEAV3NS_PRESS_ADMIN_TOKEN")
        .ok()
        .is_some_and(|v| !v.trim().is_empty());
    let allow_insecure = std::env::var("HEAV3NS_PRESS_ALLOW_INSECURE_NO_AUTH")
        .is_ok_and(|v| matches!(v.trim(), "1" | "true" | "TRUE"));
    let router = if has_env_token || allow_insecure {
        create_router(engine)
    } else {
        let ephemeral = heav3ns_press::plumbing::generate_token();
        eprintln!(
            "[AUTH] Ephemeral admin token active for this server process (set HEAV3NS_PRESS_ADMIN_TOKEN or HEAV3NS_PRESS_ALLOW_INSECURE_NO_AUTH=1 to override)."
        );
        create_router_with_token(engine, ephemeral)
    };

    println!("======================================================================");
    println!("  HEAV3NS-PRESS AUTONOMOUS HTTP SERVER LISTENING ON http://{addr}");
    println!("  RUST-NATIVE. AUTONOMOUS. DEPLOY-AND-ABANDON.");
    println!("======================================================================");

    axum::serve(listener, router).await?;

    Ok(())
}
