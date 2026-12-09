# HEIF/HEIC & Image Processing Research

- Source reference: `../insurance-claim_web/backend/pipeline.py` & `backend/vision.py`
- macOS built-in `/usr/bin/sips` natively decodes Apple HEIC/HEIF (including applying EXIF orientation) and converts to JPEG cleanly via `/usr/bin/sips -s format jpeg <src> --out <dest>`.
- `image = "0.25.10"` handles JPEG, PNG, WebP, BMP, TIFF decoding, `ImageDecoder::orientation()` + `DynamicImage::apply_orientation`, `FilterType::Lanczos3` resizing, and JPEG encoding (`JpegEncoder::new_with_quality`).
- Semantic traps from Python Pillow:
  1. Transparent PNG/WebP images (`has_alpha`) must be composited onto solid white `(255, 255, 255)` before saving as JPEG (matching `Image.new("RGB", rgba.size, "white"); background.paste(rgba, mask=alpha)`).
  2. Thumbnail max side is `320` (`THUMBNAIL_SIZE = (320, 320)`, JPEG quality `78`).
  3. Vision API max side is `1568` (`_MAX_SIDE = 1568`, JPEG quality `85`).
  4. ZIP export converts any non-JPEG claim images (`.png`, `.webp`, `.heic`, etc.) to `<stem>.jpg` (quality `92`) and dereferences symlinks so the archive contains regular files.
