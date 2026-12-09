// [LAYER: DOMAIN]
//! ZENITH 2.0 Composed Image Retrieval (CIR) & Adaptive Execution Planner (0% I/O).
//!
//! Implements Sections 4, 6, 7, and 8 of the ZENITH 2.0 Commission:
//! - **Composed Image Retrieval**: Combines a reference image's multi-vector facet
//!   representation with a natural-language modification instruction (e.g.,
//!   `"Keep the framing, make the environment darker, and introduce Gothic architecture"`),
//!   preserving untouched facets while surgically modifying targeted facets.
//! - **Adaptive Execution Planner**: Routes simple, high-confidence requests to the
//!   `Fast` path, multi-facet/composed requests to `Enhanced` (Multi-Vector `MaxSim` +
//!   Calibrated RRF), and low-margin/complex requests to `Reasoning` (Cross-Facet
//!   Constraint Verification + Explainable Audit).
//! - **Calibrated Rank Fusion**: Uses Reciprocal Rank Fusion (`1 / (k + rank)`) rather
//!   than blindly summing uncalibrated raw scores across modalities.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::domain::ml::embeddings::{CorpusSemanticAccelerator, SemanticEmbedder};
use crate::domain::ml::multi_vector::{
    late_interaction_maxsim, FacetGroundingMatch, MultiVectorEncoder, MultiVectorVisualRep,
    VisualFacetKind, VisualToken, MULTIVECTOR_MODEL_ID, MULTIVECTOR_MODEL_VERSION,
};
use crate::domain::ml::weight_index::{
    InvertedWeightIndex, WeightedInferenceCandidate, WeightedQueryParams,
};
use crate::domain::FabricError;

/// Adaptive compute tier selected by `AdaptiveExecutionPlanner`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionTier {
    /// Lightweight sparse + global semantic retrieval (no multi-vector rerank needed).
    Fast,
    /// Coarse retrieval + Multi-Vector Late-Interaction `MaxSim` + Calibrated RRF.
    Enhanced,
    /// Enhanced + Query Decomposition + Cross-Facet Constraint Preservation Audit.
    Reasoning,
}

/// Inspectable decision emitted by `AdaptiveExecutionPlanner`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdaptiveExecutionPlan {
    pub tier: ExecutionTier,
    pub reason: String,
    pub query_facet_count: usize,
    pub is_composed_retrieval: bool,
    pub coarse_confidence_margin: f32,
    pub early_stopped: bool,
}

/// Request payload for `POST /api/micro/aci/compose-retrieve`.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct ComposedRetrievalRequest {
    /// Optional reference image ID to anchor composed retrieval.
    pub reference_image_id: Option<String>,
    /// Natural-language creative query or modification instruction.
    pub instruction: String,
    /// Explicit facets to preserve from the reference image (also auto-inferred from phrasing).
    #[serde(default)]
    pub preserve_facets: Vec<VisualFacetKind>,
    /// Negative constraints / characteristics to strictly exclude.
    #[serde(default)]
    pub excluded_terms: Vec<String>,
    pub style: Option<String>,
    pub mood: Option<String>,
    pub aspect_ratio: Option<String>,
    /// Optional latency budget in milliseconds (e.g., `<= 2` forces `Fast` path).
    pub latency_budget_ms: Option<u64>,
    pub limit: Option<usize>,
}

/// Single ranked candidate with calibrated RRF score and per-facet grounding explanation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComposedRetrievalItem {
    pub rank: usize,
    pub candidate: WeightedInferenceCandidate,
    pub calibrated_rrf_score: f32,
    pub late_interaction_maxsim: f32,
    pub global_cosine: f32,
    pub constraint_preserved: bool,
    pub grounding_matches: Vec<FacetGroundingMatch>,
}

/// Complete traceable result of a ZENITH 2.0 Composed & Adaptive Retrieval execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComposedRetrievalResult {
    pub execution_plan: AdaptiveExecutionPlan,
    pub reference_image_id: Option<String>,
    pub preserved_facets: Vec<VisualFacetKind>,
    pub modified_facets: Vec<VisualFacetKind>,
    pub excluded_terms: Vec<String>,
    pub total_candidates_evaluated: usize,
    pub items: Vec<ComposedRetrievalItem>,
}

