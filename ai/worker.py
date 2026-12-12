"""Isolated, offline JSON-lines worker for Kandinsky ImageSR 2.0.

The Rust parent owns installation, file verification, alpha, final dimensions, and
the worker lifetime. Only the pinned local Python environment may run this file.
"""

import contextlib
import json
import os
import random
import sys
import traceback
from pathlib import Path

PROTOCOL_VERSION = 1
os.environ["HF_HUB_OFFLINE"] = "1"
os.environ["TRANSFORMERS_OFFLINE"] = "1"
os.environ["DIFFUSERS_OFFLINE"] = "1"


def emit(kind: str, **fields: object) -> None:
    sys.stdout.write(json.dumps({"type": kind, **fields}, separators=(",", ":")) + "\n")
    sys.stdout.flush()


def inside(root: Path, value: str, *, must_exist: bool) -> Path:
    path = Path(value).resolve(strict=must_exist)
    if not path.is_relative_to(root):
        raise ValueError(f"Worker path escapes the staging folder: {path}")
    return path


def checked_init(request: dict) -> tuple[object, Path, object]:
    if request.get("type") != "init" or request.get("protocol_version") != PROTOCOL_VERSION:
        raise ValueError("Incompatible worker initialization")
    root = Path(request["staging_root"]).resolve(strict=True)
    model = Path(request["model_dir"]).resolve(strict=True)
    if not root.is_dir() or not model.is_dir() or not (model / "model_index.json").is_file():
        raise ValueError("Staging folder or local model bundle is incomplete")
    weights = request.get("transformer_weights")
    if weights is not None:
        weights = Path(weights).resolve(strict=True)
        if not weights.is_file() or weights.suffix.lower() not in (".gguf", ".safetensors"):
            raise ValueError("Transformer weights must be a local GGUF or Safetensors file")

    with contextlib.redirect_stdout(sys.stderr):
        import torch
        from PIL import Image
        from kandinsky_image_sr import KandinskyImageSRPipeline
        from kandinsky_image_sr.quantization import load_quantized_pipeline

        if not torch.cuda.is_available():
            raise RuntimeError("CUDA is unavailable; use Built-in resize or repair the AI runtime")
        if not torch.cuda.is_bf16_supported():
            raise RuntimeError("This GPU does not support the BF16 VAE used by ImageSR")
        device = torch.device("cuda")
        if weights is None:
            pipeline = KandinskyImageSRPipeline.from_pretrained(
                str(model), dtype=torch.bfloat16, local_files_only=True
            ).to(device)
        else:
            pipeline = load_quantized_pipeline(str(model), weights, device)
        # A loaded model alone is not Ready: prove a small real inference first.
        with torch.inference_mode():
            sample = pipeline(Image.new("RGB", (64, 64), (128, 128, 128)), upscale_factor=1, creativity=4)
        if sample.images[0].size != (64, 64):
            raise RuntimeError("ImageSR self-test returned the wrong dimensions")
        free_bytes, total_bytes = torch.cuda.mem_get_info(device)
    return pipeline, root, (torch, Image, free_bytes, total_bytes)


def run() -> None:
    line = sys.stdin.readline()
    if not line:
        return
    pipeline, root, (torch, image_type, free_bytes, total_bytes) = checked_init(json.loads(line))
    emit(
        "ready",
        protocol_version=PROTOCOL_VERSION,
        engine="Kandinsky ImageSR 2.0",
        torch_version=torch.__version__,
        cuda_device=torch.cuda.get_device_name(0),
        free_vram_bytes=free_bytes,
        total_vram_bytes=total_bytes,
    )
    for line in sys.stdin:
        request = json.loads(line)
        if request.get("type") == "finish":
            emit("finished")
            return
        if request.get("type") != "upscale":
            raise ValueError("Unknown worker request")
        factor, creativity, seed = request.get("factor"), request.get("creativity"), request.get("seed")
        if factor not in (1, 2, 4) or type(creativity) is not int or not 0 <= creativity <= 8:
            raise ValueError("Invalid ImageSR factor or creativity")
        if type(seed) is not int or not 0 <= seed <= 2**64 - 1:
            raise ValueError("Invalid ImageSR seed")
        input_path = inside(root, request["input"], must_exist=True)
        output_path = inside(root, request["output"], must_exist=False)
        if not input_path.is_file() or input_path.suffix.lower() != ".png":
            raise ValueError("ImageSR input must be a staged PNG")
        if output_path.exists() or output_path.suffix.lower() != ".png":
            raise ValueError("ImageSR output must be a new staged PNG")
        random.seed(seed)
        torch.manual_seed(seed)
        with contextlib.redirect_stdout(sys.stderr), torch.inference_mode():
            with image_type.open(input_path) as source:
                rgb = source.convert("RGB")
            result = pipeline(rgb, upscale_factor=factor, creativity=creativity)
            output = result.images[0].convert("RGB")
            expected = (rgb.width * factor, rgb.height * factor)
            if output.size != expected:
                raise RuntimeError(f"ImageSR returned {output.size}, expected {expected}")
            output.save(output_path, format="PNG")
        emit("result", width=output.width, height=output.height, output=str(output_path))


if __name__ == "__main__":
    try:
        run()
    except Exception as error:
        traceback.print_exc(file=sys.stderr)
        emit("error", message=str(error))
        sys.exit(1)
