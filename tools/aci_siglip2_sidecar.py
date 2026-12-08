# [LAYER: INFRASTRUCTURE]
"""
Operational SigLIP 2 Shared Image-Text & 5-Region Sidecar for HEAV3NS ACI ZENITH 7.0.

Explicit startup on Apple Silicon (MPS) or CPU:
  uv run --with transformers --with torch --with pillow --with fastapi --with uvicorn \
    tools/aci_siglip2_sidecar.py --port 8791
"""

import argparse
import base64
import io
import os
import time
import torch
from fastapi import FastAPI, HTTPException
from PIL import Image
from pydantic import BaseModel
from transformers import AutoModel, AutoProcessor

MODEL_ID = os.environ.get("ACI_SIGLIP2_MODEL", "google/siglip2-base-patch16-224")
MODEL_REVISION = os.environ.get("ACI_SIGLIP2_REVISION", "main")
DEVICE = "mps" if torch.backends.mps.is_available() else "cpu"
MAX_IMAGE_BYTES = 16 * 1024 * 1024

app = FastAPI(title="HEAV3NS ACI SigLIP 2 Cross-Modal Sidecar")
processor = None
model = None
load_time_ms = 0


def ensure_loaded():
    global processor, model, load_time_ms
    if processor is None or model is None:
        t0 = time.perf_counter()
        processor = AutoProcessor.from_pretrained(MODEL_ID, revision=MODEL_REVISION)
        model = AutoModel.from_pretrained(MODEL_ID, revision=MODEL_REVISION).to(DEVICE).eval()
        load_time_ms = int((time.perf_counter() - t0) * 1000)


class EmbedTextReq(BaseModel):
    text: str


class EmbedImageReq(BaseModel):
    image_base64: str


def build_contract():
    ensure_loaded()
    dim = int(getattr(model.config.vision_config, "hidden_size", 768))
    return {
        "model_id": MODEL_ID,
        "model_revision": MODEL_REVISION,
        "dimensions": dim,
        "tokenizer_id": MODEL_ID,
        "tokenizer_revision": MODEL_REVISION,
        "image_preprocessing": "resize_224_rgb_rescale_mean0.5_std0.5",
        "text_preprocessing": "lowercase_pad_max64",
        "normalization": "l2_unit",
        "similarity_metric": "cosine_inner_product",
        "supported_modalities": ["image", "text", "region"],
        "runtime_id": "aci-siglip2-sidecar-http",
        "hardware_device": DEVICE,
    }


def decode_pil_image(image_base64: str) -> Image.Image:
    raw_b64 = image_base64.strip().split(";base64,", 1)[-1]
    raw_bytes = base64.b64decode(raw_b64)
    if not raw_bytes or len(raw_bytes) > MAX_IMAGE_BYTES:
        raise HTTPException(status_code=400, detail="image payload empty or exceeds 16 MiB")
    return Image.open(io.BytesIO(raw_bytes)).convert("RGB")


def encode_pil_batch(images: list[Image.Image]) -> list[list[float]]:
    ensure_loaded()
    inputs = processor(images=images, return_tensors="pt").to(DEVICE)
    with torch.no_grad():
        feats = model.get_image_features(**inputs)
        if not isinstance(feats, torch.Tensor):
            feats = feats.pooler_output
        feats = feats / feats.norm(p=2, dim=-1, keepdim=True).clamp(min=1e-12)
    return feats.detach().cpu().float().tolist()


@app.get("/health")
def health():
    ensure_loaded()
    return {
        "status": "ok",
        "model_id": MODEL_ID,
        "model_revision": MODEL_REVISION,
        "device": DEVICE,
        "load_time_ms": load_time_ms,
    }


@app.get("/contract")
def contract():
    return build_contract()


@app.post("/embed-text")
def embed_text(req: EmbedTextReq):
    ensure_loaded()
    clean = req.text.strip()
    if not clean:
        raise HTTPException(status_code=400, detail="text must not be empty")
    t0 = time.perf_counter()
    # SigLIP 2 expects lowercase text with padding="max_length", max_length=64
    inputs = processor(
        text=[clean.lower()],
        padding="max_length",
        max_length=64,
        truncation=True,
        return_tensors="pt",
    ).to(DEVICE)
    with torch.no_grad():
        feats = model.get_text_features(**inputs)
        if not isinstance(feats, torch.Tensor):
            feats = feats.pooler_output
        feats = feats / feats.norm(p=2, dim=-1, keepdim=True).clamp(min=1e-12)
    vec = feats[0].detach().cpu().float().tolist()
    ms = int((time.perf_counter() - t0) * 1000)
    return {"dimensions": len(vec), "embedding": vec, "latency_ms": ms, "contract": build_contract()}


@app.post("/embed-image")
def embed_image(req: EmbedImageReq):
    t0 = time.perf_counter()
    img = decode_pil_image(req.image_base64)
    vec = encode_pil_batch([img])[0]
    ms = int((time.perf_counter() - t0) * 1000)
    return {"dimensions": len(vec), "embedding": vec, "latency_ms": ms, "contract": build_contract()}


@app.post("/embed-image-regions")
def embed_image_regions(req: EmbedImageReq):
    t0 = time.perf_counter()
    img = decode_pil_image(req.image_base64)
    w, h = img.size
    specs = [
        ("center_focus", (0.20, 0.20, 0.80, 0.80)),
        ("upper_left", (0.00, 0.00, 0.55, 0.55)),
        ("upper_right", (0.45, 0.00, 1.00, 0.55)),
        ("lower_left", (0.00, 0.45, 0.55, 1.00)),
        ("lower_right", (0.45, 0.45, 1.00, 1.00)),
    ]
    crops = [img] + [
        img.crop((int(b[0] * w), int(b[1] * h), max(int(b[2] * w), int(b[0] * w) + 1), max(int(b[3] * h), int(b[1] * h) + 1)))
        for _, b in specs
    ]
    vecs = encode_pil_batch(crops)
    global_vec = vecs[0]
    regions = [
        {
            "region_name": name,
            "bbox": list(bbox),
            "dimensions": len(vec),
            "embedding": vec,
            "semantic_labels": [],
        }
        for (name, bbox), vec in zip(specs, vecs[1:])
    ]
    ms = int((time.perf_counter() - t0) * 1000)
    return {
        "dimensions": len(global_vec),
        "embedding": global_vec,
        "regions": regions,
        "latency_ms": ms,
        "contract": build_contract(),
    }


if __name__ == "__main__":
    import uvicorn

    parser = argparse.ArgumentParser()
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8791)
    args = parser.parse_args()
    ensure_loaded()
    print(f"SigLIP 2 ready: {MODEL_ID} ({DEVICE}) loaded in {load_time_ms}ms", flush=True)
    uvicorn.run(app, host=args.host, port=args.port, log_level="warning")