/// Structured creative intent parsed from compound human language (ZENITH 3.0 Section 8).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StructuredCreativeIntent {
    pub must_preserve: Vec<VisualFacetKind>,
    pub must_change: Vec<VisualFacetKind>,
    pub exclusions: Vec<String>,
    pub exclude_near_duplicates: bool,
}

/// Parses compound creative instructions into structured `must_preserve`, `must_change`,
/// `exclusions`, and near-duplicate suppression directives.
pub fn parse_structured_creative_intent(
    instruction: &str,
    explicit_preserve: &[VisualFacetKind],
    explicit_exclusions: &[String],
) -> StructuredCreativeIntent {
    let all_facets = [
        VisualFacetKind::Subject,
        VisualFacetKind::Foreground,
        VisualFacetKind::Environment,
        VisualFacetKind::SpatialLayout,
        VisualFacetKind::Lighting,
        VisualFacetKind::Style,
        VisualFacetKind::Palette,
    ];
    let facet_checks: &[(&[&str], VisualFacetKind)] = &[
        (
            &[
                "framing",
                "composition",
                "angle",
                "layout",
                "shot",
                "silhouette",
            ],
            VisualFacetKind::SpatialLayout,
        ),
        (
            &[
                "subject",
                "character",
                "figure",
                "person",
                "warrior",
                "dog",
                "silhouette",
            ],
            VisualFacetKind::Subject,
        ),
        (&["foreground"], VisualFacetKind::Foreground),
        (&["style", "medium", "aesthetic"], VisualFacetKind::Style),
        (
            &["lighting", "light", "mood", "atmosphere"],
            VisualFacetKind::Lighting,
        ),
        (
            &["environment", "background", "setting"],
            VisualFacetKind::Environment,
        ),
        (&["color", "palette", "material"], VisualFacetKind::Palette),
    ];

    let mut intent = StructuredCreativeIntent {
        must_preserve: explicit_preserve.to_vec(),
        exclusions: explicit_exclusions.to_vec(),
        ..Default::default()
    };

    let lower_full = instruction.to_ascii_lowercase();
    if lower_full.contains("not another version")
        || lower_full.contains("different interpretation")
        || lower_full.contains("not the same image")
    {
        intent.exclude_near_duplicates = true;
    }

    let keep_all =
        lower_full.contains("keep everything") || lower_full.contains("preserve everything");
    if keep_all {
        for f in all_facets {
            if !intent.must_preserve.contains(&f) {
                intent.must_preserve.push(f);
            }
        }
    }

    let preserve_markers = ["keep ", "preserve ", "same ", "maintain ", "retain "];
    let change_markers = [
        "except ",
        "change ",
        "different ",
        "not the ",
        "replace ",
        "swap ",
        "switch ",
    ];

    for clause in instruction.split([',', ';', '.']) {
        let cl = clause.to_ascii_lowercase();

        if let Some(pos) = change_markers.iter().filter_map(|m| cl.find(m)).min() {
            let tail = &cl[pos..];
            for (keywords, facet) in facet_checks {
                if keywords.iter().any(|k| tail.contains(k)) {
                    intent.must_preserve.retain(|f| f != facet);
                    if !intent.must_change.contains(facet) {
                        intent.must_change.push(*facet);
                    }
                }
            }
        }

        let preserve_slice = cl
            .split("except ")
            .next()
            .unwrap_or(&cl)
            .split("but ")
            .next()
            .unwrap_or(&cl)
            .split("not the ")
            .next()
            .unwrap_or(&cl);
        if preserve_markers.iter().any(|m| preserve_slice.contains(m)) {
            for (keywords, facet) in facet_checks {
                if keywords.iter().any(|k| preserve_slice.contains(k))
                    && !intent.must_change.contains(facet)
                    && !intent.must_preserve.contains(facet)
                {
                    intent.must_preserve.push(*facet);
                }
            }
        }

        for neg_marker in ["without making it ", "without ", "no ", "avoid "] {
            if let Some(pos) = cl.find(neg_marker) {
                let after = &cl[pos + neg_marker.len()..];
                let term = after
                    .split_whitespace()
                    .take_while(|w| {
                        !matches!(*w, "and" | "or" | "but" | "the" | "a" | "an" | "very")
                    })
                    .take(2)
                    .collect::<Vec<_>>()
                    .join(" ");
                let cleaned = term.trim_matches(|c: char| !c.is_alphanumeric() && c != ' ');
                if cleaned.len() >= 3 && !intent.exclusions.iter().any(|e| e == cleaned) {
                    intent.exclusions.push(cleaned.to_string());
                }
            }
        }
    }

    intent
}

