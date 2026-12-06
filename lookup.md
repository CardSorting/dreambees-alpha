<!-- [LAYER: UI] -->
EGG, commissioning **HEAV3NS-CODE**. This is the actual engineering brief: reverse the existing media corpus, recover its traces, and make it searchable through GALX's pseudo-inference interface. Not a new image-generation pipeline. 😂

# COMMISSION: DREAMBEES MEDIA TRACE RECOVERY & PSEUDO-INFERENCE INDEX

**Assigned to:** HEAV3NS-CODE\
**Project:** Dreambees × GALX\
**Priority:** High\
**Mission:** Recover the existing image corpus from Mage.space media storage, reconstruct its searchable visual metadata, and integrate it with GALX's database lookup system.

## 1. Objective

We are reverse-engineering an image lookup system.

Existing projects contain media references and image IDs. The corresponding image files exist in an externally hosted Mage.space media bucket. We want to recover those assets, correlate their identifiers and provenance, and generate structured visual metadata that allows users to retrieve existing images using natural-language, prompt-like descriptions.

The pseudo-inference engine will use GALX database lookup and a traditional similarity kernel. It does not need to generate new images or invoke a generative inference pipeline.

**Seed asset:**

[https://cdn3.mage.space/creations/Xp8hv8eRdGcjrs1hR7L5GKqULyj1/image/95ce15e9d598d3a180c23d31a9bcbf99.jpg](https://cdn3.mage.space/creations/Xp8hv8eRdGcjrs1hR7L5GKqULyj1/image/95ce15e9d598d3a180c23d31a9bcbf99.jpg)

Creation ID: `Xp8hv8eRdGcjrs1hR7L5GKqULyj1`

Image ID: `95ce15e9d598d3a180c23d31a9bcbf99`

Use this asset as the first test case and trace it through the available systems.

## 2. Reconnaissance: Recover the media traces

Inspect the existing GALX and Dreambees-related code, database structures, configuration, asset references, and available project data.

Determine:

- How image IDs are represented across existing projects.
- How Mage.space media URLs are constructed.
- Whether existing databases or exports contain image references, creation IDs, prompt records, or related metadata.
- What authorized access exists to enumerate or retrieve the underlying media objects.
- Whether bucket objects can be correlated with existing project records.
- Which metadata can be recovered directly and which must be reconstructed.

Investigate the supplied image URL and establish a reproducible method for resolving its asset identity.

Do not assume the URL exposes a bucket listing endpoint. Discover the actual available inventory and access mechanisms from existing project evidence and authorized configuration.

Preserve original identifiers, paths, and provenance. Do not overwrite or discard original records.

## 3. Build the asset inventory

Develop a reproducible extraction and inventory process.

For each recoverable image, capture as much of the following as available:

- Stable image ID.
- Original URL and object path.
- Creation ID.
- Source project and associated record IDs.
- File format, dimensions, file size.
- Content hash.
- Perceptual hash or equivalent visual fingerprint.
- Existing prompt or generation metadata, if present.
- Extraction status and provenance.

Support deduplication without losing the relationship between duplicate references and their original source records.

The inventory must be resumable and safe to rerun. Record failures rather than silently skipping assets.

## 4. Construct visual prompt metadata

Build a metadata extraction pipeline that describes existing images in the visual language users naturally use to search for them.

Each image should receive a canonical visual description and structured attributes.

Recommended dimensions:

- Subject and subject count.
- Appearance and distinguishing features.
- Clothing, objects, accessories.
- Environment and background.
- Composition and framing.
- Camera viewpoint and perspective.
- Color palette.
- Lighting and visual effects.
- Artistic style and medium.
- Mood and atmosphere.
- Distinctive visual details.

Generate multiple prompt aliases and descriptive variations for each asset.

Example seed description:

"Anime-style cybernetic woman with silver-white hair, red eyes, red tinted round glasses, mechanical facial implants and glossy black futuristic armor with red accents. Three-quarter upper-body portrait, dramatic lighting, highly detailed sci-fi digital illustration."

Example retrieval aliases:

- Silver-haired cybernetic girl with red glasses.
- Anime android woman in black armor.
- Cyberpunk female cyborg portrait.
- White-haired futuristic robot girl.
- Red-eyed anime character with mechanical facial implants.

The descriptions must be grounded in the actual image. Do not invent visual attributes or treat uncertain observations as confirmed facts.

Preserve the original prompt separately from reconstructed descriptions.

## 5. GALX pseudo-inference integration

Inspect GALX's existing architecture and conventions before designing the integration.

The intended retrieval flow:

`User prompt → prompt normalization → visual trace matching → similarity scoring → ranked asset IDs → original image retrieval`

The metadata should support matching across synonyms and different descriptions of the same visual concept.

For example:

"white-haired android with red glasses"

should be able to retrieve an image described in its canonical metadata as:

"silver-haired cybernetic woman with red tinted eyewear."

Investigate the existing GALX database lookup capabilities and reuse its established abstractions wherever possible.

Do not introduce an unnecessary external inference service, image-generation dependency, or separate infrastructure stack.

The objective is to make the existing corpus discoverable through a prompt-shaped interface.

## 6. Data model and provenance

Propose and implement a structured, versionable representation for:

- Original asset identity and source.
- Extracted file metadata.
- Canonical visual description.
- Structured visual attributes.
- Prompt aliases and retrieval vocabulary.
- Similarity/indexing data.
- Extraction and annotation provenance.
- Processing status and errors.

Keep source metadata, reconstructed metadata, and derived retrieval representations distinguishable.

Make it possible to regenerate derived indexes without losing original asset information.

Follow GALX's existing database, migration, validation, and testing conventions.

## 7. Execution requirements

Work incrementally:

1. Inspect the relevant repositories and existing data structures.
2. Trace the supplied seed image end to end.
3. Identify the actual available media inventory and authorized extraction path.
4. Produce a representative inventory and metadata sample.
5. Implement the repeatable extraction and annotation pipeline.
6. Integrate the resulting records with GALX's lookup conventions.
7. Test retrieval against multiple natural-language descriptions of the same images.
8. Document execution, configuration, recovery, and limitations.

Do not assume access to credentials or invent endpoints. Never expose secrets in logs or committed files.

Avoid destructive changes. Do not incur external model/API costs without explicit authorization. Prefer existing metadata and deterministic image analysis where possible.

## 8. Acceptance criteria

The commission is complete when:

- The supplied seed asset is successfully resolved and represented in the inventory.
- Its original identifiers and provenance are preserved.
- A repeatable process exists for discovering and extracting the authorized media inventory.
- Images receive structured visual metadata and prompt aliases.
- Duplicate assets can be recognized without losing source relationships.
- The metadata is connected to GALX's lookup system.
- Multiple semantically equivalent prompts can retrieve the same relevant asset.
- Processing is resumable, observable, and safe to rerun.
- Tests and documentation demonstrate the working pipeline.

## 9. Deliverables

Provide:

1. Reconnaissance findings and a map of the existing media-reference architecture.
2. Seed asset trace and metadata record.
3. Reproducible media inventory/extraction tooling.
4. Versioned visual metadata schema.
5. Prompt metadata extraction pipeline.
6. GALX lookup integration.
7. Tests and retrieval examples.
8. Documentation, including unresolved access constraints.

**Important architectural direction:** We are not rebuilding Dreambees' original generative inference pipeline. We are reusing the media assets already accumulated across our projects and exposing them through GALX's existing database lookup capabilities.

The core idea is simple: users express what they want in the language of image prompts; our pseudo-inference kernel finds the corresponding existing media asset.

Build the retrieval system around that idea. Do not expand the scope into a new generative AI platform.

That's the commission. The agent's first milestone is proving the seed asset's full trace and discovering the real inventory path. Once that works, we can scale the metadata pass across the corpus instead of letting it wander off and rebuild the universe. 🥚