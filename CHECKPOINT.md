# DXVKit-Plus CHECKPOINT

Wave: w13-container-video (v0.17.0) — CLOSED 2026-12-08. Brief: the macrate-rs session
(~/claude-handoffs/macrate-rs_2026-12-08_length-size-other-containers_brief.md). Machine: the home machine.

## DONE
- `container_video`: length, rate and size of Matroska / WebM, AVI and MXF files from their headers (public);
  `names`: 74 QuickTime FourCCs named (ffprobe-checked), DNxHD / DNxHR by the VC-3 compression ID
  (`vc3_name`, `track_codec_label`, `Movie::read_sample_head`). docs/handoffs/w13-container-video.md.
- Gates: fmt, clippy (release + debug), 280 tests / 0 failed (GPU required; zstd-rust 280 / 0), deny, fuzz 0
  crashes, path guard. Real muxers: 46 / 46 agree with ffprobe (docs/data/w13-container-video/).

## NEXT
- Consumer: glance-core (glance-library's header read), then MaCrate 0.18.2.

## STATE
- Tag v0.17.0.

## OPEN

## IDEAS
- AVI OpenDML `dmlh` total frames; MXF SegmentedFrame heights (neither seen in a file here).

---
## Previous wave
Wave: w12-container-codecs (v0.16.0) — CLOSED 2026-12-08. Brief: the macrate-rs session
(~/claude-handoffs/macrate-rs_2026-12-08_codec-labels-all-formats-and-tidy_brief.md). Machine: the home machine.

## DONE
- `container_codec`: the video codec of Matroska / WebM, AVI and MXF files from their headers (public), names per
  container, `None` for an unknown identifier. docs/handoffs/w12-container-codecs.md.
- Gates: fmt, clippy (release + debug), 268 tests / 0 failed (GPU required), deny, fuzz 0 crashes, path guard.
  Real muxers: 29 / 29 agree with ffprobe.

## NEXT
- Consumer: glance-core (glance-library's header read), then MaCrate 0.18.1.

## STATE
- Tag v0.16.0.

## OPEN

## IDEAS
- DNxHD / DNxHR names for MOV `AVdn` / `AVdh` in `names::codec_name` (a family-wide display change).
- Duration / rate / size for Matroska, AVI and MXF headers.

---
## Previous wave
Wave: w10-fragments-and-speed (v0.15.0, v0.15.1) — CLOSED 2026-11-19. Brief: glenc-rs session
(~/claude-handoffs/glenc-rs_2026-11-19_speed-build-and-fragmented-mp4_brief.md). Machine: <host> (M5 Max).

## DONE
- Fragmented MP4 read (container.rs, ISO/IEC 14496-12 §8.8); DXV CPU decode without per-row allocation; vectorisable
  `try_pair` / `bc4_eval`; `DxvEncoder::set_threads`. docs/handoffs/w10-fragments-and-speed.md.
- Gates: fmt, clippy (release + debug), 253 tests / 0 failed (GPU required), deny, fuzz 0 crashes.

## NEXT
- Consumer: glance-core v0.8.0, then the four apps' releases (glenc-rs session).

## STATE
- Tags v0.15.0 (fragments, encoder / decoder speed) and v0.15.1 (the decoder's own buffer to AvWriter).

## OPEN

## IDEAS
- (carried) BC7 exact-path pre-pass; Windows writers; a Media Foundation twin of the MaCrate pieces.
- Fragmented audio tracks: their tables stay unread (a fragmented file's sound track is damaged, as before).

---
## Previous wave
Wave: w9-macrate-native (v0.13.0). Brief: the macrate-rs session (MaCrate's Rust rebuild; its scanner's gap G4 and
the grid's thumbnail grab). Machine: Mac17,6 (Apple M5 Max). Base: 4343fe9 (v0.12.0).

## DONE
- dxvkit-plus-apple (macOS): `track_facts` / `TrackFacts`, `PlaneReader` (`PlaneFormat`, `PlaneInfo`, `PlaneFrame`),
  `FrameGrabber` (`GrabAlpha`, `GrabbedImage`, `THUMBNAIL_MAX_SIZE`), `AvError` (codes 1–7). Additions only.
- Oracle: `scripts/macrate-av-ref.swift` (Swift MaCrate 0.16.4's AVFoundationSource / ThumbnailExtractor calls):
  facts, 15 / 15 plane-0 hashes + PTS, 11 / 11 grabs (rotated copies, size caps) equal → goldens in
  `tests/macrate_av.rs` (10 tests).
- Against the briefing app's cross-tested G4 prototype, on its 47 native / lab files (scratch, not in the repo):
  facts and every frame (PTS, size, stride, all bytes) in 32BGRA / 420v / 420f — see docs/handoffs/w9-macrate-native.md.
- Gates: fmt ok; clippy --workspace --all-targets (debug and --release) -D warnings ok;
  DXVKIT_PLUS_REQUIRE_GPU=1 cargo test --workspace --release: 243 passed, 0 failed, 3 ignored; cargo deny ok;
  fuzz 60 s × 8: 0 crashes, 0 hangs.
- Docs: CHANGELOG 0.13.0, README (apple row), handoff docs/handoffs/w9-macrate-native.md, version 0.13.0.

## NEXT
- Wave closed with this commit (tag v0.13.0). Consumer: glance-core glance-media (re-exports), then macrate-rs
  macrate-measure (`NativeVideo` over them).

## STATE
- Scratch (oracle binary, prototype comparison): the macrate-rs session's scratchpad (w9/).

## OPEN

## IDEAS
- (carried) BC7 exact-path pre-pass; 7 skipped SCANTEST copies through verify; `as_chunks` conversion; bench gpu_convert_passes_sum 0.000.
- (carried) Windows writers (Media Foundation) for the encode side.
- A Media Foundation twin of `track_facts` / `PlaneReader` / `FrameGrabber` when MaCrate goes to Windows.
