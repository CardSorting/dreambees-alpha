<!-- [LAYER: UI] -->
# HEAV3NS ACI — ZENITH 3.0 Technical Report

- **Commission**: `ZENITH-003` — Grounded Multimodal Creative Intelligence
- **Core Objective**: Bridge the gap between caption-only semantics and real RGB pixel evidence, compress multi-vector tokens (`VISTA int8`), handle compound human creative language, and break the saturated ZENITH 2.0 benchmark ceiling.

---

## 1. Forensic Findings on ZENITH 2.0 Baseline

1. **Saturated Benchmark Ceiling**: ZENITH 2.0's 4-query ablation fixture yielded `MRR = 1.0000` and `CIR@1 = 1.0000` across all three strategies — unable to differentiate ranking quality on hard negatives.
2. **Caption-Only Blind Spot**: Without pixel-level inspection, adversarial or misleading captions (`"bright sunny pastel meadow"` on a dark midnight image) fooled every caption-based retriever.
3. **Compound Creative Language Limitations**: Simple clause-preservation failed on invert-preserve (`"Keep everything except the background"`), negative correspondence (`"Preserve the silhouette, not the color"`), and near-duplicate novelty (`"not another version of the same image"`).
4. **RRF Naming Precision**: Reciprocal Rank Fusion is rank fusion, not probabilistic score calibration; renamed and documented accurately.

---

## 2. ZENITH 3.0 Capabilities Implemented (Zero New Crates)

1. **Pixel-Native Visual Encoder & Pure-Rust PNG Decoder ([`src/domain/ml/pixel_encoder.rs`](../src/domain/ml/pixel_encoder.rs))**
   - `RgbImageFrame::from_png_bytes`: Pure-Rust 8-bit PNG decoder reusing workspace `flate2` (RGB, RGBA, Grayscale + all 5 PNG scanline filters).
   - `PixelVisualEncoder` (implementing pluggable `VisionBackbone` trait for future SigLIP 2 / Qwen3-VL / MLX workers): extracts a **4×4 spatial patch grid (16 localized tokens)** with exact normalized bounding boxes `[x0, y0, x1, y1]`, luminance, RMS contrast, warmth, saturation, 8-bin hue distribution, Sobel edge density, horizontal symmetry, and center-to-border salience with explicit `EvidenceOrigin::ImagePixels`.
   - **`QuantizedVisualToken` (VISTA-inspired `int8` quantization)**: Compresses 128-d `f32` tokens (`512 B`) to `[i8; 128] + f32` (`132 B` — **`3.88×` reduction**) with integer-accumulated cosine similarity and `vista_merge_redundant_tokens` (`cos >= 0.92`).
   - **`verify_pixel_caption_alignment`**: Catches adversarial/misleading captions contradicting actual RGB pixel measurements.
   - Exposed live at `POST /api/micro/aci/pixel-analyze`.

2. **Compound Human Creative Intent & Adaptive Depth ([`src/domain/ml/composed_retrieval.rs`](../src/domain/ml/composed_retrieval.rs))**
   - `parse_structured_creative_intent`: Handles invert-preserve (`"Keep everything except the background"`), negative correspondence (`"Preserve the silhouette, not the color"` → `0.65x` penalty if candidate keeps reference palette), inline exclusions (`"Make it darker without making it gloomy"`), and near-duplicate suppression (`"not another version of the same image"` → filters `cos > 0.90` copies of reference).
   - Adaptive candidate pool depth (`12–32` standard, `16–48` composed) instead of always scoring 96 candidates.

3. **Non-Saturated Hard-Negative & Pixel-Grounded Benchmark ([`src/domain/ml/evaluation.rs`](../src/domain/ml/evaluation.rs))**
   - Exposed live at `GET /api/micro/aci/zenith3-eval?k=3` (while preserving the earlier 2 benchmarks as regression fixtures).

---

## 3. Live Non-Saturated ZENITH 3.0 Benchmark Results (`GET /api/micro/aci/zenith3-eval?k=3`)

Measured live on `http://127.0.0.1:8787/api/micro/aci/zenith3-eval?k=3`:

| Strategy | MRR | nDCG@3 | Hard-Neg Hit@1 | Constraint Preservation | Adversarial Pixel Acc | Mean Latency |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `single_vector_global` | `0.6250` | `0.6577` | `0.5000` | `0.7500` | `0.3333` | `86 µs` |
| `zenith3_grounded_dynamic` | **`0.8750`** (`+0.25`) | **`0.9077`** (`+0.25`) | **`0.7500`** (`+0.25`) | **`1.0000`** (`+0.25`) | **`1.0000`** (`+0.67`) | `5,052 µs` |

- **VISTA Compression**: `512 B/token (f32)` → `132 B/token (int8)` (**`3.8788×`** compression ratio).
- **Live Real-PNG Verification** (`POST /api/micro/aci/pixel-analyze` on `frontend/public/apple-touch-icon.png`, `180×180`): decoded `16` patches → `15` VISTA-merged `int8` tokens, measured `mean_luminance = 0.5995`, `warmth_score = +0.2934`, `center_to_border_salience = 1.5981`, `horizontal_symmetry = 0.6001`, `origin = "image_pixels"`.

---

## 4. Verification & Reproducible Commands

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --no-deps -- -D warnings
cargo test
curl -s 'http://127.0.0.1:8787/api/micro/aci/zenith3-eval?k=3'
```

- **Test Result**: `54/54` Rust tests passed (`24` unit + `10` lookup + `11` micro + `9` store), `0` clippy warnings, `0` new crate dependencies added.

---

## 5. Honest Remaining Limitations & Next Ceiling

1. **Pretrained Semantic Vision Encoder**: `PixelVisualEncoder` measures genuine low-level RGB physics (luminance, warmth, saturation, Sobel edges, symmetry, spatial salience) and exposes the `VisionBackbone` trait, but cannot recognize high-level semantic objects (e.g., *"golden retriever"* vs *"wolf"*) from uncaptioned pixels alone without an external pretrained SigLIP 2 / OpenCLIP / Qwen3-VL MLX/ONNX backbone.
2. **Hard-Negative Headroom (`0.8750` MRR)**: The non-saturated benchmark intentionally leaves measurable headroom (`0.75` Hard-Neg Hit@1) on synonym-heavy architectural novelty (`"temple"` → `"abbey cloister"`) — a genuine target for a future pretrained SigLIP 2 backbone.
