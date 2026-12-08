# W12 — the codec of Matroska / WebM, AVI and MXF files from their headers (v0.16.0), 2026-12-08

Briefed by macrate-rs (`~/claude-handoffs/macrate-rs_2026-12-08_codec-labels-all-formats-and-tidy_brief.md`): MaCrate
0.18.0 shows and sorts by every clip's codec, but MKV, WebM, AVI and MXF clips showed none. The Matroska codec read
was private and was a byte scan for Swift Glance's "not supported" line; nothing read AVI or MXF.

## What shipped
- **`dxvkit-plus-core::container_codec`** (public): `container_video_codec(path)`, `container_video_codec_in(&dyn ReadAt)`
  → `ContainerCodec { container, tag }`, `ContainerCodec::name()`; the per-container name tables
  `matroska_codec_name`, `vfw_codec_name`, `mxf_codec_name`. Clean room, from:
  - RFC 8794 (EBML) and RFC 9559 (Matroska, its codec mappings);
  - Microsoft's AVI RIFF File Reference (`AVISTREAMHEADER`, `BITMAPINFOHEADER`);
  - SMPTE ST 377-1 and the SMPTE Metadata Registry (Labels.xml, Groups.xml, read 2026-12-08: the picture coding
    labels under `04.01.02.01` / `04.01.02.02`, the essence container labels under `0D.01.03.01.02`, the picture
    descriptor keys `0D.01.01.01.01.01.{27,28,29,51,5F,69}`, local tags 3201 Picture Essence Coding and 3004
    Essence Container).
- Header reads only, by content: the first video track's codec ID (Matroska; `Tracks` by walking the Segment or
  through the `SeekHead`), the first `vids` stream's `biCompression` (AVI), the first picture descriptor's coding
  label (MXF; header partition, else footer). An identifier without a name is `None`: nothing is guessed.
- Names follow `names::codec_name` where a codec has one there (`H.264`, `HEVC`, `ProRes 422 HQ`, `HAP Q`, `DXV3`).
- `names::unsupported_message` keeps Swift Glance's own scan (unchanged).

## Proof
- `tests/container_codec.rs`, 12 tests: 20 Matroska codec IDs × 3 layouts (tracks first, tracks after the first
  cluster through the SeekHead, unknown-size Segment); 18 AVI FourCCs with and without an odd-sized JUNK chunk, and
  `BI_RGB`; 14 MXF labels × 3 descriptor kinds × (no run-in, 1000-byte run-in, metadata in the footer); the essence
  container fallback; the cases that must say nothing (an unknown ID / FourCC / label, no video track, a foreign
  DocType, a cut file, a run-in past 64 KiB, an MP4, a WAVE file).
- Negative control: without the fill skip after the partition pack, the 3 MXF tests fail (`HeaderByteCount` counts
  from the primer pack).
- Real muxers: 29 files written by FFmpeg 8's muxers in a scratch folder (MKV H.264 / HEVC / ProRes HQ / FFV1 / MJPEG /
  DNxHR (`V_QUICKTIME` `AVdh`) / Ut Video / AV1, WebM VP8 / VP9 / AV1, AVI H.264 / MJPEG / XviD / FFV1 / raw /
  Cinepak / HuffYUV / DV / VP8, MXF DNxHD / DNxHR LB / MPEG-2 / OP-Atom MPEG-2 / ProRes 4444 / H.264 / JPEG 2000 /
  DV): 29 / 29 agree with ffprobe's codec (the DNxHD AVI was written with `biCompression` 0, which both read as
  raw). 16–48 µs per file. Not committed (third-party tool output).
- Gates: fmt; clippy --workspace --all-targets (release and debug) -D warnings; `DXVKIT_PLUS_REQUIRE_GPU=1 cargo test
  --workspace --release` 268 passed, 0 failed, 3 ignored; `cargo deny check licenses bans sources` ok; fuzz 60 s × 8
  (all) 0 crashes 0 hangs, and 30 s × 8 on the headers alone (180 M execs) 0 crashes 0 hangs; path guard clean.

## Not done
- DNxHD in MOV (`AVdn`) still shows its FourCC through `names::codec_name` (Swift Glance's table); AVI and MKV say
  DNxHD / DNxHR. Changing the MOV label is a family-wide display change, left for its own brief.
- Duration, rate and size of these containers are not read (the brief asked for the codec).