/// Infers facets the creator explicitly asked to preserve from natural language.
pub fn infer_preserved_facets(
    instruction: &str,
    explicit: &[VisualFacetKind],
) -> Vec<VisualFacetKind> {
    parse_structured_creative_intent(instruction, explicit, &[]).must_preserve
}

/// Performs facet-level delta composition for Composed Image Retrieval (CIR):
/// starts from the reference image's multi-vector representation, locks every preserved
/// facet with boosted weight (`1.35x`), and replaces/adds ONLY the facets expressed
/// in the modification instruction.
pub fn compose_multivector_query(
    reference_rep: Option<&MultiVectorVisualRep>,
    instruction_rep: &MultiVectorVisualRep,
    preserved_facets: &[VisualFacetKind],
) -> (MultiVectorVisualRep, Vec<VisualFacetKind>) {
    let Some(ref_rep) = reference_rep else {
        let modified: Vec<VisualFacetKind> =
            instruction_rep.tokens.iter().map(|t| t.facet).collect();
        return (instruction_rep.clone(), modified);
    };

    let preserved_set: HashSet<VisualFacetKind> = preserved_facets.iter().copied().collect();
    let instruction_facets: HashSet<VisualFacetKind> =
        instruction_rep.tokens.iter().map(|t| t.facet).collect();

    let mut composed_tokens: Vec<VisualToken> = Vec::with_capacity(8);
    let mut modified_facets: Vec<VisualFacetKind> = Vec::new();

    // 1. Add all preserved facets from reference image (locked & boosted)
    //    plus untouched reference facets that the instruction did NOT target.
    for ref_tok in &ref_rep.tokens {
        if preserved_set.contains(&ref_tok.facet) {
            let mut locked = ref_tok.clone();
            locked.weight *= 1.35;
            composed_tokens.push(locked);
        } else if !instruction_facets.contains(&ref_tok.facet) {
            // Untouched reference facet retained at moderate weight (0.72) to prevent
            // accidentally destroying unrelated attributes.
            let mut retained = ref_tok.clone();
            retained.weight *= 0.72;
            composed_tokens.push(retained);
        }
    }

    // 2. Inject modified/new facets from the creator's instruction (unless explicitly locked)
    for inst_tok in &instruction_rep.tokens {
        if preserved_set.contains(&inst_tok.facet) {
            continue;
        }
        let mut boosted = inst_tok.clone();
        boosted.weight *= 1.25;
        composed_tokens.push(boosted);
        if !modified_facets.contains(&inst_tok.facet) {
            modified_facets.push(inst_tok.facet);
        }
    }

    (
        MultiVectorVisualRep {
            model_id: MULTIVECTOR_MODEL_ID,
            model_version: MULTIVECTOR_MODEL_VERSION,
            tokens: composed_tokens,
        },
        modified_facets,
    )
}

/// Confidence- and difficulty-aware Adaptive Execution Planner (Section 8).
pub struct AdaptiveExecutionPlanner;

