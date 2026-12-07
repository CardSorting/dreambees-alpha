// [LAYER: CORE]
//! Reproducible Commission 007 (Post-011 Reconciled) Performance & Resource Benchmark Suite (`--ignored`).
//! Run:
//!   HEAV3NS_C007_BENCH_JSON=evidence/commission-007-post011/benchmark_raw_results.json \
//!   cargo test --release --test c007_reconciled_bench -- --ignored --nocapture --test-threads=1

use heav3ns_micro::domain::interfaces::IWorkspaceSnapshotCas;
use heav3ns_micro::infrastructure::workspace_cas::WorkspaceSnapshotCas;
use heav3ns_micro::infrastructure::workspace_cas_codec::{
    max_staging_bytes_for, verify_blob_streaming,
};
use heav3ns_micro::infrastructure::workspace_cas_storage::{
    acquire_cas_lock, committed_cas_bytes_locked, load_manifests_with_paths,
};
use heav3ns_micro::infrastructure::workspace_cas_tx::cas_telemetry;
use heav3ns_micro::infrastructure::workspace_fs_confined::ConfinedWorkspaceDir;
use heav3ns_micro::infrastructure::workspace_restore_tx::{
    persist_restore_tx_journal, recover_restore_tx_journal, DestinationInventoryEntry,
    RestoreTxJournal, RestoreTxState, RESTORE_TX_JOURNAL_VERSION,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

#[cfg(unix)]
#[repr(C)]
struct Timeval {
    tv_sec: i64,
    tv_usec: i32,
}
#[cfg(unix)]
#[repr(C)]
struct Rusage {
    ru_utime: Timeval,
    ru_stime: Timeval,
    ru_maxrss: i64,
    _pad: [i64; 13],
}
#[cfg(unix)]
extern "C" {
    fn getrusage(who: i32, usage: *mut Rusage) -> i32;
}

#[cfg(unix)]
fn cpu_ms_and_rss() -> (f64, u64) {
    let mut ru = std::mem::MaybeUninit::<Rusage>::zeroed();
    unsafe {
        getrusage(0, ru.as_mut_ptr());
        let r = ru.assume_init();
        let cpu = (r.ru_utime.tv_sec as f64 + r.ru_stime.tv_sec as f64) * 1000.0
            + (r.ru_utime.tv_usec as f64 + r.ru_stime.tv_usec as f64) / 1000.0;
        (cpu, r.ru_maxrss.max(0) as u64)
    }
}

fn sha256_hex(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}

fn prng_bytes(len: usize, seed: u64) -> Vec<u8> {
    let mut s = seed ^ 0x9e37_79b9_7f4a_7c15;
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        let b = s.to_le_bytes();
        out.extend_from_slice(&b[..(len - out.len()).min(8)]);
    }
    out
}

fn compressible_bytes(len: usize, seed: u64) -> Vec<u8> {
    let line = format!(
        "pub fn kernel_stream_cas_{seed}(idx: usize, acc: u64) -> u64 {{ acc.wrapping_mul(31).wrapping_add(idx as u64) }}\n"
    );
    let mut out = Vec::with_capacity(len);
    let mut counter = 0u64;
    while out.len() < len {
        let chunk = if counter % 16 == 0 {
            format!("// block {seed}:{counter}\n")
        } else {
            line.clone()
        };
        let take = (len - out.len()).min(chunk.len());
        out.extend_from_slice(&chunk.as_bytes()[..take]);
        counter += 1;
    }
    out
}

fn fresh_bench_ws(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let base = std::env::temp_dir().join(format!(
        "heav3ns-c007-bench-{tag}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&base);
    let ws = base.join("ws");
    fs::create_dir_all(&ws).unwrap();
    let probe = WorkspaceSnapshotCas::open(&ws);
    let cas_root = probe.cas_root().to_path_buf();
    let _ = fs::remove_dir_all(&cas_root);
    (base, ws, cas_root)
}

fn dir_logical_and_physical(dir: &Path, filter: impl Fn(&str) -> bool) -> (u64, u64, usize) {
    let mut logical = 0u64;
    let mut physical = 0u64;
    let mut count = 0usize;
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !filter(&name) {
                continue;
            }
            if let Ok(m) = e.metadata() {
                if m.is_file() {
                    logical = logical.saturating_add(m.len());
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::MetadataExt;
                        physical = physical.saturating_add(m.blocks().saturating_mul(512));
                    }
                    count += 1;
                }
            }
        }
    }
    (logical, physical, count)
}

fn cas_footprint(cas_root: &Path) -> (u64, u64, usize, usize) {
    let (blog, bphys, bcnt) =
        dir_logical_and_physical(&cas_root.join("blobs"), |n| !n.contains(".tmp."));
    let (mlog, mphys, mcnt) = dir_logical_and_physical(&cas_root.join("manifests"), |n| {
        n.ends_with(".json") && !n.starts_with(".tmp_")
    });
    let (_, _, tmps) = dir_logical_and_physical(&cas_root.join("blobs"), |n| n.contains(".tmp."));
    assert_eq!(tmps, 0, "benchmark left leaked temp blobs");
    (blog + mlog, bphys + mphys, bcnt, mcnt)
}

