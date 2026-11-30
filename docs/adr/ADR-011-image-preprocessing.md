# ADR-011 — Local handwriting image preprocessing

- Status: Accepted
- Date: 2026-11-28
- Spec: §5.4 pathway 2, §6.3, §2.2 zone 6

## Decision
Pure Rust, deterministic, in `hm-capture::enhance` using `image` 0.25 (decode, EXIF orientation via
`ImageDecoder::orientation()` + `apply_orientation`) and `imageproc` 0.27 (filters, thresholding).

Pipeline for OCR input (`<job_id>_enhanced.png`):
1. Decode, apply EXIF orientation, downscale so the long edge ≤ 2400 px (OCR quality plateau, keeps the old CPU fast).
2. Grayscale (luma); keep raw file untouched as fallback.
3. **Background flattening (shadow + lined-paper removal):** estimate the paper background by downsampling ×8,
   grey-level *closing* (max filter removes ink strokes), Gaussian blur, upsample; divide the image by the background
   (flat-field) → white paper, even illumination.
4. Contrast: percentile levels stretch (1 % / 99 %) + mild gamma so faint pencil stays visible.

Diagram crops (`<job_id>_figN.png`, from the Vision bbox, padded 3 %): same steps, then **Sauvola adaptive binarization**
and small-speck removal (connected components < N px) → pure black on white for B&W photocopiers; a "softer" variant
(no binarization) is kept for the manual crop editor.

Performance target: < 400 ms for a 12 MP phone photo on an old laptop CPU (runs on a blocking thread).

## Consequences
- Snapshot tests with fixture photos (checksums of outputs + simple metrics: background mean > 245, ink pixels preserved).
- No OpenCV / native DLLs on Windows.

## Phase 3 implementation notes (2026-11-30)
- `image` 0.25.10 + `imageproc` 0.27 (default features off). `imageproc::morphology::dilate/erode` are *binary*; the
  background estimate uses `grayscale_dilate/grayscale_erode` with `Mask::square(5)` on the ×8 downsample.
- Added a paper white point: the 99 % level is clamped to ≤ 230, so faint ruled lines and grain become white.
- Sauvola (k 0.2, R 128, integral images) and speck removal (`connected_components`, < 4–60 px) are implemented locally.
- Tests: background mean > 245 on a shadowed synthetic photo, ink retained ≥ 80 %, deterministic output, EXIF rotation.
