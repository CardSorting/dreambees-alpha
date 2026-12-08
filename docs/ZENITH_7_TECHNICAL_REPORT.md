<!-- [LAYER: UI] -->
# HEAV3NS ACI — ZENITH 7.0 Technical Report

- **Commission**: `ZENITH-007` — Operational Cross-Modal Intelligence & Compositional Discovery
- **Operational Models Running Live on Apple M1 Pro**:
  1. **Shared Image-Text + 5-Region Encoder**: `google/siglip2-base-patch16-224` (`revision: main`, `768`-d L2-normalized, `device: mps` Metal GPU via [`tools/aci_siglip2_sidecar.py`](../tools/aci_siglip2_sidecar.py) on `http://127.0.0.1:8791`)
  2. **Native Apple Vision ANE 5-Region Encoder**: `apple-vision-featureprint-v2` (`768`-d, `device: apple-silicon-ane-metal` via [`tools/aci_apple_vision.swift`](../tools/aci_apple_vision.swift))
  3. **Deterministic RGB Physical Evidence**: `aci-pixel-patch-grid-v3` (`128`-d VISTA `int8` spatially-constrained patches)

---

## 1. Operational Verification (`GET /api/micro/aci/cross-modal-status` & `GET /health`)

- SigLIP 2 MPS Sidecar: `status: "ok"`, `model_id: "google/siglip2-base-patch16-224"`, `device: "mps"`, `load_time_ms: 43,923 ms`.
- Dreambees ACI Status: `apple_vision_regions_operational: true`, **`shared_image_text_operational: true`**, `shared_image_text_endpoint: "http://127.0.0.1:8791"`.

---

## 2. Live Real-Image Indexing & Natural-Language Retrieval Results (Zero Captions Used)

Indexed 6 actual PNG files from disk into `POST /api/micro/aci/cross-modal-index` (global + 5 spatial crops per image = 6 × `768`-d SigLIP 2 embeddings per image on MPS):

| Image ID | Dimensions | Regions Indexed | MPS Latency |
| --- | ---: | ---: | ---: |
| `icon_coral` (cold MPS warmup) | `768` | `5` | `2,213 ms` |
| `samurai_session` | `768` | `5` | `179 ms` |
| `cybernetic_weights` | `768` | `5` | `151 ms` |
| `nova_create_grid` | `768` | `5` | `177 ms` |
| `nova_inspector` | `768` | `5` | `168 ms` |
| `nova_chat` | `768` | `5` | `213 ms` |

### Natural-Language Text-to-Image Retrieval (`POST /api/micro/aci/cross-modal-search`)

| Natural-Language Query | Encode Time | Spatial Target | Top-1 Retrieved | Global Cosine | Region MaxSim (Matched Region) |
| --- | ---: | --- | --- | ---: | --- |
| `"minimalist peach coral letter N logo icon"` | `574 ms` (cold) / **`0 ms`** (warm) | `any` | **`icon_coral`** | `0.1696` (vs `-0.0248` #2) | `0.1454` (`upper_left`) |
| `"anime woman with silver hair and red glasses"` | **`16 ms`** | `any` | **`cybernetic_weights`** | `0.1018` | `0.1243` (`upper_left`) |
| `"cyberpunk samurai warrior with neon glowing lights"` | **`26 ms`** | `any` | `nova_inspector` (#2 `samurai_session`) | `0.1665` / `0.1184` | `0.1539` / `0.1577` (`center_focus`) |
| `"dark sidebar navigation on the left side of a web app"` | **`15 ms`** | **`left`** | `samurai_session` (#2 `nova_create_grid`) | `0.1299` | **`0.1896`** (`lower_left`) |

---

## 3. Session-Isolated Relevance Feedback Reranking Proof

For query `"cyberpunk samurai warrior with neon glowing lights"`:
- **`s_alpha` BEFORE `reject`**: Top-1 = `nova_inspector` (`score = 0.1621`).
- Submitted `POST /api/micro/aci/feedback` (`session_id: "s_alpha"`, `image_id: "nova_inspector"`, `kind: "reject"`).
- **`s_alpha` AFTER `reject`**: Top-1 immediately updated to **`samurai_session`** (`session_feedback_applied = 1`, `feedback_delta = -0.0688` applied to distractors, `-0.25` to rejected image).
- **`s_beta` (isolated session)**: Top-1 remained `nova_inspector` (`session_feedback_applied = 0`, `feedback_delta = 0.0`) — **zero cross-session contamination**.

---

## 4. Verification & Reproducible Commands

```bash
# Terminal 1: Start SigLIP 2 MPS sidecar
uv run --with transformers --with torch --with pillow --with fastapi --with uvicorn --with sentencepiece --with protobuf \
  tools/aci_siglip2_sidecar.py --port 8791

# Terminal 2: Start Dreambees Omega connected to SigLIP 2
ACI_VISION_ENDPOINT=http://127.0.0.1:8791 DREAMBEES_WEIGHT_MAX_SHARDS=64 cargo run --quiet -- serve --shard-only --port 8787

# Rust verification
cargo fmt --all -- --check
cargo clippy --all-targets --no-deps -- -D warnings
cargo test
```

- **Test Result**: `58/58` Rust tests + doc-tests passed (`28` unit + `10` lookup + `11` micro + `9` store), `0` clippy warnings, `0` new Rust crate dependencies.

---

## 5. Honest Remaining Limitations

1. **In-Memory Cross-Modal Index**: `cross_modal_index` is currently held in memory and populated via `POST /api/micro/aci/cross-modal-index`; persisting SigLIP 2 global + 5-region embeddings atomically into a versioned binary cache alongside `GLXW` is the next scaling step for multi-thousand-image collections.
2. **External Public Benchmarks (CIRR / CIRCO / FashionIQ)**: This live proof validated 6 real local PNGs end-to-end on MPS; downloading and evaluating multi-thousand-image public CIRR/CIRCO splits with human relevance judgments remains future work.
