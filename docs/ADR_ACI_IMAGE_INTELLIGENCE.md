<!-- [LAYER: UI] -->
# ADR: GALX ACI Image Intelligence & Semantic Discovery (`src/domain/ml/`)

- **Status:** Accepted & Implemented
- **Initiative:** GALX / Augmented Creative Intelligence (ACI)
- **Architectural Zone:** `DOMAIN` (`src/domain/ml/`, 0% I/O) + `CORE` (`PseudoInferenceEngine`) + `UI` (`src/api.rs`)

---

## 1. Context & Governing Thesis

Traditional ML components (tokenization, 4-layer style/mood classifiers, BM25F/TF-IDF inverted weight index, hybrid composition planner, and creative assistant) previously lived inside `src/domain/lookup/` alongside wire framing (`jsonb.rs`) and URL trace parsers (`mage_trace.rs`).

Under the **GALX ACI Thesis** (*increase what a person can create without making them a full-time operator of their AI tools*), we extracted all Traditional ML and Semantic Discovery intelligence into a dedicated, zero-I/O architectural package (`src/domain/ml/`) and added four missing ACI capabilities:

1. **Automated Visual Understanding with Provenance Separation** (`visual_understanding.rs`)
2. **Reproducible 128-d Multimodal/Semantic Embeddings & Vector Index** (`embeddings.rs`)
3. **ACI Creative Discovery & Image-to-Image Similarity** (`discovery.rs`)
4. **Reproducible 4-Strategy Scientific Retrieval Evaluation** (`evaluation.rs`)

---

## 2. Architecture Breakdown (`src/domain/ml/`)

| Module | Class / Engine | Responsibility |
| --- | --- | --- |
| [`text_processing.rs`](../src/domain/ml/text_processing.rs) | `normalize_prompt`, `tokenize_positional`, `canonicalize_concepts` | Stemming, non-deduplicating positional tokens, visual ontology expansion |
| [`style_classifier.rs`](../src/domain/ml/style_classifier.rs) | `detect_query_styles`, `score_style_tokens`, `finalize_document_styles` | 4-layer Zenith style classification with negation & opposition damping |
| [`mood_classifier.rs`](../src/domain/ml/mood_classifier.rs) | `detect_query_moods`, `score_mood_tokens`, `finalize_document_moods` | 4-layer Zenith mood/vibe classification with polarity damping |
| [`visual_understanding.rs`](../src/domain/ml/visual_understanding.rs) | `VisualUnderstandingExtractor`, `VisualUnderstandingRecord` | Structured subject/environment/lighting/palette/composition + confidence & active-learning flags |
| [`embeddings.rs`](../src/domain/ml/embeddings.rs) | `SemanticEmbedder`, `SemanticVectorIndex` | 128-d L2-normalized dense embeddings, Text-to-Image, Image-to-Image, Rocchio steering |
| [`weight_index.rs`](../src/domain/ml/weight_index.rs) | `InvertedWeightIndex`, `WeightIndexBuilder` | Zero-allocation BM25F + TF-IDF Cosine + Concept IDF + Dedup + MMR (`GLXW` v9) |
| [`discovery.rs`](../src/domain/ml/discovery.rs) | `AciDiscoveryEngine`, `AciDiscoveryQuery` | `More/Less like this`, `Exclude`, `Preserve composition`, Image-to-Image similarity |
| [`hybrid_model.rs`](../src/domain/ml/hybrid_model.rs) | `SunburstPricing`, `CompositionLayers`, `build_composition_plan` | `gpt-image-2.6-sunburst` pricing & prefix-cached composition planning |
| [`creative_assistant.rs`](../src/domain/ml/creative_assistant.rs) | `mine_shard_creative_knowledge`, `evaluate_luna_escalation` | Shard knowledge mining, turn intent, and `gpt-6-luna` escalation gate |
| [`evaluation.rs`](../src/domain/ml/evaluation.rs) | `AciRetrievalEvaluator` | 4-strategy scientific benchmark (`KeywordOnly`, `EmbeddingOnly`, `Hybrid`, `HybridWithRerank`) |

---

## 3. Decisions & Rejected Alternatives

- **Selected: Dedicated `src/domain/ml/` package with re-exports in `src/domain/lookup/mod.rs`.**
  - *Why:* Clean architectural separation of ML intelligence from storage/wire framing while preserving 100% backward compatibility for existing callers and tests.
- **Selected: Zero-dependency deterministic 128-d L2-normalized Count-Sketch Semantic Embeddings (`aci-multimodal-semantic-v1`) + Hybrid BM25F/Concept/Style/Mood fusion.**
  - *Why:* Sub-millisecond CPU inference, zero GPU/external vector-DB operational bloat, 100% reproducible embedding provenance, and immediate support for Text-to-Image, Image-to-Image, and Rocchio steering (`More/Less like this`).
  - *Rejected:* Introducing a distributed vector database (Pinecone/Qdrant/Milvus) or mandatory PyTorch/ONNX runtime for single-tenant local shards. External CLIP/SigLIP dense vectors can be plugged in later via the same `EmbeddingProvenance` contract.
- **Selected: Bounded-drift Rocchio steering (`alpha = 0.68`, `beta = 0.42`, `gamma = 0.35`) with explicit `DiscoveryRefinementTrace`.**
  - *Why:* Guarantees `"More like this"` / `"Less like this"` refinements never hijack the creator's original query and remain transparent and reversible.

---

## 4. Known Limitations & Honest Technical Debt

1. **Pixel-Level Vision Backbone:** `VisualUnderstandingExtractor` and `SemanticEmbedder` currently operate on shard descriptions, prompts, tags, and verified metadata rather than decoding raw image pixels through a local ONNX CLIP/SigLIP vision encoder. Integrating an optional local ONNX/OpenCLIP vision encoder during batch ingestion is the natural next step for images that lack rich captions.
2. **In-Memory Dense Vector Scan Scaling:** For corpora `> 2,500` assets, `AciDiscoveryEngine::find_similar_images` uses a two-stage inverted-index candidate pool before 128-d cosine reranking; for multi-million-asset corpora, a persistent HNSW index would be warranted.
3. **Human Creative Evaluation:** Automated metrics (`P@K`, `R@K`, `MRR`, `nDCG@K`, `DuplicateRate`) validate retrieval mechanics, but creator-in-the-loop qualitative sessions remain essential to measure true creative leverage.
