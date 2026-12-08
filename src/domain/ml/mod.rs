// [LAYER: DOMAIN]
//! GALX Augmented Creative Intelligence (ACI) — Traditional ML & Semantic Discovery Package.
//!
//! Pure 0% I/O architectural zone cleanly separated from wire framing and storage types:
//! - `text_processing`: Prompt normalization, positional tokenization, stemming, visual ontology.
//! - `style_classifier`: 4-layer Zenith style classifier with negation & opposition guards.
//! - `mood_classifier`: 4-layer Zenith mood/vibe classifier with polarity damping.
//! - `visual_understanding`: Structured `VisualUnderstandingExtractor` with confidence & provenance separation.
//! - `embeddings`: 128-d L2-normalized `SemanticEmbedder` & `SemanticVectorIndex` (text-to-image & image-to-image).
//! - `weight_index`: Zero-allocation BM25F + TF-IDF Cosine + Concept IDF + MMR inverted weight index.
//! - `discovery`: `AciDiscoveryEngine` (`More/Less like this`, exclusions, Image-to-Image similarity).
//! - `hybrid_model`: `gpt-image-2.6-sunburst` pricing kernel, composition layers, prefix-cache planner.
//! - `creative_assistant`: Shard-trained knowledge miner, turn intent classifier, `gpt-6-luna` escalation gate.
//! - `evaluation`: `AciRetrievalEvaluator` 4-strategy scientific benchmark (`P@K`, `R@K`, `MRR`, `nDCG@K`).

pub mod composed_retrieval;
pub mod creative_assistant;
pub mod cross_modal;
pub mod discovery;
pub mod embeddings;
pub mod evaluation;
pub mod hybrid_model;
pub mod mood_classifier;
pub mod multi_vector;
pub mod pixel_encoder;
pub mod style_classifier;
pub mod text_processing;
pub mod visual_understanding;
pub mod weight_index;

pub use composed_retrieval::*;
pub use creative_assistant::*;
pub use cross_modal::*;
pub use discovery::*;
pub use embeddings::*;
pub use evaluation::*;
pub use hybrid_model::*;
pub use mood_classifier::*;
pub use multi_vector::*;
pub use pixel_encoder::*;
pub use style_classifier::*;
pub use text_processing::*;
pub use visual_understanding::*;
pub use weight_index::*;
