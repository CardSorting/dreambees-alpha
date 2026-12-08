<!-- [LAYER: UI] -->
# HEAV3NS ACI — ZENITH 4.0 Forensic Audit & Implementation Report

- **Commission**: `ZENITH-004` — Learned Visual Intelligence, Spatial Fidelity & Adaptive Retrieval
- **Host Hardware Probed**: `Apple M1 Pro (arm64)` — `ollama`: not installed, `mlx`: not installed, `onnxruntime`: not installed, `torch`: not installed.

---

## 1. Forensic Audit Findings & Fixes Applied

| Forensic Weakness Identified in ZENITH 3.0 | Root Cause | Concrete Fix Implemented in ZENITH 4.0 |
| --- | --- | --- |
| **PNG Decompression Bomb Risk** | `ZlibDecoder::read_to_end` had no upper bound on decompressed bytes or dimensions | Enforced `MAX_PNG_DIMENSION = 4096` and `MAX_PNG_DECOMPRESSED_BYTES = 64 MiB` via `.take(MAX + 1)` in [`pixel_encoder.rs`](../src/domain/ml/pixel_encoder.rs) |
| **Spatial Identity Erasure During Token Merging** | `vista_merge_redundant_tokens` merged any two tokens with `cos >= 0.92` regardless of position | Replaced with **spatially-constrained merging** (`vista_merge_spatial_tokens`, `max_spatial_dist = 0.36`), preserving distant identical regions and expanding merged tokens to their union bounding box |
| **Unmeasured Quantization Error & Incomplete Footprint Claim** | `3.88×` counted only raw `128+4 B` payload, omitting bbox & metadata; `f32` vs `int8` error was unmeasured | Added `audit_int8_quantization` and `total_serialized_bytes()` (`154 B` vs `534 B` = **`3.4675×`** true compression, `0.0007` mean abs error, `100.0%` rank agreement) |
| **Duplicate Multi-Vector Encoding Latency** | `composed_retrieval.rs` re-encoded every candidate via `MultiVectorEncoder::encode_text` a second time inside the `must_change` loop | Reused `doc_mv` inside `ScoredCand`, cutting hard-benchmark mean latency from `5,052 µs` → **`4,093 µs`** (`-19%`) with identical `0.8750 MRR` and `1.0000` constraint preservation |
| **Pretrained Vision Integration & Space Safety** | No runtime bridge or model-space compatibility guard existed for pretrained vision backbones | Added [`vision_backbone.rs`](../src/infrastructure/vision_backbone.rs) (`PretrainedVisionClient`) + `EmbeddingSpaceContract::assert_compatible` + live `GET /api/micro/aci/vision-status` |

---

## 2. Live ZENITH 4.0 Forensic Audit Results (`GET /api/micro/aci/zenith4-eval?k=3`)

| Metric | Measured Value |
| --- | --- |
| `single_vector_global` MRR / nDCG@3 / Hit@1 / Constraint | `0.6250` / `0.6577` / `0.5000` / `0.7500` (`86 µs`) |
| `zenith3_grounded_dynamic` (ZENITH 4.0 optimized) MRR / nDCG@3 / Hit@1 / Constraint | **`0.8750`** / **`0.9077`** / **`0.7500`** / **`1.0000`** (`4,093 µs`, `-19%` vs ZENITH 3.0) |
| `int8` Mean Abs Cosine Error | **`0.0007`** |
| `int8` Max Abs Cosine Error | **`0.0029`** |
| `int8` Top-1 Rank Agreement vs `f32` | **`100.0%`** |
| Raw Vector Payload Compression (`512 B` → `132 B`) | `3.8788×` |
| **True Serialized Compression** (`534 B` → `154 B` incl. bbox + metadata) | **`3.4675×`** |
| Spatial Identity Preserved (distant identical patterns kept separate) | **`true`** |

---

## 3. Pretrained Vision Deployment Path (Honest Hardware & Runtime Accounting)

Because this `Apple M1 Pro` environment has no local `mlx`, `onnxruntime`, `torch`, or `ollama` runtime installed, ZENITH 4.0 intentionally avoids adding a heavy runtime dependency by default and provides two clean, zero-bloat activation paths via [`PretrainedVisionClient`](../src/infrastructure/vision_backbone.rs):
1. **Apple Silicon MLX / SigLIP 2 Sidecar**: Set `ACI_VISION_ENDPOINT=http://127.0.0.1:<port>` to stream real pretrained SigLIP 2 global & patch embeddings verified against `EmbeddingSpaceContract`.
2. **OpenAI Multimodal Vision (`/v1/responses` with `input_image`)**: Set `OPENAI_API_KEY` (or configure in Settings) for pretrained semantic object/scene grounding.
3. **Deterministic Fallback**: Explicitly reports `pretrained_vision_connected: false`, `evidence_origin: "image_pixels"` via `GET /api/micro/aci/vision-status` — never misrepresenting pixel statistics as pretrained semantic recognition.

---

## 4. Verification
- `cargo fmt --all -- --check`: **Passed**
- `cargo clippy --all-targets --no-deps -- -D warnings`: **Passed (0 warnings)**
- `cargo test`: **55/55 passed** (`25` unit + `10` lookup + `11` micro + `9` store + doc-tests)
- Live endpoints verified on `http://127.0.0.1:8787`:
  - `GET /api/micro/aci/zenith4-eval?k=3`
  - `GET /api/micro/aci/vision-status`