impl AdaptiveExecutionPlanner {
    pub fn plan(
        req: &ComposedRetrievalRequest,
        query_facet_count: usize,
        coarse_candidates: &[WeightedInferenceCandidate],
    ) -> AdaptiveExecutionPlan {
        let is_composed = req.reference_image_id.is_some();
        let top1 = coarse_candidates
            .first()
            .map(|c| c.likeness_pct / 100.0)
            .unwrap_or(0.0);
        let top2 = coarse_candidates
            .get(1)
            .map(|c| c.likeness_pct / 100.0)
            .unwrap_or(0.0);
        let margin = (top1 - top2).max(0.0);

        // Hard latency budget guard -> Fast path
        if req.latency_budget_ms.is_some_and(|ms| ms <= 2) {
            return AdaptiveExecutionPlan {
                tier: ExecutionTier::Fast,
                reason: "Fast path (strict <=2ms latency budget)".to_string(),
                query_facet_count,
                is_composed_retrieval: is_composed,
                coarse_confidence_margin: margin,
                early_stopped: true,
            };
        }

        // Fast path: simple non-composed query with <= 2 facets, no exclusions, and strong coarse confidence
        let word_count = req.instruction.split_whitespace().count();
        if !is_composed
            && req.excluded_terms.is_empty()
            && query_facet_count <= 2
            && word_count <= 5
            && top1 >= 0.72
            && margin >= 0.08
        {
            return AdaptiveExecutionPlan {
                tier: ExecutionTier::Fast,
                reason: format!(
                    "Fast path early-stop (high coarse confidence {:.0}%, margin {:.2}, {} facet(s))",
                    top1 * 100.0,
                    margin,
                    query_facet_count
                ),
                query_facet_count,
                is_composed_retrieval: false,
                coarse_confidence_margin: margin,
                early_stopped: true,
            };
        }

        // Reasoning path: composed retrieval with explicit preserved facets or constraints,
        // or complex multi-facet query (>= 4 facets) with low coarse confidence margin
        if (is_composed && (!req.preserve_facets.is_empty() || !req.excluded_terms.is_empty()))
            || (query_facet_count >= 4 && margin < 0.06)
            || word_count >= 18
        {
            return AdaptiveExecutionPlan {
                tier: ExecutionTier::Reasoning,
                reason: if is_composed {
                    "Reasoning path (composed reference + facet preservation + cross-facet verification)"
                        .to_string()
                } else {
                    format!("Reasoning path ({query_facet_count} facets, low coarse margin {margin:.2})")
                },
                query_facet_count,
                is_composed_retrieval: is_composed,
                coarse_confidence_margin: margin,
                early_stopped: false,
            };
        }

        // Enhanced path: multi-facet or composed query -> Multi-Vector MaxSim + Calibrated RRF
        AdaptiveExecutionPlan {
            tier: ExecutionTier::Enhanced,
            reason: if is_composed {
                "Enhanced path (composed image retrieval + Multi-Vector MaxSim + Calibrated RRF)"
                    .to_string()
            } else {
                format!(
                    "Enhanced path ({query_facet_count} visual facets -> Multi-Vector MaxSim + Calibrated RRF)"
                )
            },
            query_facet_count,
            is_composed_retrieval: is_composed,
            coarse_confidence_margin: margin,
            early_stopped: false,
        }
    }
}

/// ZENITH 2.0 Composed & Adaptive Multi-Vector Retrieval Engine.
pub struct ComposedRetrievalEngine;

impl ComposedRetrievalEngine {
    pub fn retrieve(
        index: &InvertedWeightIndex,
        req: &ComposedRetrievalRequest,
    ) -> Result<ComposedRetrievalResult, FabricError> {
        Self::retrieve_inner(index, None, req)
    }

    pub fn retrieve_accelerated(
        index: &InvertedWeightIndex,
        accel: &CorpusSemanticAccelerator,
        req: &ComposedRetrievalRequest,
    ) -> Result<ComposedRetrievalResult, FabricError> {
        Self::retrieve_inner(index, Some(accel), req)
    }

