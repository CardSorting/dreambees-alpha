// [LAYER: CORE]
//! Retrieval quality evaluation (`Precision@K`, `Recall@K`, `Hit@1`, latency) for `GalxLookupKernel`.

use std::collections::BTreeSet;
use std::time::Instant;

use crate::core::lookup::kernel::GalxLookupKernel;
use crate::domain::{EvalCase, EvalCaseResult, FabricError, RetrievalEvalReport};

impl GalxLookupKernel {
    /// Evaluates retrieval quality (`Precision@K`, `Recall@K`, `Hit@1`, latency)
    /// across a benchmark set of prompt queries and expected image IDs.
    pub fn evaluate_retrieval(
        &self,
        cases: &[EvalCase],
        k: usize,
    ) -> Result<RetrievalEvalReport, FabricError> {
        if cases.is_empty() {
            return Err(FabricError::BadRequest(
                "evaluation cases must not be empty".to_string(),
            ));
        }
        let top_k = k.clamp(1, 100);
        let mut results = Vec::with_capacity(cases.len());
        let mut sum_p = 0.0;
        let mut sum_r = 0.0;
        let mut hits_at_1 = 0usize;
        let mut sum_latency_us = 0u64;

        for case in cases {
            let started = Instant::now();
            let resp = self.lookup(&case.query, top_k)?;
            let latency_us = started.elapsed().as_micros() as u64;

            let expected_set: BTreeSet<&str> =
                case.expected_image_ids.iter().map(String::as_str).collect();
            let retrieved_ids: Vec<String> =
                resp.matches.iter().map(|m| m.image_id.clone()).collect();
            let relevant_retrieved = retrieved_ids
                .iter()
                .filter(|id| expected_set.contains(id.as_str()))
                .count();

            let precision_at_k = if retrieved_ids.is_empty() {
                0.0
            } else {
                relevant_retrieved as f64 / retrieved_ids.len() as f64
            };
            let recall_at_k = if expected_set.is_empty() {
                0.0
            } else {
                relevant_retrieved as f64 / expected_set.len() as f64
            };
            let hit_at_1 = retrieved_ids
                .first()
                .is_some_and(|id| expected_set.contains(id.as_str()));

            sum_p += precision_at_k;
            sum_r += recall_at_k;
            if hit_at_1 {
                hits_at_1 += 1;
            }
            sum_latency_us += latency_us;

            results.push(EvalCaseResult {
                query: case.query.clone(),
                expected_image_ids: case.expected_image_ids.clone(),
                retrieved_image_ids: retrieved_ids,
                top_score: resp.matches.first().map(|m| m.score),
                precision_at_k: (precision_at_k * 10_000.0).round() / 10_000.0,
                recall_at_k: (recall_at_k * 10_000.0).round() / 10_000.0,
                hit_at_1,
                latency_us,
            });
        }

        let n = cases.len() as f64;
        Ok(RetrievalEvalReport {
            k: top_k,
            total_cases: cases.len(),
            mean_precision_at_k: ((sum_p / n) * 10_000.0).round() / 10_000.0,
            mean_recall_at_k: ((sum_r / n) * 10_000.0).round() / 10_000.0,
            hit_at_1_rate: ((hits_at_1 as f64 / n) * 10_000.0).round() / 10_000.0,
            mean_latency_us: sum_latency_us / cases.len() as u64,
            cases: results,
        })
    }
}