fn verify_workspace_and_cas(
    ws: &Path,
    cas_root: &Path,
    expected_hashes: &BTreeMap<String, String>,
) {
    for (rel, exp_sha) in expected_hashes {
        let actual = sha256_hex(&fs::read(ws.join(rel)).unwrap());
        assert_eq!(&actual, exp_sha, "restored file '{rel}' hash mismatch");
    }
    let manifests = load_manifests_with_paths(cas_root);
    assert!(!manifests.is_empty());
    let mut checked = std::collections::HashSet::new();
    for (_, m) in &manifests {
        for entry in m.files.values() {
            if checked.insert(entry.sha256.clone()) {
                verify_blob_streaming(
                    &cas_root.join("blobs").join(&entry.sha256),
                    &entry.sha256,
                    Some(entry.size),
                )
                .expect("committed CAS blob failed full streaming SHA-256 verification");
            }
        }
    }
    let mut cas = WorkspaceSnapshotCas::open(ws);
    let st1 = cas.reconcile().unwrap();
    let st2 = cas.reconcile().unwrap();
    assert_eq!(st1.tmp_blobs_removed, 0);
    assert_eq!(
        st2.tmp_blobs_removed + st2.orphan_blobs_removed + st2.tmp_manifests_removed,
        0
    );
    let lk = acquire_cas_lock(cas_root).unwrap();
    let (cas_log, _, _, _) = cas_footprint(cas_root);
    assert_eq!(committed_cas_bytes_locked(cas_root, &lk), cas_log);
}

#[derive(Debug, Clone, Serialize)]
struct LatencyDist {
    samples: usize,
    warmup_runs: usize,
    min_ms: f64,
    median_ms: f64,
    p95_ms: f64,
    max_ms: f64,
}

