<!-- [LAYER: UI] -->
# HEAV3NS ACI — ZENITH 5.0 Technical Report

- **Commission**: `ZENITH-005` — Native Visual Intelligence & Learned Creative Retrieval
- **Hardware**: `Apple M1 Pro (arm64)` — Apple Neural Engine / Metal (`macOS 26.0`, `Swift 6.3`)
- **Status**: **Operational Pretrained Visual Intelligence (`pretrained_vision_connected: true`)** with zero external downloads and zero new Rust crate dependencies.

---

## 1. Operational Pretrained Visual Backbone

Instead of pulling in gigabytes of Python/PyTorch/ONNX runtimes on this `Apple M1 Pro`, ZENITH 5.0 compiles a lightweight native Apple Silicon helper ([`tools/aci_apple_vision.swift`](../tools/aci_apple_vision.swift) → `target/aci_apple_vision`) powered directly by macOS **`Vision.framework`** on the Apple Neural Engine / Metal GPU:

- **Model**: `apple-vision-featureprint-v2` (`VNGenerateImageFeaturePrintRequestRevision2`) + `VNClassifyImageRequest`
- **Embedding**: `768`-dimensional `f32` L2-normalized learned visual representation
- **Preprocessing Version**: `vn-image-handler-srgb-v1`
- **Execution Device**: `apple-silicon-ane-metal`
- **Complementary Hybrid Signal**: Retained [`PixelVisualEncoder`](../src/domain/ml/pixel_encoder.rs) (`aci-pixel-patch-grid-v3`) to cross-check physical RGB luminance/warmth/symmetry/edges against captions & model outputs.

---

## 2. Hardened Model Execution Contract ([`src/infrastructure/vision_backbone.rs`](../src/infrastructure/vision_backbone.rs))

- **Bounded Payloads**: Rejects empty or `> 16 MiB` image payloads before invocation.
- **Explicit Timeout**: `15s` subprocess timeout via `tokio::time::timeout`.
- **Numerical & Schema Validation**: `validate_pretrained_embedding` rejects dimension mismatches, `NaN`, `Infinity`, and zero-norm vectors (covered by unit test `numerical_validator_rejects_nan_inf_zero_norm_and_dim_mismatch`).
- **Embedding-Space Compatibility**: `pretrained_cosine` enforces `EmbeddingSpaceContract::assert_compatible` before computing similarity so incompatible models can never be silently mixed.
- **Versioned SHA-256 Cache**: Bounded (`max 256` entries) in-memory cache keyed by `model_id + preprocessing_version + SHA-256(image_bytes)`.
- **Explicit Fallback Reporting**: `POST /api/micro/aci/vision-encode` always returns `used_fallback: bool` and `fallback_reason: Option<String>` — never silently substituting handcrafted pixel features when pretrained inference fails.

---

## 3. Live Real-Image Evaluation on Apple M1 Pro (`POST /api/micro/aci/vision-encode`)

Evaluated on actual PNG images on disk (`nova_01_create_grid.png`, `nova_04_library_view.png`, `frontend/public/apple-touch-icon.png`):

| Measurement | Actual Live Result |
| --- | --- |
| `GET /api/micro/aci/vision-status` | `pretrained_vision_connected: true`, `evidence_origin: "pretrained_vision_encoder"`, `dimensions: 768` |
| Cold-start ANE/Metal encode (`nova_01_create_grid.png`) | **`140 ms`**, `cache_hit: false`, `used_fallback: false` |
| Warm versioned cache hit (`nova_01_create_grid.png`) | **`3 ms`** (`46.7×` speedup), `cache_hit: true` |
| Pretrained semantic labels (`nova_01_create_grid.png`) | `document (0.877)`, `screenshot (0.877)`, `people (0.210)`, `adult (0.210)` |
| Pretrained 768-d `cos(grid, library)` (two dark studio UI views) | **`0.9115`** |
| Pretrained 768-d `cos(grid, apple-touch-icon)` (UI vs coral icon) | **`0.1837`** (`+0.7278` semantic separation) |
| Complementary RGB pixel cross-check on dark grid w/ `"bright sunny pastel meadow"` | `aligned: false` (`luminance 0.18`) — adversarial caption caught! |

---

## 4. Verification & Reproducible Commands

```bash
swiftc -O tools/aci_apple_vision.swift -o target/aci_apple_vision
cargo fmt --all -- --check
cargo clippy --all-targets --no-deps -- -D warnings
cargo test
curl -s 'http://127.0.0.1:8787/api/micro/aci/vision-status'
```

- **Test Result**: `56/56` Rust tests + doc-tests passed (`26` unit + `10` lookup + `11` micro + `9` store), `0` clippy warnings, `0` new crate dependencies.

---

## 5. Honest Remaining Limitations

1. **Image-Only vs Shared Text-Image Space**: Apple's `VNGenerateImageFeaturePrintRequestRevision2` excels at **image-to-image visual similarity** (`768`-d learned visual space) and **closed-vocabulary semantic classification** (`VNClassifyImageRequest`), but does not expose a native text encoder in the same 768-d space. Open-vocabulary text-to-image learned embeddings (e.g., SigLIP 2 / OpenCLIP) remain cleanly pluggable via `ACI_VISION_ENDPOINT`.
2. **macOS-Specific Binary**: `target/aci_apple_vision` runs natively on macOS/Apple Silicon; Linux deployments cleanly fall back to `ACI_VISION_ENDPOINT`, `OPENAI_API_KEY` Vision, or `PixelVisualEncoder` with explicit `used_fallback` status.
