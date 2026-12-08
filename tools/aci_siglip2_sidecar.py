# [LAYER: INFRASTRUCTURE]
"""
Explicit opt-in SigLIP 2 Shared Image-Text Sidecar for HEAV3NS ACI ZENITH 6.0.

Run explicitly on Apple Silicon (MPS) or CPU:
  uv run --with transformers --with torch --with pillow --with fastapi --with uvicorn \
    tools/aci_siglip2_sidecar.py --port 8791

Then point Dreambees Omega at it:
  ACI_VISION_ENDPOINT=http://127.0.0.1:8791 cargo run -- serve --shard-only --port 8787
"""

import argparse
import base64
import io
import os
import torch
from fastapi import FastAPI, HTTPException
from PIL import Image
from pydantic import BaseModel
from transformers import AutoModel, AutoProcessor

MODEL_ID = os.environ.get("ACI_SIGLIP2_MODEL", "google/siglip2-base-patch16-224")
DEVICE = "mps" if torch.backends.mps.is_available() else "cpu"

app = FastAPI(title="HEAV3NS ACI SigLIP 2 Cross-Modal Sidecar")
processor = None
model = None


def ensure_loaded():
    global processor, model
    if processor is None or model is None:
        processor = AutoProcessor.from_pretrained(MODEL_ID)
        model = AutoModel.from_pretrained(MODEL_ID).to(DEVICE).eval()


class EmbedTextReq(BaseModel):
    text: str


class EmbedImageReq(BaseModel):
    image_base64: str


@app.get("/contract")
def contract():
    ensure_loaded()
    dim = int(getattr(model.config.vision_config, "hidden_size", 768))
    return {
        "model_id": MODEL_ID,
        "model_revision": "main",
        "dimensions": dim,
        "tokenizer_id": MODEL_ID,
        "tokenizer_revision": "main",
        "image_preprocessing": "resize_224_rgb_rescale_mean0.5_std0.5",
        "text_preprocessing": "lowercase_pad_max64",
        "normalization": "l2_unit",
        "similarity_metric": "cosine_inner_product",
        "supported_modalities": ["image", "text", "region"],
        "runtime_id": "aci-siglip2-sidecar-http",
        "hardware_device": DEVICE,
    }


@app.post("/embed-text")
def embed_text(req: EmbedTextReq):
    ensure_loaded()
    if not req.text.strip():
        raise HTTPException(status_code=400, detail="text must not be empty")
    inputs = processor(text=[req.text], padding="max_length", truncation=True, return_tensors="pt").to(DEVICE)
    with torch.no_grad():
        feats = model.get_text_features(**inputs)
        feats = feats / feats.norm(p=2, dim=-1, keepdim=True).clamp(min=1e-12)
    vec = feats[0].detach().cpu().float().tolist()
    return {"dimensions": len(vec), "embedding": vec, "contract": contract()}


@app.post("/embed-image")
def embed_image(req: EmbedImageReq):
    ensure_loaded()
    raw = req.image_base64.split(";base64,", 1)[-1]
    img = Image.open(io.BytesIO(base64.b64decode(raw))).convert("RGB")
    inputs = processor(images=[img], return_tensors="pt").to(DEVICE)
    with torch.no_grad():
        feats = model.get_image_features(**inputs)
        feats = feats / feats.norm(p=2, dim=-1, keepdim=True).clamp(min=1e-12)
    vec = feats[0].detach().cpu().float().tolist()
    return {"dimensions": len(vec), "embedding": vec, "contract": contract()}


if __name__ == "__main__":
    import uvicorn

    parser = argparse.ArgumentParser()
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8791)
    args = parser.parse_args()
    uvicorn.run(app, host=args.host, port=args.port)
