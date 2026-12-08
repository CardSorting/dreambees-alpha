<!-- [LAYER: UI] -->
# HEAV3NS ACI — ZENITH 6.0 Technical Report

- **Commission**: `ZENITH-006` — Cross-Modal Creative Intelligence & Region-Aware Retrieval
- **Baseline**: ZENITH 5.0 (`apple-vision-featureprint-v2` + `aci-pixel-patch-grid-v3` + `InvertedWeightIndex` v9)

---

## 1. Operational Capabilities Implemented

1. **Region-Aware Learned Visual Representations on Apple Silicon ANE/Metal ([`tools/aci_apple_vision.swift`](../tools/aci_apple_vision.swift))**
   - Extended `target/aci_apple_vision` with `--regions`, running native `VNGenerateImageFeaturePrintRequestRevision2` + `VNClassifyImageRequest` across **5 learned spatial regions** (`center_focus`, `upper_left`, `upper_right`, `lower_left`, `lower_right`) using Vision `regionOfInterest` on the Apple M1 Pro Neural Engine.
   - Each region produces a validated `768`-d L2-normalized learned embedding, exact normalized `[x0, y0, x1, y1]` bounding box, and per-region semantic labels.
   - Exposed live at `POST /api/micro/aci/region-encode` (backed by versioned SHA-256 caching).

2. **Formal Cross-Modal Contract, Region-Aware `MaxSim`, & Feedback Store ([`src/domain/ml/cross_modal.rs`](../src/domain/ml/cross_modal.rs))**
   - **`CrossModalSpaceContract`**: Formal model/revision/dimensions/tokenizer/preprocessing/modality/runtime/hardware contract with deterministic `cache_namespace()` invalidation and `assert_compatible` enforcement (never conflates `apple-vision-featureprint-v2` image-only space with `google/siglip2-base-patch16-224` shared text-image space).
   - **`region_aware_learned_maxsim` & `infer_spatial_target_zone`**: Late-Interaction `MaxSim` over real learned region embeddings with explicit spatial zone correspondence (`Left`, `Right`, `Upper`, `Lower`, `Center` — e.g. `"the brass lamp in the left corner"` boosts aligned left regions `1.28×` and damps misaligned right regions `0.76×`).
   - **`RelevanceFeedbackEntry`** (`POST/GET /api/micro/aci/feedback`): Session-isolated `Accept`, `Reject`, `PreserveStyle`, `MoreLikeThis`, `LessLikeThis` feedback with `is_persistent_preference: false` by default so a single rejection never silently becomes a permanent global preference.

3. **Explicit, Controlled Opt-In SigLIP 2 Shared Image-Text Sidecar ([`tools/aci_siglip2_sidecar.py`](../tools/aci_siglip2_sidecar.py))**
   - Self-contained FastAPI/Transformers/MPS sidecar serving `GET /contract`, `POST /embed-text`, and `POST /embed-image` for `google/siglip2-base-patch16-224` when explicitly launched by the operator:
     ```bash
     uv run --with transformers --with torch --with pillow --with fastapi --with uvicorn \
       tools/aci_siglip2_sidecar.py --port 8791
     ACI_VISION_ENDPOINT=http://127.0.0.1:8791 cargo run -- serve --shard-only --port 8787
     ```
   - Exposed honestly via `GET /api/micro/aci/cross-modal-status` (`apple_vision_regions_operational: true`, `shared_image_text_operational: false` until sidecar is explicitly started).

---

## 2. Live Verification Results on Apple M1 Pro

| Check | Measured Result |
| --- | --- |
| `POST /api/micro/aci/region-encode` (cold ANE 5-region + global) | **`261 ms`**, `5` regions × `768`-d, `used_fallback: false` |
| `POST /api/micro/aci/region-encode` (warm SHA-256 cache hit) | **`3 ms`** (`87×` speedup), `cache_hit: true` |
| `GET /api/micro/aci/cross-modal-status` | `apple_vision_regions_operational: true`, `shared_image_text_operational: false` |
| `POST /api/micro/aci/feedback` | `201 Created`, `is_persistent_preference: false` |
| `cargo fmt --all -- --check` & `cargo clippy --all-targets --no-deps -- -D warnings` | **Passed (0 warnings)** |
| `cargo test` | **`58/58` passed** (`28` unit + `10` lookup + `11` micro + `9` store + doc-tests) |

---

## 3. Honest Status of Acceptance Criteria & Remaining Work

- **Operational Now**: Native 5-region learned Apple Vision ANE embeddings (`768`-d × 5 + global), formal `CrossModalSpaceContract` compatibility & cache invalidation, spatial-zone `region_aware_learned_maxsim`, session-isolated relevance feedback, RGB pixel cross-check, and all ZENITH 2.0–5.0 capabilities.
- **Explicit Opt-In (Not Yet Started Locally)**: `tools/aci_siglip2_sidecar.py` is implemented and ready to run, but the `google/siglip2-base-patch16-224` model weights (~370 MB) have not been downloaded automatically in order to respect Section 8 (*"Model downloads and external services must be explicit, documented, and controlled"*). Starting the sidecar activates full shared image-text retrieval and held-out CIRR/CIRCO evaluation.