fn summarize_ms(mut vals: Vec<f64>, warmup_runs: usize) -> LatencyDist {
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = vals.len();
    let min_ms = vals[0];
    let max_ms = vals[n - 1];
    let median_ms = if n % 2 == 1 {
        vals[n / 2]
    } else {
        (vals[n / 2 - 1] + vals[n / 2]) / 2.0
    };
    let p95_idx = ((n as f64 * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(n - 1);
    LatencyDist {
        samples: n,
        warmup_runs,
        min_ms,
        median_ms,
        p95_ms: vals[p95_idx],
        max_ms,
    }
}

#[derive(Debug, Clone, Serialize)]
struct WorkloadResult {
    id: String,
    operation: String,
    seed: u64,
    file_count: usize,
    input_bytes: u64,
    latency: LatencyDist,
    per_file_median_ms: f64,
    throughput_mibs: f64,
    cpu_ms_median: f64,
    cpu_util_ratio: f64,
    peak_rss_bytes: u64,
    rss_scope: String,
    committed_logical_bytes: u64,
    committed_physical_bytes: u64,
    compression_ratio: f64,
    theoretical_staging_logical_high_water: u64,
    file_syncs: u64,
    dir_syncs: u64,
    journal_writes: u64,
    linkat_backups: u64,
    restore_staging_bytes: u64,
    correctness_verified: bool,
}

#[derive(Debug, Clone, Serialize)]
struct BenchmarkReport {
    schema_version: u32,
    profile: String,
    workloads: Vec<WorkloadResult>,
}

fn populate_workspace(ws: &Path, specs: &[(String, Vec<u8>)]) -> BTreeMap<String, String> {
    let mut hashes = BTreeMap::new();
    for (rel, data) in specs {
        let p = ws.join(rel);
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&p, data).unwrap();
        hashes.insert(rel.clone(), sha256_hex(data));
    }
    hashes
}

fn exact_batch_staging_peak(
    specs: &[(String, Vec<u8>)],
    cas_root: &Path,
    pre_committed_logical: u64,
) -> u64 {
    // Exact storage_accounting.md §2.2 sequential high-water:
    // H_logical,batch = B_committed + max(max_{k}(sum_{j<k} E_j + S_req(L_k)), sum(E_j) + M_json)
    let mut ordered: Vec<(&String, &Vec<u8>)> = specs.iter().map(|(r, d)| (r, d)).collect();
    ordered.sort_by(|a, b| a.0.cmp(b.0));
    let mut seen_sha = std::collections::HashSet::new();
    let mut running_staged = 0u64;
    let mut peak_stage = 0u64;
    for (_, data) in ordered {
        let sha = sha256_hex(data);
        if !seen_sha.insert(sha.clone()) {
            continue;
        }
        let e_j = fs::metadata(cas_root.join("blobs").join(&sha))
            .map(|m| m.len())
            .unwrap_or(0);
        peak_stage =
            peak_stage.max(running_staged.saturating_add(max_staging_bytes_for(data.len() as u64)));
        running_staged = running_staged.saturating_add(e_j);
    }
    let (m_json, _, _) = dir_logical_and_physical(&cas_root.join("manifests"), |n| {
        n.ends_with(".json") && !n.starts_with(".tmp_")
    });
    pre_committed_logical.saturating_add(peak_stage.max(running_staged.saturating_add(m_json)))
}

fn measure_ingest_and_restore(
    id_prefix: &str,
    seed: u64,
    specs: &[(String, Vec<u8>)],
    samples: usize,
    max_single_blob: u64,
    isolated_rss_mode: Option<&str>,
) -> (WorkloadResult, WorkloadResult) {
    let input_bytes: u64 = specs.iter().map(|(_, d)| d.len() as u64).sum();
    let file_count = specs.len();

    // Isolated child process Peak RSS measurement (parent writes fixtures to disk; child allocates ZERO fixture buffers!)
    let (iso_ingest_rss, iso_restore_rss) = if let Some(mode) = isolated_rss_mode {
        let exe = std::env::current_exe().unwrap();
        let (iso_base, iso_ws, iso_cas) = fresh_bench_ws(&format!("iso-pure-{mode}"));
        populate_workspace(&iso_ws, specs);

        let out_ing = Command::new(&exe)
            .args([
                "--exact",
                "c007_isolated_rss_worker",
                "--ignored",
                "--nocapture",
            ])
            .env("HEAV3NS_C007_ISO_WS", &iso_ws)
            .env("HEAV3NS_C007_ISO_PHASE", "ingest")
            .env("HEAV3NS_C007_ISO_MAX_SINGLE", max_single_blob.to_string())
            .output()
            .unwrap();
        assert!(
            out_ing.status.success(),
            "iso ingest failed: {}",
            String::from_utf8_lossy(&out_ing.stderr)
        );
        let s_ing = String::from_utf8_lossy(&out_ing.stdout);
        let ing_rss = s_ing
            .lines()
            .find_map(|l| l.strip_prefix("ISO_RSS_BYTES="))
            .and_then(|v| v.trim().parse::<u64>().ok())
            .expect("missing ISO_RSS_BYTES");
        let snap_id = s_ing
            .lines()
            .find_map(|l| l.strip_prefix("ISO_SNAP_ID="))
            .map(|v| v.trim().to_string())
            .expect("missing ISO_SNAP_ID");

        for (rel, _) in specs {
            fs::write(iso_ws.join(rel), b"x").unwrap();
        }
        let out_rst = Command::new(&exe)
            .args([
                "--exact",
                "c007_isolated_rss_worker",
                "--ignored",
                "--nocapture",
            ])
            .env("HEAV3NS_C007_ISO_WS", &iso_ws)
            .env("HEAV3NS_C007_ISO_PHASE", "restore")
            .env("HEAV3NS_C007_ISO_MAX_SINGLE", max_single_blob.to_string())
            .env("HEAV3NS_C007_ISO_SNAP", &snap_id)
            .output()
            .unwrap();
        assert!(
            out_rst.status.success(),
            "iso restore failed: {}",
            String::from_utf8_lossy(&out_rst.stderr)
        );
        let s_rst = String::from_utf8_lossy(&out_rst.stdout);
        let rst_rss = s_rst
            .lines()
            .find_map(|l| l.strip_prefix("ISO_RSS_BYTES="))
            .and_then(|v| v.trim().parse::<u64>().ok())
            .expect("missing ISO_RSS_BYTES");

        let _ = fs::remove_dir_all(&iso_base);
        let _ = fs::remove_dir_all(&iso_cas);
        (Some(ing_rss), Some(rst_rss))
    } else {
        (None, None)
    };

    let mut ing_walls = Vec::with_capacity(samples);
    let mut ing_cpus = Vec::with_capacity(samples);
    let mut rst_walls = Vec::with_capacity(samples);
    let mut rst_cpus = Vec::with_capacity(samples);
    let mut last_ing_tel = cas_telemetry::CasTelemetrySnapshot::default();
    let mut last_rst_tel = cas_telemetry::CasTelemetrySnapshot::default();
    let mut last_cas_log = 0u64;
    let mut last_cas_phys = 0u64;
    let mut last_stage_hw = 0u64;

    for run in 0..(samples + 1) {
        let (base, ws, cas_root) = fresh_bench_ws(&format!("{id_prefix}-r{run}"));
        let hashes = populate_workspace(&ws, specs);
        let mut cas = WorkspaceSnapshotCas::open(&ws).with_max_single_blob_bytes(max_single_blob);

        let (c0, _) = cpu_ms_and_rss();
        let t0_tel = cas_telemetry::snapshot();
        let t0 = Instant::now();
        let snap_id = cas.capture_snapshot("cold-ingest", 1).unwrap();
        let wall_ing = t0.elapsed().as_secs_f64() * 1000.0;
        let t1_tel = cas_telemetry::snapshot();
        let (c1, _) = cpu_ms_and_rss();

        let (cas_log, cas_phys, _, _) = cas_footprint(&cas_root);
        let stage_hw = exact_batch_staging_peak(specs, &cas_root, 0);
        if run > 0 {
            ing_walls.push(wall_ing);
            ing_cpus.push((c1 - c0).max(0.0));
            last_ing_tel = cas_telemetry::delta(t0_tel, t1_tel);
            last_cas_log = cas_log;
            last_cas_phys = cas_phys;
            last_stage_hw = stage_hw;
        }

        // Mutate every file to a distinct short payload before restore
        for (rel, _) in specs {
            fs::write(ws.join(rel), b"mutated-before-restore").unwrap();
        }
        let (rc0, _) = cpu_ms_and_rss();
        let rt0_tel = cas_telemetry::snapshot();
        let rt0 = Instant::now();
        cas.restore_full_snapshot(&snap_id).unwrap();
        let wall_rst = rt0.elapsed().as_secs_f64() * 1000.0;
        let rt1_tel = cas_telemetry::snapshot();
        let (rc1, _) = cpu_ms_and_rss();

        if run > 0 {
            rst_walls.push(wall_rst);
            rst_cpus.push((rc1 - rc0).max(0.0));
            last_rst_tel = cas_telemetry::delta(rt0_tel, rt1_tel);
        }

        // Correctness check strictly OUTSIDE timed section!
        if run == samples {
            verify_workspace_and_cas(&ws, &cas_root, &hashes);
        }
        let _ = fs::remove_dir_all(&base);
        let _ = fs::remove_dir_all(&cas_root);
    }

    let (_, proc_rss) = cpu_ms_and_rss();
    let ing_dist = summarize_ms(ing_walls, 1);
    let rst_dist = summarize_ms(rst_walls, 1);
    let ing_cpu_med = summarize_ms(ing_cpus, 1).median_ms;
    let rst_cpu_med = summarize_ms(rst_cpus, 1).median_ms;
    let mib = input_bytes as f64 / (1024.0 * 1024.0);
    let comp_ratio = if last_cas_log > 0 {
        input_bytes as f64 / last_cas_log as f64
    } else {
        0.0
    };

    let ing_res = WorkloadResult {
        id: format!("{id_prefix}_ingest"),
        operation: "cold_ingest".to_string(),
        seed,
        file_count,
        input_bytes,
        per_file_median_ms: ing_dist.median_ms / file_count.max(1) as f64,
        throughput_mibs: mib / (ing_dist.median_ms / 1000.0),
        cpu_ms_median: ing_cpu_med,
        cpu_util_ratio: ing_cpu_med / ing_dist.median_ms.max(0.001),
        peak_rss_bytes: iso_ingest_rss.unwrap_or(proc_rss),
        rss_scope: if iso_ingest_rss.is_some() {
            "isolated_child_process"
        } else {
            "shared_runner_high_water"
        }
        .to_string(),
        committed_logical_bytes: last_cas_log,
        committed_physical_bytes: last_cas_phys,
        compression_ratio: comp_ratio,
        theoretical_staging_logical_high_water: last_stage_hw,
        file_syncs: last_ing_tel.file_syncs,
        dir_syncs: last_ing_tel.dir_syncs,
        journal_writes: last_ing_tel.journal_writes,
        linkat_backups: 0,
        restore_staging_bytes: 0,
        latency: ing_dist,
        correctness_verified: true,
    };

    let rst_res = WorkloadResult {
        id: format!("{id_prefix}_restore"),
        operation: "full_restore".to_string(),
        seed,
        file_count,
        input_bytes,
        per_file_median_ms: rst_dist.median_ms / file_count.max(1) as f64,
        throughput_mibs: mib / (rst_dist.median_ms / 1000.0),
        cpu_ms_median: rst_cpu_med,
        cpu_util_ratio: rst_cpu_med / rst_dist.median_ms.max(0.001),
        peak_rss_bytes: iso_restore_rss.unwrap_or(proc_rss),
        rss_scope: if iso_restore_rss.is_some() {
            "isolated_child_process"
        } else {
            "shared_runner_high_water"
        }
        .to_string(),
        committed_logical_bytes: last_cas_log,
        committed_physical_bytes: last_cas_phys,
        compression_ratio: comp_ratio,
        theoretical_staging_logical_high_water: input_bytes,
        file_syncs: last_rst_tel.file_syncs,
        dir_syncs: last_rst_tel.dir_syncs,
        journal_writes: last_rst_tel.journal_writes,
        linkat_backups: last_rst_tel.linkat_backups,
        restore_staging_bytes: last_rst_tel.staging_bytes,
        latency: rst_dist,
        correctness_verified: true,
    };
    (ing_res, rst_res)
}

fn build_mixed_30m() -> Vec<(String, Vec<u8>)> {
    let mut specs = Vec::with_capacity(20);
    let sz = 1_572_864; // 1.5 MiB each -> 30 MiB exact (31,457,280 B)
    for i in 0..10 {
        specs.push((
            format!("src/mod_{i:02}.rs"),
            compressible_bytes(sz, 5005 + i as u64),
        ));
    }
    for i in 0..10 {
        specs.push((
            format!("assets/bin_{i:02}.dat"),
            prng_bytes(sz, 5105 + i as u64),
        ));
    }
    specs
}

fn build_scaling_64m() -> Vec<(String, Vec<u8>)> {
    let mut specs = Vec::with_capacity(32);
    let sz = 2 * 1024 * 1024; // 2 MiB each -> 64 MiB exact (67,108,864 B)
    for i in 0..16 {
        specs.push((
            format!("src/big_{i:02}.rs"),
            compressible_bytes(sz, 6006 + i as u64),
        ));
    }
    for i in 0..16 {
        specs.push((
            format!("assets/raw_{i:02}.dat"),
            prng_bytes(sz, 6106 + i as u64),
        ));
    }
    specs
}

#[test]
#[ignore]
fn c007_isolated_rss_worker() {
    let ws = PathBuf::from(std::env::var("HEAV3NS_C007_ISO_WS").unwrap());
    let phase = std::env::var("HEAV3NS_C007_ISO_PHASE").unwrap();
    let max_single: u64 = std::env::var("HEAV3NS_C007_ISO_MAX_SINGLE")
        .unwrap()
        .parse()
        .unwrap();
    let mut cas = WorkspaceSnapshotCas::open(&ws).with_max_single_blob_bytes(max_single);
    if phase == "ingest" {
        let snap = cas.capture_snapshot("iso", 1).unwrap();
        let (_, rss) = cpu_ms_and_rss();
        println!("ISO_SNAP_ID={snap}");
        println!("ISO_RSS_BYTES={rss}");
    } else {
        let snap = std::env::var("HEAV3NS_C007_ISO_SNAP").unwrap();
        cas.restore_full_snapshot(&snap).unwrap();
        let (_, rss) = cpu_ms_and_rss();
        println!("ISO_RSS_BYTES={rss}");
    }
}

#[test]
#[ignore]
fn run_c007_reconciled_benchmarks() {
    let mut results: Vec<WorkloadResult> = Vec::new();

    // W01: Small files (200 x 4 KiB = 800 KiB)
    let w01_specs: Vec<(String, Vec<u8>)> = (0..200)
        .map(|i| {
            (
                format!("small/f_{i:03}.rs"),
                compressible_bytes(4096, 1001 + i as u64),
            )
        })
        .collect();
    let (w01_i, w01_r) = measure_ingest_and_restore(
        "W01_small_200x4k",
        1001,
        &w01_specs,
        3,
        2 * 1024 * 1024,
        None,
    );
    results.push(w01_i);
    results.push(w01_r);

    // W02: Medium files (40 x 128 KiB = 5 MiB)
    let w02_specs: Vec<(String, Vec<u8>)> = (0..40)
        .map(|i| {
            (
                format!("med/m_{i:02}.rs"),
                compressible_bytes(128 * 1024, 2002 + i as u64),
            )
        })
        .collect();
    let (w02_i, w02_r) = measure_ingest_and_restore(
        "W02_medium_40x128k",
        2002,
        &w02_specs,
        3,
        2 * 1024 * 1024,
        None,
    );
    results.push(w02_i);
    results.push(w02_r);

    // W03: Large compressible (8 x 2 MiB = 16 MiB)
    let w03_specs: Vec<(String, Vec<u8>)> = (0..8)
        .map(|i| {
            (
                format!("comp/c_{i:02}.rs"),
                compressible_bytes(2 * 1024 * 1024, 3003 + i as u64),
            )
        })
        .collect();
    let (w03_i, w03_r) = measure_ingest_and_restore(
        "W03_large_comp_16m",
        3003,
        &w03_specs,
        3,
        4 * 1024 * 1024,
        None,
    );
    results.push(w03_i);
    results.push(w03_r);

    // W04: Large incompressible (8 x 2 MiB = 16 MiB)
    let w04_specs: Vec<(String, Vec<u8>)> = (0..8)
        .map(|i| {
            (
                format!("raw/r_{i:02}.bin"),
                prng_bytes(2 * 1024 * 1024, 4004 + i as u64),
            )
        })
        .collect();
    let (w04_i, w04_r) = measure_ingest_and_restore(
        "W04_large_incomp_16m",
        4004,
        &w04_specs,
        3,
        4 * 1024 * 1024,
        None,
    );
    results.push(w04_i);
    results.push(w04_r);

    // W05: Mixed 30 MiB (20 x 1.5 MiB: 10 compressible + 10 incompressible) — isolated child RSS!
    let w05_specs = build_mixed_30m();
    let (w05_i, w05_r) = measure_ingest_and_restore(
        "W05_mixed_30m",
        5005,
        &w05_specs,
        5,
        2 * 1024 * 1024,
        Some("mixed_30m"),
    );
    results.push(w05_i);
    results.push(w05_r);

    // W06: Scaling 64 MiB (32 x 2 MiB: 16 compressible + 16 incompressible) — isolated child RSS!
    let w06_specs = build_scaling_64m();
    let (w06_i, w06_r) = measure_ingest_and_restore(
        "W06_scaling_64m",
        6006,
        &w06_specs,
        3,
        4 * 1024 * 1024,
        Some("scaling_64m"),
    );
    results.push(w06_i);
    results.push(w06_r);

    // W07: Warm 95% Dedup-Heavy (30 MiB mixed, 19/20 unchanged, 1/20 modified — post-R2 full crypto verification!)
    {
        let (base, ws, cas_root) = fresh_bench_ws("W07_warm95_30m");
        let mut latest_hashes = populate_workspace(&ws, &w05_specs);
        let mut cas = WorkspaceSnapshotCas::open(&ws);
        cas.capture_snapshot("base", 0).unwrap();
        let mut walls = Vec::new();
        let mut cpus = Vec::new();
        let mut last_tel = cas_telemetry::CasTelemetrySnapshot::default();
        let mut last_pre_committed = 0u64;
        let mut last_mod_bytes = Vec::new();
        let input_bytes: u64 = w05_specs.iter().map(|(_, d)| d.len() as u64).sum();
        for run in 0..6u64 {
            let (pre_log, _, _, _) = cas_footprint(&cas_root);
            let mod_data = compressible_bytes(1_572_864, 7007 + run);
            fs::write(ws.join("src/mod_00.rs"), &mod_data).unwrap();
            latest_hashes.insert("src/mod_00.rs".to_string(), sha256_hex(&mod_data));
            let (c0, _) = cpu_ms_and_rss();
            let t0_tel = cas_telemetry::snapshot();
            let t0 = Instant::now();
            cas.capture_snapshot(&format!("warm-{run}"), run + 1)
                .unwrap();
            let w = t0.elapsed().as_secs_f64() * 1000.0;
            let t1_tel = cas_telemetry::snapshot();
            let (c1, _) = cpu_ms_and_rss();
            if run > 0 {
                walls.push(w);
                cpus.push((c1 - c0).max(0.0));
                last_tel = cas_telemetry::delta(t0_tel, t1_tel);
                last_pre_committed = pre_log;
                last_mod_bytes = mod_data;
            }
        }
        // Full cryptographic correctness & fixed-point verification strictly OUTSIDE timed loop!
        verify_workspace_and_cas(&ws, &cas_root, &latest_hashes);
        let (cas_log, cas_phys, _, _) = cas_footprint(&cas_root);
        let warm_hw = exact_batch_staging_peak(
            &[("src/mod_00.rs".to_string(), last_mod_bytes)],
            &cas_root,
            last_pre_committed,
        );
        let (_, rss) = cpu_ms_and_rss();
        let dist = summarize_ms(walls, 1);
        let cpu_med = summarize_ms(cpus, 1).median_ms;
        results.push(WorkloadResult {
            id: "W07_warm95_dedup_30m".to_string(),
            operation: "warm_95pct_dedup_full_crypto_verify".to_string(),
            seed: 7007,
            file_count: 20,
            input_bytes,
            per_file_median_ms: dist.median_ms / 20.0,
            throughput_mibs: (input_bytes as f64 / (1024.0 * 1024.0)) / (dist.median_ms / 1000.0),
            cpu_ms_median: cpu_med,
            cpu_util_ratio: cpu_med / dist.median_ms.max(0.001),
            peak_rss_bytes: rss,
            rss_scope: "shared_runner_high_water".to_string(),
            committed_logical_bytes: cas_log,
            committed_physical_bytes: cas_phys,
            compression_ratio: input_bytes as f64 / cas_log.max(1) as f64,
            theoretical_staging_logical_high_water: warm_hw,
            file_syncs: last_tel.file_syncs,
            dir_syncs: last_tel.dir_syncs,
            journal_writes: 0,
            linkat_backups: 0,
            restore_staging_bytes: 0,
            latency: dist,
            correctness_verified: true,
        });
        let _ = fs::remove_dir_all(&base);
        let _ = fs::remove_dir_all(&cas_root);
    }

    // W08: Repeated Identical Content (32 x 512 KiB = 16 MiB identical compressible files -> 1 blob!)
    {
        let identical = compressible_bytes(512 * 1024, 8008);
        let w08_specs: Vec<(String, Vec<u8>)> = (0..32)
            .map(|i| (format!("dup/d_{i:02}.rs"), identical.clone()))
            .collect();
        let (w08_i, w08_r) = measure_ingest_and_restore(
            "W08_identical_32x512k",
            8008,
            &w08_specs,
            3,
            2 * 1024 * 1024,
            None,
        );
        results.push(w08_i);
        results.push(w08_r);
    }

    // W09: Concurrent 4 distinct workspaces — cleanly separated timed ingest (W09a) & restore (W09b), ZERO instrumentation inside timers!
    {
        let (mut ing_walls, mut ing_cpus, mut rst_walls, mut rst_cpus) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let (mut last_ing_tel, mut last_rst_tel) = (
            cas_telemetry::CasTelemetrySnapshot::default(),
            cas_telemetry::CasTelemetrySnapshot::default(),
        );
        let (mut agg_log, mut agg_phys, mut agg_ing_hw) = (0u64, 0u64, 0u64);
        for run in 0..4usize {
            let mut prepared = Vec::new();
            for wid in 0..4u64 {
                let (b, w, c) = fresh_bench_ws(&format!("W09-r{run}-w{wid}"));
                let specs: Vec<(String, Vec<u8>)> = (0..8)
                    .map(|i| {
                        (
                            format!("f_{i}.dat"),
                            if i % 2 == 0 {
                                compressible_bytes(512 * 1024, 9009 + wid * 100 + i)
                            } else {
                                prng_bytes(512 * 1024, 9509 + wid * 100 + i)
                            },
                        )
                    })
                    .collect();
                let hashes = populate_workspace(&w, &specs);
                prepared.push((b, w, c, specs, hashes));
            }
            // Phase 1 (W09a): pure concurrent 4-workspace capture_snapshot (ZERO fixture mutation or cas_footprint inside timer!)
            let (ic0, _) = cpu_ms_and_rss();
            let it0_tel = cas_telemetry::snapshot();
            let it0 = Instant::now();
            let mut ihs = Vec::new();
            for (b, w, c, specs, hashes) in prepared {
                ihs.push(std::thread::spawn(move || {
                    let mut cas = WorkspaceSnapshotCas::open(&w);
                    let sid = cas.capture_snapshot("conc", 1).unwrap();
                    (b, w, c, specs, hashes, cas, sid)
                }));
            }
            let mut after_ing: Vec<_> = ihs.into_iter().map(|h| h.join().unwrap()).collect();
            let ing_wall = it0.elapsed().as_secs_f64() * 1000.0;
            let it1_tel = cas_telemetry::snapshot();
            let (ic1, _) = cpu_ms_and_rss();

            // Strictly OUTSIDE timers: compute footprint + exact §2.3 additive high-water, and mutate workspaces before restore!
            let (mut run_log, mut run_phys, mut run_hw) = (0u64, 0u64, 0u64);
            for (_, w, c, specs, _, _, _) in &mut after_ing {
                let (cl, cp, _, _) = cas_footprint(c);
                run_log += cl;
                run_phys += cp;
                run_hw += exact_batch_staging_peak(specs, c, 0);
                for (rel, _) in specs.iter() {
                    fs::write(w.join(rel), b"x").unwrap();
                }
            }

            // Phase 2 (W09b): pure concurrent 4-workspace restore_full_snapshot (ZERO instrumentation inside timer!)
            let (rc0, _) = cpu_ms_and_rss();
            let rt0_tel = cas_telemetry::snapshot();
            let rt0 = Instant::now();
            let mut rhs = Vec::new();
            for (b, w, c, _, hashes, mut cas, sid) in after_ing {
                rhs.push(std::thread::spawn(move || {
                    cas.restore_full_snapshot(&sid).unwrap();
                    (b, w, c, hashes)
                }));
            }
            let finished: Vec<_> = rhs.into_iter().map(|h| h.join().unwrap()).collect();
            let rst_wall = rt0.elapsed().as_secs_f64() * 1000.0;
            let rt1_tel = cas_telemetry::snapshot();
            let (rc1, _) = cpu_ms_and_rss();

            if run > 0 {
                ing_walls.push(ing_wall);
                ing_cpus.push((ic1 - ic0).max(0.0));
                last_ing_tel = cas_telemetry::delta(it0_tel, it1_tel);
                rst_walls.push(rst_wall);
                rst_cpus.push((rc1 - rc0).max(0.0));
                last_rst_tel = cas_telemetry::delta(rt0_tel, rt1_tel);
                agg_log = run_log;
                agg_phys = run_phys;
                agg_ing_hw = run_hw;
            }
            for (b, w, c, hashes) in finished {
                if run == 3 {
                    verify_workspace_and_cas(&w, &c, &hashes);
                }
                let _ = fs::remove_dir_all(&b);
                let _ = fs::remove_dir_all(&c);
            }
        }
        let (_, rss) = cpu_ms_and_rss();
        let total_bytes = 4 * 8 * 512 * 1024u64;
        let idist = summarize_ms(ing_walls, 1);
        let icpu = summarize_ms(ing_cpus, 1).median_ms;
        results.push(WorkloadResult {
            id: "W09a_concurrent_4ws_ingest_16m".to_string(),
            operation: "concurrent_4ws_ingest".to_string(),
            seed: 9009,
            file_count: 32,
            input_bytes: total_bytes,
            per_file_median_ms: idist.median_ms / 32.0,
            throughput_mibs: (total_bytes as f64 / (1024.0 * 1024.0)) / (idist.median_ms / 1000.0),
            cpu_ms_median: icpu,
            cpu_util_ratio: icpu / idist.median_ms.max(0.001),
            peak_rss_bytes: rss,
            rss_scope: "shared_runner_high_water".to_string(),
            committed_logical_bytes: agg_log,
            committed_physical_bytes: agg_phys,
            compression_ratio: total_bytes as f64 / agg_log.max(1) as f64,
            theoretical_staging_logical_high_water: agg_ing_hw,
            file_syncs: last_ing_tel.file_syncs,
            dir_syncs: last_ing_tel.dir_syncs,
            journal_writes: 0,
            linkat_backups: 0,
            restore_staging_bytes: 0,
            latency: idist,
            correctness_verified: true,
        });
        let rdist = summarize_ms(rst_walls, 1);
        let rcpu = summarize_ms(rst_cpus, 1).median_ms;
        results.push(WorkloadResult {
            id: "W09b_concurrent_4ws_restore_16m".to_string(),
            operation: "concurrent_4ws_restore".to_string(),
            seed: 9009,
            file_count: 32,
            input_bytes: total_bytes,
            per_file_median_ms: rdist.median_ms / 32.0,
            throughput_mibs: (total_bytes as f64 / (1024.0 * 1024.0)) / (rdist.median_ms / 1000.0),
            cpu_ms_median: rcpu,
            cpu_util_ratio: rcpu / rdist.median_ms.max(0.001),
            peak_rss_bytes: rss,
            rss_scope: "shared_runner_high_water".to_string(),
            committed_logical_bytes: agg_log,
            committed_physical_bytes: agg_phys,
            compression_ratio: total_bytes as f64 / agg_log.max(1) as f64,
            theoretical_staging_logical_high_water: total_bytes,
            file_syncs: last_rst_tel.file_syncs,
            dir_syncs: last_rst_tel.dir_syncs,
            journal_writes: last_rst_tel.journal_writes,
            linkat_backups: last_rst_tel.linkat_backups,
            restore_staging_bytes: last_rst_tel.staging_bytes,
            latency: rdist,
            correctness_verified: true,
        });
    }

    // W10: Clean no-op reconcile (100 runs) + 20-file Publishing crash recovery (5 runs)
    {
        let (base, ws, cas_root) = fresh_bench_ws("W10_reconcile_noop");
        fs::write(ws.join("a.rs"), compressible_bytes(64 * 1024, 10010)).unwrap();
        let mut cas = WorkspaceSnapshotCas::open(&ws);
        cas.capture_snapshot("s0", 0).unwrap();
        let mut noop_walls = Vec::with_capacity(100);
        let t0_tel = cas_telemetry::snapshot();
        for _ in 0..10 {
            let _ = cas.reconcile().unwrap();
        }
        for _ in 0..100 {
            let t0 = Instant::now();
            let _ = cas.reconcile().unwrap();
            noop_walls.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        let d_tel = cas_telemetry::delta(t0_tel, cas_telemetry::snapshot());
        let dist = summarize_ms(noop_walls, 10);
        let (cl, cp, _, _) = cas_footprint(&cas_root);
        let (_, rss) = cpu_ms_and_rss();
        results.push(WorkloadResult {
            id: "W10a_reconcile_noop_100runs".to_string(),
            operation: "reconcile_noop".to_string(),
            seed: 10010,
            file_count: 1,
            input_bytes: 0,
            per_file_median_ms: dist.median_ms,
            throughput_mibs: 0.0,
            cpu_ms_median: 0.0,
            cpu_util_ratio: 0.0,
            peak_rss_bytes: rss,
            rss_scope: "shared_runner_high_water".to_string(),
            committed_logical_bytes: cl,
            committed_physical_bytes: cp,
            compression_ratio: 1.0,
            theoretical_staging_logical_high_water: 0,
            file_syncs: d_tel.file_syncs,
            dir_syncs: d_tel.dir_syncs,
            journal_writes: 0,
            linkat_backups: 0,
            restore_staging_bytes: 0,
            latency: dist,
            correctness_verified: true,
        });
        let _ = fs::remove_dir_all(&base);
        let _ = fs::remove_dir_all(&cas_root);

        // W10b: 20-file Publishing crash recovery
        let mut rec_walls = Vec::new();
        let mut last_rtel = cas_telemetry::CasTelemetrySnapshot::default();
        for run in 0..6usize {
            let (b, w, c) = fresh_bench_ws(&format!("W10b-rec-{run}"));
            let _cas_init = WorkspaceSnapshotCas::open(&w);
            let mut entries = Vec::new();
            for i in 0..20 {
                let rel = format!("f_{i:02}.txt");
                let old = format!("old-{i}").into_bytes();
                let new = format!("new-{i}").into_bytes();
                let bak = format!(".bak{i:02}.heav3ns-cas-tmp-1-1-{i}");
                let stg = format!(".stg{i:02}.heav3ns-cas-tmp-1-1-{i}");
                fs::write(w.join(&bak), &old).unwrap();
                fs::write(w.join(&stg), &new).unwrap();
                fs::write(w.join(&rel), &new).unwrap();
                entries.push(DestinationInventoryEntry {
                    rel_path: rel,
                    expected_old_sha256: Some(sha256_hex(&old)),
                    expected_old_size: Some(old.len() as u64),
                    expected_old_was_dir: false,
                    target_sha256: Some(sha256_hex(&new)),
                    target_size: Some(new.len() as u64),
                    staged_tmp_rel: Some(stg),
                    backup_tmp_rel: Some(bak),
                });
            }
            let confined = ConfinedWorkspaceDir::open(&w).unwrap();
            let j = RestoreTxJournal {
                version: RESTORE_TX_JOURNAL_VERSION,
                tx_id: format!("bench-rec-{run}"),
                workspace_root: w.clone(),
                root_id: confined.root_id(),
                state: RestoreTxState::Publishing,
                created_dirs: Vec::new(),
                entries,
            };
            persist_restore_tx_journal(&c, &j).unwrap();
            let t0_tel = cas_telemetry::snapshot();
            let t0 = Instant::now();
            let actions = recover_restore_tx_journal(&c, Some(&confined)).unwrap();
            let wall = t0.elapsed().as_secs_f64() * 1000.0;
            let dt = cas_telemetry::delta(t0_tel, cas_telemetry::snapshot());
            assert!(actions >= 20);
            assert_eq!(recover_restore_tx_journal(&c, Some(&confined)).unwrap(), 0);
            if run > 0 {
                rec_walls.push(wall);
                last_rtel = dt;
            }
            let _ = fs::remove_dir_all(&b);
            let _ = fs::remove_dir_all(&c);
        }
        let rdist = summarize_ms(rec_walls, 1);
        results.push(WorkloadResult {
            id: "W10b_recovery_publishing_20files".to_string(),
            operation: "wal_recovery_publishing_to_rollback".to_string(),
            seed: 10011,
            file_count: 20,
            input_bytes: 0,
            per_file_median_ms: rdist.median_ms / 20.0,
            throughput_mibs: 0.0,
            cpu_ms_median: 0.0,
            cpu_util_ratio: 0.0,
            peak_rss_bytes: rss,
            rss_scope: "shared_runner_high_water".to_string(),
            committed_logical_bytes: 0,
            committed_physical_bytes: 0,
            compression_ratio: 1.0,
            theoretical_staging_logical_high_water: 0,
            file_syncs: last_rtel.file_syncs,
            dir_syncs: last_rtel.dir_syncs,
            journal_writes: last_rtel.journal_writes,
            linkat_backups: 0,
            restore_staging_bytes: 0,
            latency: rdist,
            correctness_verified: true,
        });
    }

    // W11: Interrupted dual-staging crash recovery (stranded .raw + .z files reclaimed via reconcile)
    {
        let mut walls = Vec::new();
        let mut last_tel = cas_telemetry::CasTelemetrySnapshot::default();
        let mut stranded_log = 0u64;
        let mut stranded_phys = 0u64;
        for run in 0..6usize {
            let (b, w, c) = fresh_bench_ws(&format!("W11-interrupted-{run}"));
            let mut cas = WorkspaceSnapshotCas::open(&w);
            fs::write(w.join("keep.txt"), b"keep").unwrap();
            cas.capture_snapshot("base", 0).unwrap();
            for k in 0..4u64 {
                fs::write(
                    c.join("blobs")
                        .join(format!("ingest.tmp.99999.1000.{k}.raw")),
                    prng_bytes(512 * 1024, 11000 + k),
                )
                .unwrap();
                fs::write(
                    c.join("blobs").join(format!("ingest.tmp.99999.1000.{k}.z")),
                    prng_bytes(512 * 1024 + 512, 11100 + k),
                )
                .unwrap();
            }
            let (sl, sp, cnt) = dir_logical_and_physical(&c.join("blobs"), |n| n.contains(".tmp."));
            assert_eq!(cnt, 8);
            let t0_tel = cas_telemetry::snapshot();
            let t0 = Instant::now();
            let st = cas.reconcile().unwrap();
            let wall = t0.elapsed().as_secs_f64() * 1000.0;
            let dt = cas_telemetry::delta(t0_tel, cas_telemetry::snapshot());
            assert_eq!(st.tmp_blobs_removed, 8);
            assert_eq!(cas.reconcile().unwrap().tmp_blobs_removed, 0);
            if run > 0 {
                walls.push(wall);
                last_tel = dt;
                stranded_log = sl;
                stranded_phys = sp;
            }
            let _ = fs::remove_dir_all(&b);
            let _ = fs::remove_dir_all(&c);
        }
        let dist = summarize_ms(walls, 1);
        let (_, rss) = cpu_ms_and_rss();
        results.push(WorkloadResult {
            id: "W11_interrupted_dual_stage_reclaim".to_string(),
            operation: "reclaim_8_stranded_dual_stage_temps".to_string(),
            seed: 11000,
            file_count: 8,
            input_bytes: stranded_log,
            per_file_median_ms: dist.median_ms / 8.0,
            throughput_mibs: (stranded_log as f64 / (1024.0 * 1024.0)) / (dist.median_ms / 1000.0),
            cpu_ms_median: 0.0,
            cpu_util_ratio: 0.0,
            peak_rss_bytes: rss,
            rss_scope: "shared_runner_high_water".to_string(),
            committed_logical_bytes: stranded_log,
            committed_physical_bytes: stranded_phys,
            compression_ratio: 1.0,
            theoretical_staging_logical_high_water: stranded_log,
            file_syncs: last_tel.file_syncs,
            dir_syncs: last_tel.dir_syncs,
            journal_writes: 0,
            linkat_backups: 0,
            restore_staging_bytes: 0,
            latency: dist,
            correctness_verified: true,
        });
    }

    for r in &results {
        println!(
            "BENCH {} | files={} in_B={} | med={:.2}ms p95={:.2}ms min={:.2}ms max={:.2}ms | {:.2} MiB/s | cpu={:.2}ms | rss={:.2}MiB({}) | cas_log={}B cas_phys={}B ratio={:.2}x | fsync={} dsync={} jw={}",
            r.id, r.file_count, r.input_bytes,
            r.latency.median_ms, r.latency.p95_ms, r.latency.min_ms, r.latency.max_ms,
            r.throughput_mibs, r.cpu_ms_median,
            r.peak_rss_bytes as f64 / (1024.0 * 1024.0), r.rss_scope,
            r.committed_logical_bytes, r.committed_physical_bytes, r.compression_ratio,
            r.file_syncs, r.dir_syncs, r.journal_writes
        );
    }

    if let Ok(json_path) = std::env::var("HEAV3NS_C007_BENCH_JSON") {
        let report = BenchmarkReport {
            schema_version: 1,
            profile: "release (opt-level=3, lto=thin, codegen-units=1)".to_string(),
            workloads: results,
        };
        fs::write(&json_path, serde_json::to_string_pretty(&report).unwrap()).unwrap();
        println!("WROTE_JSON={json_path}");
    }
}