    fn retrieve_inner(
        index: &InvertedWeightIndex,
        accel: Option<&CorpusSemanticAccelerator>,
        req: &ComposedRetrievalRequest,
    ) -> Result<ComposedRetrievalResult, FabricError> {
        let instruction = req.instruction.trim();
        if instruction.is_empty() && req.reference_image_id.is_none() {
            return Err(FabricError::BadRequest(
                "instruction or reference_image_id must be provided".to_string(),
            ));
        }

        let limit = req.limit.unwrap_or(10).clamp(1, 32);

        // 1. Resolve reference image multi-vector representation (O(1) via accelerator when available)
        let (ref_doc, ref_doc_idx) = match req.reference_image_id.as_deref() {
            Some(ref_id) if !ref_id.trim().is_empty() => {
                if let Some(a) = accel {
                    let idx = a.doc_index(ref_id).ok_or_else(|| {
                        FabricError::NotFound(format!(
                            "reference image '{ref_id}' not found in index"
                        ))
                    })?;
                    (Some(&index.docs[idx]), Some(idx))
                } else {
                    let doc = index
                        .docs
                        .iter()
                        .find(|d| d.image_id == ref_id)
                        .ok_or_else(|| {
                            FabricError::NotFound(format!(
                                "reference image '{ref_id}' not found in index"
                            ))
                        })?;
                    (Some(doc), None)
                }
            }
            _ => (None, None),
        };

        let ref_rep = ref_doc.map(MultiVectorEncoder::encode_doc);
        let inst_rep =
            MultiVectorEncoder::encode_text(instruction, req.style.as_deref(), req.mood.as_deref());
        let structured_intent = parse_structured_creative_intent(
            instruction,
            &req.preserve_facets,
            &req.excluded_terms,
        );
        let preserved_facets = structured_intent.must_preserve.clone();
        let (composed_query_rep, modified_facets) =
            compose_multivector_query(ref_rep.as_ref(), &inst_rep, &preserved_facets);

        // Build coarse retrieval query combining instruction + preserved reference cues
        let coarse_prompt = match ref_doc {
            Some(doc) if !preserved_facets.is_empty() => {
                let ref_cue: String = doc.canonical_description.chars().take(96).collect();
                format!("{instruction} {ref_cue}")
            }
            _ => instruction.to_string(),
        };

        // Adaptive candidate pool depth (Argus-Retriever / VISTA principle)
        let pool_limit = if req.reference_image_id.is_some() {
            (limit * 4).clamp(16, 48)
        } else {
            (limit * 3).clamp(12, 32)
        };
        let coarse_out = index.infer(&WeightedQueryParams {
            prompt: coarse_prompt,
            limit: pool_limit,
            deduplicate: true,
            diversity_lambda: 0.80,
            aspect_ratio: req.aspect_ratio.clone(),
            style: req.style.clone(),
            mood: req.mood.clone(),
            ..Default::default()
        })?;

        // 2. Adaptive Execution Planner selects Fast / Enhanced / Reasoning tier
        let mut plan_req = req.clone();
        plan_req.preserve_facets = preserved_facets.clone();
        plan_req.excluded_terms = structured_intent.exclusions.clone();
        let execution_plan = AdaptiveExecutionPlanner::plan(
            &plan_req,
            composed_query_rep.tokens.len(),
            &coarse_out.results,
        );

        let excluded_lower: Vec<String> = structured_intent
            .exclusions
            .iter()
            .map(|t| t.trim().to_ascii_lowercase())
            .filter(|t| !t.is_empty())
            .collect();

        // Filter out reference image itself, excluded terms, and near-duplicate reference copies
        let ref_global_vec = match (accel, ref_doc_idx, ref_doc) {
            (Some(a), Some(idx), _) => a.embedding_for_idx(idx).cloned(),
            (_, _, Some(doc)) => Some(SemanticEmbedder::embed_doc(doc)),
            _ => None,
        };
        let filtered_candidates: Vec<WeightedInferenceCandidate> = coarse_out
            .results
            .into_iter()
            .filter(|c| req.reference_image_id.as_deref() != Some(c.image_id.as_str()))
            .filter(|c| {
                if structured_intent.exclude_near_duplicates {
                    if let Some(ref rv) = ref_global_vec {
                        let sim = if let Some(cv) =
                            accel.and_then(|a| a.embedding_for_id(&c.image_id))
                        {
                            rv.cosine(cv)
                        } else {
                            let cv =
                                SemanticEmbedder::embed_text(&c.canonical_description, None, None);
                            rv.cosine(&cv)
                        };
                        if sim > 0.90 {
                            return false;
                        }
                    }
                }
                if excluded_lower.is_empty() {
                    return true;
                }
                let hay = format!(
                    "{} {} {}",
                    c.canonical_description,
                    c.original_prompt.as_deref().unwrap_or(""),
                    c.tags_preview.join(" ")
                )
                .to_ascii_lowercase();
                !excluded_lower.iter().any(|ex| hay.contains(ex))
            })
            .collect();

        let total_candidates_evaluated = filtered_candidates.len();

        // Fast path early-stop: return calibrated coarse ranking directly without multi-vector pass
        if execution_plan.tier == ExecutionTier::Fast {
            let items = filtered_candidates
                .into_iter()
                .take(limit)
                .enumerate()
                .map(|(i, cand)| {
                    let norm = (cand.likeness_pct / 100.0).clamp(0.0, 1.0);
                    ComposedRetrievalItem {
                        rank: i + 1,
                        candidate: cand,
                        calibrated_rrf_score: round4(norm),
                        late_interaction_maxsim: 0.0,
                        global_cosine: round4(norm),
                        constraint_preserved: true,
                        grounding_matches: Vec::new(),
                    }
                })
                .collect();
            return Ok(ComposedRetrievalResult {
                execution_plan,
                reference_image_id: req.reference_image_id.clone(),
                preserved_facets,
                modified_facets,
                excluded_terms: req.excluded_terms.clone(),
                total_candidates_evaluated,
                items,
            });
        }

        // 3. Enhanced / Reasoning Path:
        //    Score every candidate with Global Semantic Cosine + Multi-Vector Late-Interaction MaxSim,
        //    then fuse via Calibrated Reciprocal Rank Fusion (RRF, k=20) so incomparable raw scales
        //    never distort ranking.
        let global_query_vec =
            SemanticEmbedder::embed_text(instruction, req.style.as_deref(), req.mood.as_deref());

        struct ScoredCand {
            cand: WeightedInferenceCandidate,
            sparse_rank: usize,
            global_cos: f32,
            maxsim: f32,
            constraint_preserved: bool,
            grounding: Vec<FacetGroundingMatch>,
            doc_mv: MultiVectorVisualRep,
        }

        let scored: Vec<ScoredCand> = filtered_candidates
            .into_iter()
            .enumerate()
            .map(|(sparse_rank, cand)| {
                let doc_text = format!(
                    "{} {} {}",
                    cand.canonical_description,
                    cand.original_prompt.as_deref().unwrap_or(""),
                    cand.tags_preview.join(" ")
                );
                let global_cos =
                    if let Some(cv) = accel.and_then(|a| a.embedding_for_id(&cand.image_id)) {
                        global_query_vec.cosine(cv).max(0.0)
                    } else {
                        let global_vec = SemanticEmbedder::embed_text(&doc_text, None, None);
                        global_query_vec.cosine(&global_vec).max(0.0)
                    };

                let doc_mv = MultiVectorEncoder::encode_text(&doc_text, None, None);
                let li = late_interaction_maxsim(&composed_query_rep, &doc_mv);

                // In Reasoning tier, verify that every preserved facet achieved a grounding match
                let constraint_preserved = if execution_plan.tier == ExecutionTier::Reasoning
                    && !preserved_facets.is_empty()
                {
                    preserved_facets.iter().all(|pf| {
                        li.grounding_matches
                            .iter()
                            .any(|m| m.query_facet == *pf && m.similarity >= 0.15)
                    })
                } else {
                    true
                };

                ScoredCand {
                    cand,
                    sparse_rank,
                    global_cos,
                    maxsim: li.normalized_score,
                    constraint_preserved,
                    grounding: li.grounding_matches,
                    doc_mv,
                }
            })
            .collect();

        // Compute ranks per modality for Calibrated RRF
        let mut by_global: Vec<usize> = (0..scored.len()).collect();
        by_global.sort_by(|&a, &b| scored[b].global_cos.total_cmp(&scored[a].global_cos));
        let mut global_rank_map: HashMap<usize, usize> = HashMap::with_capacity(scored.len());
        for (r, idx) in by_global.into_iter().enumerate() {
            global_rank_map.insert(idx, r);
        }

        let mut by_maxsim: Vec<usize> = (0..scored.len()).collect();
        by_maxsim.sort_by(|&a, &b| scored[b].maxsim.total_cmp(&scored[a].maxsim));
        let mut maxsim_rank_map: HashMap<usize, usize> = HashMap::with_capacity(scored.len());
        for (r, idx) in by_maxsim.into_iter().enumerate() {
            maxsim_rank_map.insert(idx, r);
        }

        // Reciprocal Rank Fusion (k = 20): Multi-Vector MaxSim gets highest weight (1.45)
        // in composed/multi-facet retrieval, Sparse BM25F gets 1.0, Global Cosine gets 0.85.
        const RRF_K: f32 = 20.0;
        // Negative correspondence penalty for explicitly changed facets
        // (e.g. "Preserve the silhouette, not the color" -> penalize keeping reference palette)
        let mut ranked: Vec<(usize, f32)> = scored
            .iter()
            .enumerate()
            .map(|(idx, sc)| {
                let r_sparse = 1.0 / (RRF_K + sc.sparse_rank as f32 + 1.0);
                let r_global = 1.0 / (RRF_K + global_rank_map[&idx] as f32 + 1.0);
                let r_maxsim = 1.0 / (RRF_K + maxsim_rank_map[&idx] as f32 + 1.0);
                let mut rrf = 1.0 * r_sparse + 0.85 * r_global + 1.45 * r_maxsim;
                if sc.constraint_preserved && execution_plan.tier == ExecutionTier::Reasoning {
                    rrf *= 1.12;
                }
                if !structured_intent.must_change.is_empty() {
                    if let Some(ref rr) = ref_rep {
                        for ch_facet in &structured_intent.must_change {
                            if let (Some(rt), Some(dt)) = (
                                rr.tokens.iter().find(|t| t.facet == *ch_facet),
                                sc.doc_mv.tokens.iter().find(|t| t.facet == *ch_facet),
                            ) {
                                if rt.vector.cosine(&dt.vector) > 0.72 {
                                    rrf *= 0.65;
                                }
                            }
                        }
                    }
                }
                (idx, rrf)
            })
            .collect();

        ranked.sort_by(|a, b| {
            b.1.total_cmp(&a.1)
                .then_with(|| scored[a.0].cand.image_id.cmp(&scored[b.0].cand.image_id))
        });

        let max_rrf = ranked.first().map(|(_, s)| *s).unwrap_or(1.0).max(1e-6);
        let items = ranked
            .into_iter()
            .take(limit)
            .enumerate()
            .map(|(rank_idx, (idx, rrf))| {
                let sc = &scored[idx];
                ComposedRetrievalItem {
                    rank: rank_idx + 1,
                    candidate: sc.cand.clone(),
                    calibrated_rrf_score: round4(rrf / max_rrf),
                    late_interaction_maxsim: round4(sc.maxsim),
                    global_cosine: round4(sc.global_cos),
                    constraint_preserved: sc.constraint_preserved,
                    grounding_matches: sc.grounding.clone(),
                }
            })
            .collect();

        Ok(ComposedRetrievalResult {
            execution_plan,
            reference_image_id: req.reference_image_id.clone(),
            preserved_facets,
            modified_facets,
            excluded_terms: req.excluded_terms.clone(),
            total_candidates_evaluated,
            items,
        })
    }
}

