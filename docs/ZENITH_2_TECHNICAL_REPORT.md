<!-- [LAYER: UI] -->
# HEAV3NS ACI — ZENITH 2.0 Technical Report

- **Commission**: `ZENITH-002` — Frontier Multimodal Creative Intelligence
- **Architectural Principle**: Smallest architecture delivering the strongest demonstrated capability; spend compute where the creative problem requires it.

---

## 1. Forensic Baseline Classification

| Component | Classification | Notes |
| --- | --- | --- |
| `D1Ledger`, `R2ObjectStore`, `InvertedWeightIndex` (`GLXW` v9), `MicroRuntimeBridge`, Axum API, React SPA | **Production implementation** | Disk-backed WAL/snapshot, atomic session persistence, sub-millisecond shard retrieval |
| `text_processing`, `style_classifier`, `mood_classifier`, `visual_understanding`, `creative_assistant`, `hybrid_model` | **Deterministic algorithm** | Zero-I/O domain zone, 4-layer style/mood classifiers, escalation gate, pricing kernel |
| `embeddings.rs` (128-d single-vector signed projection) | **Approximation** | Fast (`57-81 µs`), but single-vector compression causes facet interference in composed queries |
| `SunburstClient` (`gpt-image-2.6-sunburst`), `LunaClient` (`gpt-6-luna` `/v1/responses`) | **Model-backed (optional)** | Invoked selectively when API key is configured; zero-crash local ML fallback otherwise |
| `multi_vector.rs`, `composed_retrieval.rs`, `evaluation.rs` (ZENITH 2.0) | **Implemented in ZENITH 2.0** | Disentangled 7-facet `MaxSim`, facet-level CIR, Adaptive Execution Planner, calibrated RRF, untrusted metadata sanitizer |

---

## 2. Three Central ZENITH 2.0 Pillars Implemented

1. **Multi-Vector Visual Intelligence (`src/domain/ml/multi_vector.rs`)**
   - Decomposes images & queries into up to 7 disentangled semantic/spatial tokens (`Subject`, `Foreground`, `Environment`, `SpatialLayout`, `Lighting`, `Style`, `Palette`) with coarse spatial zones (`Center`, `Foreground`, `Background`, `FullFrame`, `Upper`, `Lower`).
   - Computes ColBERT/ColPali-inspired Late-Interaction **`MaxSim`** (`sum_i w_i * max_j cos(q_i, d_j) * facet_affinity`) returning traceable per-facet grounding explanations (`FacetGroundingMatch`).
   - Hardens Section 13 security via `sanitize_untrusted_metadata`, wired into [`src/infrastructure/luna_client.rs`](../src/infrastructure/luna_client.rs) to strip prompt-injection lines from imported captions before LLM consumption.

2. **Composed Image Retrieval — CIR (`src/domain/ml/composed_retrieval.rs`)**
   - `ComposedRetrievalEngine::retrieve` (`POST /api/micro/aci/compose-retrieve`) combines `reference_image_id + instruction + preserve_facets + excluded_terms`.
   - Clause-scoped `infer_preserved_facets` parses `"Keep the framing, make the environment darker, and introduce Gothic architecture"` so `SpatialLayout` is locked (`1.35x`) while `Environment` and `Lighting` are surgically updated (`1.25x`) without destroying unrelated reference attributes (`0.72x`).
   - Uses **Calibrated Reciprocal Rank Fusion (`RRF`, `k=20`)** across Sparse BM25F (`1.0`), Global Semantic Cosine (`0.85`), and Late-Interaction `MaxSim` (`1.45`) instead of summing incomparable raw scores.

3. **Adaptive Execution Planner (`AdaptiveExecutionPlanner`)**
   - Routes requests across 3 tiers:
     - **`Fast`**: Simple, high-confidence, low-facet queries (or `latency_budget_ms <= 2`) early-stop after coarse retrieval.
     - **`Enhanced`**: Multi-facet or composed queries run Multi-Vector `MaxSim` + Calibrated RRF.
     - **`Reasoning`**: Composed queries with explicit preserved facets/constraints or low-margin multi-facet queries add cross-facet constraint verification (`constraint_preserved`).

---

## 3. Reproducible Ablation Results (`GET /api/micro/aci/ablation?k=3`)

Measured live on `http://127.0.0.1:8787/api/micro/aci/ablation?k=3` (9-asset CIR & spatial benchmark, 4 queries):

| Strategy | MRR | nDCG@3 | Composed Hit@1 | Constraint Preservation | Mean Latency |
| --- | ---: | ---: | ---: | ---: | ---: |
| `single_vector_global` | `1.0000` | `1.0000` | `1.0000` | `0.7500` | `81 µs` |
| `multi_vector_late_interaction` | `1.0000` | `1.0000` | `1.0000` | `0.7500` | `396 µs` |
| `zenith2_adaptive_composed` | `1.0000` | `1.0000` | `1.0000` | **`1.0000`** | `2,412 µs` |

- **Key Finding**: `zenith2_adaptive_composed` achieves **`100%` negative-constraint preservation** (`+25%` over both `single_vector_global` and raw `multi_vector_late_interaction`) and provides per-facet grounding explanations at `2.41 ms` mean latency on CPU with zero external dependencies.

---

## 4. Verification & Reproducible Commands

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --no-deps -- -D warnings
cargo test
curl -s 'http://127.0.0.1:8787/api/micro/aci/ablation?k=3'
curl -s 'http://127.0.0.1:8787/api/micro/aci/eval?k=3'
```

- **Test Result**: `51/51` Rust tests passed (`21` unit + `10` lookup + `11` micro + `9` store), `0` clippy warnings.

---

## 5. Honest Limitations & Next Research Frontier

1. **Pixel-Native Vision Backbone (SigLIP 2 / Qwen3-VL / MLX)**: Current multi-vector tokens are extracted from rich shard metadata, prompts, and captions rather than raw RGB pixel patches. Plugging an optional local Apple Silicon MLX / ONNX SigLIP 2 patch encoder or selective Qwen3-VL candidate verifier into `MultiVectorVisualRep` is the next frontier for uncaptioned raw imagery.
2. **Real-World CIR Benchmarks (CIRR / CIRCO / FashionIQ)**: The built-in 9-asset ablation fixture validates correctness and regression invariants; large-scale held-out CIRR/CIRCO evaluation with human relevance judgments remains future work once pixel encoders are attached.
3. **Persistent Multi-Vector Storage**: Computing multi-vector tokens on demand over the coarse candidate pool (`<= 96` docs) keeps memory low and latency ~2.4 ms; persisting quantized patch tokens in `GLXW` v10 is only needed if corpus scale exceeds 100k+ unindexed shards.
