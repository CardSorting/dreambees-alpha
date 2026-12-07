// [LAYER: CORE]
use crate::core::tool_governor::{FlightSlot, ToolExecutionCache};
use crate::core::tool_registry::ToolRegistry;
use crate::domain::types::posture_eval::evaluate_tool_posture;
use crate::domain::types::posture_types::AuthorizationVerdict;
use crate::domain::types::progress::ToolExecutionRecord;
use crate::domain::types::runtime::{
    CancellationToken, ExecutionAuthorityLevel, UserApprovalChoice,
};
use crate::domain::types::tool_schedule::ScheduledToolCall;
use crate::infrastructure::search_tools::resolve_workspace_path;
use crate::plumbing::hash_and_math::lock_unpoison;
use crate::plumbing::text_tokens::canonical_tool_name;
use serde_json::{json, Value};
use std::path::Path;
use std::time::Instant;

impl ToolRegistry {
    pub async fn execute_batch(
        &self,
        calls: &[ScheduledToolCall],
        cwd: &Path,
        authority: ExecutionAuthorityLevel,
        cancel_token: Option<&CancellationToken>,
    ) -> Vec<ToolExecutionRecord> {
        self.execute_batch_meow(calls, cwd, authority, cancel_token)
            .await
            .0
    }

    pub async fn execute_single(
        &self,
        call: &ScheduledToolCall,
        cwd: &Path,
        authority: ExecutionAuthorityLevel,
        cancel_token: Option<&CancellationToken>,
    ) -> ToolExecutionRecord {
        let started = Instant::now();
        let canonical = canonical_tool_name(&call.name);
        let Some(spec) = self.get_spec(canonical) else {
            let err_msg = format!("Tool '{}' not found in registry", call.name);
            return Self::failed_record(call, call.args.clone(), err_msg, None, started);
        };
        self.unlock_tool_by_name(spec.name);

        let (prepared_args, validation) =
            self.parser.prepare_arguments(&call.args, &spec.parameters);
        let prepared_val = Value::Object(prepared_args.clone());
        if !validation.valid {
            let err_msg = format!(
                "Tool '{}' argument schema validation failed: {}",
                canonical,
                validation.errors.join("; ")
            );
            return ToolExecutionRecord {
                name: call.name.clone(),
                call_id: Some(call.id.clone()),
                args: Some(prepared_val),
                output: json!({ "error": err_msg, "suggestions": validation.suggestions }),
                success: false,
                denied: None,
                output_limited: None,
                error: Some(err_msg),
                duration_ms: started.elapsed().as_millis() as u64,
            };
        }

        // Monotonic 9-layer authorization reducer (`ExecutionPosture` + `RepoLaw` + Credential Guard + Session Allowlist)
        let posture = self.effective_posture_for(authority);
        if canonical != "execute_tools" {
            let eval = {
                let law = lock_unpoison(&self.constitution).clone();
                let allowed = lock_unpoison(&self.session_allowlist).clone();
                evaluate_tool_posture(
                    posture,
                    canonical,
                    &prepared_val,
                    spec.is_mutating,
                    law.as_ref(),
                    &allowed,
                )
            };
            match eval.verdict {
                AuthorizationVerdict::Deny => {
                    return Self::failed_record(
                        call,
                        prepared_val,
                        eval.reason,
                        Some(true),
                        started,
                    );
                }
                AuthorizationVerdict::AskUser => {
                    let _approval_serial = self.approval_mutex.lock().await;
                    let gate = lock_unpoison(&self.approval_gate).clone();
                    let choice = if let Some(cb) = gate {
                        cb(canonical, &eval.reason, &eval.session_rule_key)
                    } else {
                        UserApprovalChoice::Deny
                    };
                    match choice {
                        UserApprovalChoice::AllowOnce => {
                            lock_unpoison(&self.turn_approvals)
                                .push(format!("{canonical}: allow_once ({})", eval.layer));
                        }
                        UserApprovalChoice::AllowSession => {
                            let mut allow = lock_unpoison(&self.session_allowlist);
                            if !allow.contains(&eval.session_rule_key) {
                                allow.push(eval.session_rule_key.clone());
                            }
                            lock_unpoison(&self.turn_approvals).push(format!(
                                "{canonical}: allow_session ({})",
                                eval.session_rule_key
                            ));
                        }
                        UserApprovalChoice::Deny => {
                            let msg = format!(
                                "Approval required ({}) — denied: {}",
                                posture.display_label(),
                                eval.reason
                            );
                            return Self::failed_record(
                                call,
                                prepared_val,
                                msg,
                                Some(true),
                                started,
                            );
                        }
                    }
                }
                AuthorizationVerdict::Allow => {}
            }
        }

        // Read-Before-Write & External Staleness Guard (`FileReadTracker`)
        if let Some(p_str) = prepared_args
            .get("path")
            .or_else(|| prepared_args.get("source"))
            .and_then(Value::as_str)
        {
            let resolved = resolve_workspace_path(cwd, p_str);
            if let Err(stale_err) = lock_unpoison(&self.read_tracker)
                .verify_before_mutation(canonical, &resolved, posture)
            {
                return Self::failed_record(call, prepared_val, stale_err, None, started);
            }
        }
        if canonical == "move_file" {
            if let Some(dst_str) = prepared_args.get("target").and_then(Value::as_str) {
                let resolved = resolve_workspace_path(cwd, dst_str);
                if let Err(stale_err) = lock_unpoison(&self.read_tracker)
                    .verify_before_mutation(canonical, &resolved, posture)
                {
                    return Self::failed_record(call, prepared_val, stale_err, None, started);
                }
            }
        }
        if canonical == "apply_unified_diff" {
            if let Some(diff_text) = prepared_args
                .get("diff")
                .or_else(|| prepared_args.get("patch"))
                .and_then(Value::as_str)
            {
                for op in crate::plumbing::fuzzy_patch::DeterministicPatchEngine::parse(diff_text) {
                    let resolved = resolve_workspace_path(cwd, &op.file_path);
                    if let Err(stale_err) = lock_unpoison(&self.read_tracker)
                        .verify_before_mutation(canonical, &resolved, posture)
                    {
                        return Self::failed_record(call, prepared_val, stale_err, None, started);
                    }
                }
            }
        }

        let cacheable = !spec.is_mutating && ToolExecutionCache::is_cacheable(canonical);
        let soft_loop = authority.is_autonomous() || !spec.is_mutating;
        let cache_key = if cacheable {
            let key = ToolExecutionCache::compute_key(canonical, &prepared_args, cwd);
            if let Ok(mut c) = self.cache.lock() {
                if let Some(cached_val) = c.lookup(&key) {
                    let disk_stale = canonical == "view_file"
                        && prepared_args
                            .get("path")
                            .and_then(Value::as_str)
                            .is_some_and(|p_str| {
                                let resolved = crate::core::tool_governor::normalize_tracker_key(
                                    &resolve_workspace_path(cwd, p_str),
                                );
                                if !lock_unpoison(&self.read_tracker).is_disk_fresh(&resolved) {
                                    c.invalidate_paths(&[resolved]);
                                    true
                                } else {
                                    false
                                }
                            });
                    if !disk_stale {
                        if let Ok(mut lb) = self.loop_breaker.lock() {
                            if let Err(loop_err) =
                                lb.record_and_check(canonical, &prepared_args, soft_loop)
                            {
                                return Self::failed_record(
                                    call,
                                    prepared_val,
                                    loop_err,
                                    None,
                                    started,
                                );
                            }
                        }
                        return ToolExecutionRecord {
                            name: call.name.clone(),
                            call_id: Some(call.id.clone()),
                            args: Some(prepared_val),
                            output: cached_val,
                            success: true,
                            denied: None,
                            output_limited: None,
                            error: None,
                            duration_ms: started.elapsed().as_millis() as u64,
                        };
                    }
                }
            }
            Some(key)
        } else {
            if let Ok(mut lb) = self.loop_breaker.lock() {
                if let Err(loop_err) = lb.record_and_check(canonical, &prepared_args, soft_loop) {
                    return Self::failed_record(call, prepared_val, loop_err, None, started);
                }
            }
            None
        };

        let target_resources =
            self.extract_target_resources_from_map(canonical, &prepared_args, cwd);

        if spec.is_mutating {
            self.coalescer.invalidate_paths(&target_resources);
            if let Ok(mut c) = self.cache.lock() {
                c.bump_epoch();
            }
        }

        let mut was_coalesced_follower = false;
        let dispatch_result = if let Some(ref key) = cache_key {
            loop {
                if cancel_token.is_some_and(CancellationToken::is_cancelled) {
                    break Err("Tool execution cancelled by user".to_string());
                }
                match self
                    .coalescer
                    .acquire_with_paths(key, target_resources.clone())
                {
                    FlightSlot::Leader(guard) => {
                        if let Ok(mut lb) = self.loop_breaker.lock() {
                            if let Err(loop_err) =
                                lb.record_and_check(canonical, &prepared_args, soft_loop)
                            {
                                guard.complete(Err(loop_err.clone()));
                                break Err(loop_err);
                            }
                        }
                        let start_epoch = self.cache.lock().map(|c| c.current_epoch()).unwrap_or(0);
                        let res = self
                            .dispatch_builtin(
                                canonical,
                                &prepared_args,
                                cwd,
                                authority,
                                posture,
                                cancel_token,
                            )
                            .await;
                        if cancel_token.is_some_and(CancellationToken::is_cancelled) {
                            // Drop guard without broadcasting cancellation to followers on other tokens
                            // so non-cancelled followers can cleanly retry as the new leader.
                            drop(guard);
                            break Err("Tool execution cancelled by user".to_string());
                        }
                        if let Ok((ref val, denied)) = res {
                            if !denied {
                                if let Ok(mut c) = self.cache.lock() {
                                    c.store_if_epoch(
                                        start_epoch,
                                        key.clone(),
                                        target_resources.clone(),
                                        val.clone(),
                                    );
                                }
                            }
                        }
                        guard.complete(res.clone());
                        break res;
                    }
                    FlightSlot::Follower(mut rx) => {
                        let awaited = loop {
                            if let Some(outcome) = rx.borrow().clone() {
                                break Some(outcome);
                            }
                            let changed = if let Some(tok) = cancel_token {
                                tokio::select! {
                                    biased;
                                    _ = tok.cancelled() => {
                                        break Some(Err("Tool execution cancelled by user".to_string()));
                                    }
                                    r = rx.changed() => r,
                                }
                            } else {
                                rx.changed().await
                            };
                            if changed.is_err() {
                                break rx.borrow().clone();
                            }
                        };
                        if let Some(outcome) = awaited {
                            was_coalesced_follower = true;
                            break outcome;
                        }
                        // Leader was dropped/cancelled before completing; retry as leader.
                    }
                }
            }
        } else {
            self.dispatch_builtin(
                canonical,
                &prepared_args,
                cwd,
                authority,
                posture,
                cancel_token,
            )
            .await
        };

        match dispatch_result {
            Ok((val, denied)) => {
                if spec.is_mutating {
                    self.coalescer.invalidate_paths(&target_resources);
                    if let Ok(mut c) = self.cache.lock() {
                        c.invalidate_paths(&target_resources);
                    }
                    if !denied {
                        let mut rt = lock_unpoison(&self.read_tracker);
                        if canonical == "delete_file" {
                            for p in &target_resources {
                                rt.remove_path(p);
                            }
                        } else if canonical == "move_file" {
                            if let Some(src_str) =
                                prepared_args.get("source").and_then(Value::as_str)
                            {
                                rt.remove_path(&resolve_workspace_path(cwd, src_str));
                            }
                            if let Some(dst_str) =
                                prepared_args.get("target").and_then(Value::as_str)
                            {
                                rt.record_disk_file(&resolve_workspace_path(cwd, dst_str), true);
                            }
                        } else if matches!(
                            canonical,
                            "write_file"
                                | "replace_file_content"
                                | "multi_replace_file_content"
                                | "edit_file_anchored"
                                | "apply_unified_diff"
                        ) {
                            for p in &target_resources {
                                if p.exists() {
                                    rt.record_disk_file(p, true);
                                } else {
                                    rt.remove_path(p);
                                }
                            }
                        }
                    }
                } else if canonical == "view_file" && !denied && !was_coalesced_follower {
                    let full = prepared_args.get("startLine").is_none()
                        && prepared_args.get("endLine").is_none()
                        && prepared_args.get("contentOffset").is_none();
                    for p in &target_resources {
                        lock_unpoison(&self.read_tracker).record_disk_file(p, full);
                    }
                }
                let tool_ok =
                    !denied && val.get("success").and_then(Value::as_bool).unwrap_or(true);
                ToolExecutionRecord {
                    name: call.name.clone(),
                    call_id: Some(call.id.clone()),
                    args: Some(prepared_val),
                    output: val,
                    success: tool_ok,
                    denied: if denied { Some(true) } else { None },
                    output_limited: None,
                    error: if denied {
                        Some("Permission denied for this operation".to_string())
                    } else {
                        None
                    },
                    duration_ms: started.elapsed().as_millis() as u64,
                }
            }
            Err(err_msg) => {
                if spec.is_mutating {
                    self.coalescer.invalidate_paths(&target_resources);
                    if let Ok(mut c) = self.cache.lock() {
                        c.invalidate_paths(&target_resources);
                    }
                }
                Self::failed_record(call, prepared_val, err_msg, None, started)
            }
        }
    }
}