fn round4(v: f32) -> f32 {
    (v * 10_000.0).round() / 10_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infers_preserved_facets_and_composes_delta_without_overwriting_locked_facets() {
        let ref_rep = MultiVectorEncoder::encode_text(
            "sunlit classical marble palace, symmetrical wide shot framing, bright morning sunlight",
            None,
            None,
        );
        let instruction = "Keep the framing, make the environment darker, and introduce Gothic cathedral architecture";
        let preserved = infer_preserved_facets(instruction, &[]);
        assert!(preserved.contains(&VisualFacetKind::SpatialLayout));

        let inst_rep = MultiVectorEncoder::encode_text(instruction, None, None);
        let (composed, modified) = compose_multivector_query(Some(&ref_rep), &inst_rep, &preserved);

        // Preserved SpatialLayout token must come from reference image ("symmetrical wide shot")
        let spatial = composed
            .tokens
            .iter()
            .find(|t| t.facet == VisualFacetKind::SpatialLayout)
            .expect("preserved spatial token");
        assert!(spatial.text_evidence.contains("symmetrical"));
        // Modified facets must include Environment ("gothic cathedral") and Lighting ("darker")
        assert!(modified.contains(&VisualFacetKind::Environment));
        assert!(modified.contains(&VisualFacetKind::Lighting));
    }

    #[test]
    fn parses_compound_section_8_human_creative_language() {
        let i1 =
            parse_structured_creative_intent("Preserve the silhouette, not the color.", &[], &[]);
        assert!(i1.must_preserve.contains(&VisualFacetKind::SpatialLayout));
        assert!(i1.must_change.contains(&VisualFacetKind::Palette));

        let i2 =
            parse_structured_creative_intent("Keep everything except the background.", &[], &[]);
        assert!(i2.must_preserve.contains(&VisualFacetKind::Subject));
        assert!(i2.must_preserve.contains(&VisualFacetKind::Lighting));
        assert!(!i2.must_preserve.contains(&VisualFacetKind::Environment));
        assert!(i2.must_change.contains(&VisualFacetKind::Environment));

        let i3 =
            parse_structured_creative_intent("Make it darker without making it gloomy.", &[], &[]);
        assert!(i3.exclusions.contains(&"gloomy".to_string()));

        let i4 = parse_structured_creative_intent(
            "Find something visually related, but not another version of the same image.",
            &[],
            &[],
        );
        assert!(i4.exclude_near_duplicates);
    }
}
