# Changelog

## 0.17.0 — 2026-12-08

**Length, frame rate and size of Matroska / WebM, AVI and MXF files, from their headers; DNxHD / DNxHR and
the other QuickTime FourCCs named** (made from macrate-rs's length-size-other-containers brief: MaCrate showed no
length or size for these files and re-read them on every launch, and showed DNxHD in a MOV as `AVdn`).

- **`dxvkit-plus-core` — `container_codec::container_video(path)` / `container_video_in(&dyn ReadAt)`** (new, public)
  → `ContainerVideo { container, tag, duration, frame_rate, size }`; each number `None` when the headers do not state
  it (or state an impossible value). `container_video_codec` is now `container_video(..)?.codec()`, unchanged in what
  it returns. Clean room, from the same sources as 0.16.0:
  - Matroska / WebM (RFC 8794 / 9559): `Info` `Duration` × `TimestampScale`; the first video track's
    `DefaultDuration` (rate = 10⁹ ÷ ns) and `Video` `PixelWidth` × `PixelHeight` less `PixelCrop*`, turned by a
    quarter `ProjectionPoseRoll`. `Info` and `Tracks` found by the Segment walk or through the `SeekHead`.
  - AVI (Microsoft's `AVIMAINHEADER` / `AVISTREAMHEADER` / `BITMAPINFOHEADER`): the first `vids` stream's
    `dwRate` ÷ `dwScale` and `dwLength`, `biWidth` × |`biHeight`| (else `avih` `dwWidth` × `dwHeight`). A length
    whose frames (each a chunk of at least 8 bytes) cannot fit in the file is not a length (a streamed writer's
    placeholder).
  - MXF (SMPTE ST 377-1 and the SMPTE registry's Groups, Elements, Types and Labels): the first picture
    descriptor's `Sample Rate` and `Display` (else `Sampled`, else `Stored`) size, a field's height counted twice
    for `Frame Layout` separate fields; the length of the material package's first picture track (`Package
    Tracks` → timeline track `Edit Rate` + sequence `Length`, data definition = picture essence track), else the
    descriptor's `Container Duration`. The footer's metadata fills what the header leaves unsaid.
- **`names`**: `codec_name` names the QuickTime / MP4 sample entries Swift Glance shows raw — `AVdn` DNxHD, `AVdh`
  DNxHR, `png ` PNG, `CFHD` CineForm, `nclc` NotchLC, uncompressed YUV / RGB (`2vuy` `v210` `r210` …), DV / DVCPRO
  HD, MPEG-1 / MPEG-2 / XDCAM / HDV / IMX, AVC-Intra, JPEG 2000, TIFF, GIF, Cinepak, Sorenson, H.263, VP8, Dolby
  Vision `dvhe`, FFV1, HuffYUV, Ut Video — each one checked by filing a stream under the FourCC and asking ffprobe
  (`dvh1`, also DVCPRO HD, and FourCCs ffprobe does not know stay unnamed). `vc3_name(frame)`: DNxHD or DNxHR by
  the compression ID at byte 0x28 of a VC-3 frame (IDs from the SMPTE registry; the position confirmed on frames
  whose MXF label states the ID). `track_codec_label(movie, track)`: a DNx track by its first frame, else by FourCC;
  `MediaInfo::codec_name` uses it. `Movie::read_sample_head` reads a frame header without the frame.
- Tests: `tests/container_video.rs` (12; negative controls: without the field doubling, the AVI fit check or the
  `Info` seek, one test fails each). Against ffprobe on 46 files from FFmpeg 9's muxers (scratch, not committed;
  `docs/data/w13-container-video/real-muxers.txt`): 46 / 46 agree on length, rate and size, streamed files left
  blank. Fuzz `headers` 60 s × 8: 257 M execs, 0 crashes, 0 hangs.

## 0.16.0 — 2026-12-08

**The codec of Matroska / WebM, AVI and MXF files, from their headers** (made from macrate-rs's
codec-labels-all-formats brief: MaCrate shows and sorts by every clip's codec, and these containers showed none).

- **`dxvkit-plus-core` — `container_codec`** (new, public): `container_video_codec(path)` /
  `container_video_codec_in(&dyn ReadAt)` → `ContainerCodec { container: ContainerKind, tag: CodecTag }`, and
  `ContainerCodec::name()` (`H.264`, `VP9`, `ProRes 422 HQ`, `HAP Q`, `DNxHR`, …; `None` for an identifier without a
  name: nothing is guessed). Header reads only, by content (never the file name), every length hostile, each header
  read capped at 16 MiB:
  - Matroska / WebM (RFC 8794, RFC 9559): the first video `TrackEntry`'s `CodecID`, found by walking the Segment or
    through the `SeekHead` when `Tracks` follows the first `Cluster`; unknown-size Segments read. The FourCC in
    `CodecPrivate` names `V_MS/VFW/FOURCC` (HAP, DXV, Ut Video, … in MKV), `V_QUICKTIME` and `V_PRORES` tracks.
  - AVI (Microsoft's AVI RIFF reference): the first `vids` stream's `strf` `biCompression`, else its `fccHandler`.
  - MXF (SMPTE ST 377-1, the SMPTE registry's labels and groups): the header metadata's picture descriptors, their
    Picture Essence Coding label (else the Essence Container label), the footer's metadata when the header has none,
    a run-in of up to 64 KiB, `HeaderByteCount` counted from the primer pack after the KAG fill. VC-3 IDs 1270–1274
    are DNxHR, the others DNxHD.
  - `matroska_codec_name`, `vfw_codec_name`, `mxf_codec_name` name the identifiers on their own; where a codec has a
    name in `names::codec_name`, it is that name.
- Tests: `tests/container_codec.rs` (12: every codec ID / FourCC / label per container, the layouts, the
  nothing-to-say cases; headers written by `tests/support/headers.rs`). A negative control: without the fill skip,
  the 3 MXF tests fail. Against ffprobe on 29 files written by FFmpeg's muxers (scratch, not committed): 29 / 29 agree.
  The fuzzer walks the headers too (`fuzz -- <s> <threads> headers`).
- `names::unsupported_message` is unchanged (Swift Glance's own Matroska scan).

## 0.15.2 — 2026-11-21

- **`dxvkit-plus-apple`: a crash in the `CVMetalTextureCache` import route fixed.** wgpu releases a finished texture in
  `Queue::maintain`, on whichever thread submits next, so a plane texture could go back to its cache on one thread
  while another thread created textures through that cache or flushed it, or after a short-lived importer had
  dropped the cache: SIGSEGV in `CVMetalTextureCache::bufferBackingNotInUse` (found by GlancEhr's UI crawl: its
  capability probe and energy analysis threads open decks beside the show). Each plane texture now holds the cache
  and its lock; creating, flushing and a texture's release all take the lock, and the cache goes after its last
  texture (`textures_released_on_another_thread_while_the_cache_works`, red before: 3 of 3 runs crashed; green 5 of
  5; `a_plane_texture_outlives_its_texture_cache`).

## 0.15.1 — 2026-11-19

- **`dxvkit-plus-apple`: the decoder's own buffer, no copy.** `BgraReader::next_buffer` → `DecodedBuffer` (the
  32BGRA `CVPixelBuffer` AVAssetReader decoded, with its time and size; `to_frame` copies it out as `next_frame` did,
  which now calls it) and `AvWriter::append_buffer` (appends it as it is, attachments included; another size is
  refused). Swift GlEnc's pass-through, for a frame it neither crops, resizes nor un-premultiplies: the same ProRes
  file as the copy path apart from its times (`the_decoders_own_buffer_writes_what_its_copy_writes`). GlEnc's
  ProRes / H.264 output from a native source: 4K CPU 0.39 → 0.10 s per 60 frames, level with Swift GlEnc 1.6.2.

## 0.15.0 — 2026-11-19

**Fragmented MP4, and faster DXV encode / CPU decode** (made from glenc-rs's speed-build brief). Every encoder output
is byte-identical to 0.14.0 (Swift GlEnc 1.6.2's goldens pass unchanged).

- **`dxvkit-plus-core` — fragmented MP4 is read** (`container.rs`, ISO/IEC 14496-12 §8.8): when the `moov` has `mvex`,
  every top-level `moof` is read and its track fragments (`tfhd`, `tfdt`, `trun`, with the `trex` defaults; base
  offsets by `default-base-is-moof`, explicit base-data-offset or the previous `traf`) add their samples after the
  `moov`'s own, with composition offsets and the media duration of all samples. Up to 0.14.0 such a track was damaged
  and the file went to the platform, which counts AVFoundation's length (a user's 694-fragment capture: 7397.6 s for
  3698.8 s of samples; now 110,964 frames, 3698.8 s). New: `Movie::fragments`, `Movie::from_source_all`,
  `MAX_FRAGMENT_BYTES`. The Apple backend takes core's timing for such a file, so the platform path counts the
  samples too. Fixtures: four remuxes of `tiles_h264.mp4` (default-base-is-moof, explicit base offset, samples in the
  `moov` and in fragments, a `sidx`), equal to it sample for sample (`tests/fragments.rs`).
- **`dxvkit-plus-core` — DXV CPU decode** (`dxv::rgba::blocks_to_rgba`, the oracle and GlEnc's DXV source reader): no
  allocation per block row; 2.5× faster on a 4K DXT5 frame (39 → 15 ms, one thread). The GPU-ready path
  (`decode_blocks`, what playback uses) is unchanged.
- **`dxvkit-plus-enc` — BC1 / BC4 search of the DXV encoder**: `try_pair` and `bc4_eval` compute every pixel's error to
  every palette entry and keep the first least one per pixel, a form the compiler vectorises; the same choices and
  totals as the C loops (exact integer arithmetic, the same tie rule; tests `try_pair_chooses_what_the_c_loop_chooses`,
  `bc4_search_keeps_what_the_c_loop_keeps`). DXT1 / DXT5 from native sources 1.15–1.8× in GlEnc. Tried and not kept
  (slower or within noise, measured on one thread): the same form for `bc4f_eval` (YCG6 / YG10), HAP's BC4 search and
  HAP's `match_colors`.
- **`dxvkit-plus-enc`: `DxvEncoder::set_threads`** (as `HapEncoder::set_threads`): an encoder's threads for one frame,
  1 = on the calling thread (GlEnc runs one encoder per worker); the packets do not depend on it (test).

## 0.14.0 — 2026-11-17

**Windows: a Media Foundation reader** (made from GlancEhr's goal run).

- **`dxvkit-plus-windows`** (new crate, the second island allowed `unsafe`): `MediaFoundationBackend` — an
  `IMFSourceReader` with a DXGI device manager over a D3D11 video device (hardware decode), RGB32 out through the video
  processor, frame-exact seek (target minus half a frame, then read on), the codec named when Windows has no decoder
  ("HEVC needs Microsoft's HEVC Video Extensions…", "ProRes cannot play on Windows…").
- **`dxvkit-plus-core`**: `backend::CpuFrame` — a backend may hand a frame over as straight RGBA8; the source turns it
  into an ordinary RGBA8 plane (moved, not copied), so the existing renderers draw it with no platform code. The
  zero-copy D3D12 import stays the design for the next step.
- **`dxvkit-plus-wgpu`**: `Gpu::with_adapter` asks for wgpu's default limits lowered to what the adapter has (the iOS
  Simulator's GPU refused the device: 15 inter-stage shader variables, the defaults ask 16).
## 0.13.0 — 2026-11-17

**MaCrate's AVFoundation pieces** (W9, briefed by macrate-rs: its measurement scanner's gap G4 and its grid's
thumbnail grab). What Swift MaCrate 0.16.4 asks AVFoundation for, asked the same way, on the CPU. Every API change is
an addition; nothing existing changes behaviour.

- **`dxvkit-plus-apple`** (macOS):
  - `track_facts(path) -> TrackFacts` — `AVFoundationSource.open()`'s facts of the first video track: `AVURLAsset`
    with no options, tracks loaded asynchronously (`loadTracksWithMediaType:completionHandler:`, so a failure is the
    `NSError` Swift sees: description, domain, code), `Int(naturalSize)`, `nominalFrameRate`, the time range's
    duration, the end of the leading empty edit segments, and the first format description's media subtype,
    `YCbCrMatrix` tag, `colr` atom presence, `FullRangeVideo`, `ContainsAlphaChannel`, `Depth` (alpha = contains
    alpha or depth 32).
  - `PlaneReader::open(path, PlaneFormat)` → `next_frame()` / `next_frame_into(&mut Vec<u8>)` / `finish()` — the
    measurement reader: `AVAssetReaderTrackOutput` with only `kCVPixelBufferPixelFormatTypeKey` (32BGRA, `420v`,
    `420f`), `alwaysCopiesSampleData = false`, sequential; per sample with an image buffer its presentation time and
    plane 0 (BGRA, or the Y plane) with the buffer's own stride; a reader that ends `.failed` is `ReadFailed` with
    the reader's error. `PlaneFormat` is `#[repr(u32)]` (pinned).
  - `FrameGrabber::open(path, max_w, max_h)` → `grab(MediaTime, GrabAlpha)` / `grab_seconds(s, timescale, …)` — the
    thumbnail path: `AVAssetImageGenerator` with `appliesPreferredTrackTransform`, a `maximumSize`
    (`THUMBNAIL_MAX_SIZE` = Swift's 1920×1080), zero tolerance, `copyCGImage(at:actualTime:)`; the CGImage drawn
    into a device-RGB `premultipliedLast` RGBA8 context (Swift's luminance-check / checkerboard context) and handed
    over straight or premultiplied, with the actual time, whether the image has alpha and whether the track states
    alpha. `GrabAlpha` is `#[repr(u32)]` (pinned).
  - `AvError` (stable codes 1–7, pinned).
- Proof: facts, every plane-0 hash (3 formats × 5 fixtures), frame times and grabs (incl. rotated copies and size
  caps) equal to `scripts/macrate-av-ref.swift`, which asks AVFoundation / CoreGraphics as Swift MaCrate does; on
  47 of the briefing app's own files the facts equal the scanner's cross-tested prototype, and on the 35 that decode
  every frame (36,201 over the three formats: PTS, size, stride, bytes) does. Tests: 10 (`tests/macrate_av.rs`).
- Dependencies: `objc2-core-graphics` 0.3.2 (already in the lock file; Zlib OR Apache-2.0 OR MIT), the `block2` and
  `objc2-core-graphics` features of `objc2-av-foundation`.

## 0.12.0 — 2026-11-17

**Encoders: DXV3 and HAP, the QuickTime writer, and GlEnc's AVFoundation / Accelerate pieces** (W6, made from
glenc-rs's goal run). Byte for byte what Swift GlEnc 1.6.2 writes for the same pixels, proven against an oracle built
from Swift GlEnc's own source. Every API change is an addition.

- **`dxvkit-plus-enc`** (new crate, safe Rust):
  - `dxv`: DXV3 DXT1 / DXT5 / YCG6 / YG10 (`DxvEncoder`, `compress`, `DxvPacker`) — DXVKit 1.0.0's encoder by way of
    Loombda-rs's port, at DXVKit's BEST effort, with the 24 fused multiply-adds Apple clang forms when SwiftPM builds
    DXVKit's C core (`enc_bc.o`: the BC1 principal-axis search and `dxvk_bc4_encode_fine`'s refit). 364 / 364 packets
    equal to Swift GlEnc's on generated frames (1x1 … 1920x1080) and three testsrc2 PNG frames, 320 / 320 on 80 real
    1080p frames; fused and unfused gave the same blocks on 20 million random blocks (a session measurement). Tests: packets decode to the packed planes; 48 golden hashes.
  - `hap`: Hap1 / Hap5 / HapY / HapA / HapM, single section and chunked (2…64), the 8-byte section header past
    16 MiB, raw chunk fallback — a port of Swift GlEnc's own BC1 (its port of FFmpeg's `texturedspenc.c`), BC4 (simple
    and refined), BC3, scaled-YCoCg and alpha packers, Snappy compressor and section writers. 10,275 packets equal to
    Swift GlEnc's (+ 10,224 with refined BC4), 1080p Hap5 7.1 ms on 18 threads. Tests: 12 structural, 56 golden.
  - `mov`: the QuickTime writer for both (`MovWriter`, `derive_timescale`): one sample per chunk, `co64` and the
    largesize `mdat` past 4 GiB, the `in32` v1 / `lpcm` v2 audio track, `udta/©swr`. of 123 generated cases 105 files equal
    to Swift GlEnc's `VariantMOVWriter` and 18 refused by both, plus 6 / 6 real > 4 GiB layouts equal. Tests: 20 structural, 2 golden / round trip.
  - `alpha`: the straight-alpha rule (Swift's `AlphaNormalization`).
- **`dxvkit-plus-apple`** (macOS): `BgraReader` (AVAssetReader 32BGRA with GlEnc's settings, frames and timestamps
  equal to Swift's on 1,948 frames of 18 movies; the buffer's attachments, which change an encoded file's `colr`),
  `read_pcm_s32` (interleaved s32le at a chosen rate, Swift's rules and words), `AvWriter` (AVAssetWriter: ProRes 422 /
  HQ / LT / Proxy / 4444, H.264, HEVC, Motion JPEG; LPCM in `.mov`, AAC 256 kbit/s in `.mp4`; ProRes and MJPEG files
  equal to Swift GlEnc's but for the creation times), `scale_bgra` (vImage Bilinear / Lanczos, equal to Swift's in
  22 / 22 cases). Tests: 13.
- Briefed by glenc-rs (`AmritusG/glenc-rs` E1); no change to existing crates' behaviour.

## 0.11.0 — 2026-11-15

**Audio tracks, and the transport on real frame starts** (W4). The input glance-core's audio-master
clock needs: every sound track described, its PCM frames as `f32` with each frame's exact position
through the edit list, AAC decoded by the OS, and a transport that maps time to frame through the
clip's `FrameTiming`. No mixing, resampling or device output (glance-core's glance-audio). Every API
change is an addition, except `transport::Clip` (below).

- **`core::audio`** (new): `AudioReader::open(movie, track, backend)` → `read(max_frames)` gives
  `AudioBlock`s (interleaved `f32` at the track's own rate, the exact `MediaTime` of the first frame;
  a block never spans an edit boundary), `seek(MediaTime)` / `seek_frame(n)` for random access.
  `AudioCodec` (`#[repr(u32)]` Pcm 0 / Aac 1 / Other 2, pinned), `PcmFormat`, `AudioInfo`. PCM:
  `sowt` / `twos` (16 / 8-bit), `in24` / `in32` / `fl32` / `fl64` (big-endian unless `enda`),
  `lpcm` v2 with its flags (float / integer, either byte order, signed / unsigned, packed or aligned
  high / low in a wider container; non-interleaved is refused by name). Values are AVFoundation's:
  bit-exact on every layout it reads (`audio_pcm_formats.mov`, 25 tracks) and on the test folder's
  PCM tracks (25 of 26; the cut-off one fails on both sides, and one GlEnc file with a wrapped 16.16
  rate is read at its 96 kHz media rate, the same samples AVFoundation labels 30 464 Hz).
- **Sound tracks in the container**: `Movie::audio` (`AudioTrack`: sound sample description v0 / v1 /
  v2, `wave` / `frma` / `enda`, `esds` → ES descriptor + AudioSpecificConfig, `roll` sample group,
  chunk-level PCM tables, per-packet AAC tables, `tkhd` duration) and `Movie::damaged_audio` (a sound
  track that does not parse never fails the movie). The description fields are ported from Loombda-rs
  `loombda-media` `read_audio` (Amrit's, MIT by the author's leave). `MediaInfo::audio` lists every
  sound track (codec, display name, channels, rate, bits, frames; an error for a damaged one).
- **`timing::AudioTiming`** (new): where every output frame starts — the decoded frames, contiguous
  at the rate from media time 0, through the edit list per PCM frame (start in `[media_time,
  media_time + duration)` kept; one starting before an edit's media time dropped), empty edits as
  silence up to `round(edit end × rate)` (none after the last non-empty edit), no edit list = the
  `tkhd` duration, an AAC track without a `roll` group trims AudioToolbox's 2112-frame encoder delay
  after the edit too. `position_of(n)` is the one function giving a frame's real start. All of it is
  AVFoundation's behaviour, measured (`docs/data/w4-*`).
- **AAC on macOS**: `backend::AudioDecoder` (new trait) and `Backend::audio_decoder` (new, defaulted to
  `Unsupported` naming the codec); `dxvkit-plus-apple::audio::AacDecoder` decodes packets with
  AudioToolbox's `AudioConverter` (the ES descriptor as magic cookie). The core demuxes, trims and
  seeks (one packet of pre-roll after a seek, AVFoundation's), so Windows (W5) will trim the same
  frames. Equal to AVFoundation on every AAC track of the test folder and the fixtures (frame counts,
  first positions and samples; see the handoff for AudioToolbox's own run-to-run spread).
  The 2112-frame no-`roll` rule and the silence rule were measured on our fixtures.
- **Undecodable audio** (FLAC, MP3, AAC without a platform decoder, non-interleaved `lpcm`) is an
  error value naming the codec from `AudioReader::open`; never a panic, never touching the picture.
- **`timing::FrameTiming`**: `end_time()` (the track's end on the movie timeline), `nearest_frame(t)`
  (the audio-master clock's pick: Swift's `round(seconds × fps)` on the grid, the nearest real start
  on a table; a tie goes to the later frame), `timescale()`. timing.rs documents that a sample starting
  before an edit's media time but overlapping it is dropped on every path (Cowork's answer, W3 Q2).
- **`transport::Clip`** carries the frame timing (`timing: Option<Arc<FrameTiming>>`, `Clip::new`,
  `Clip::from_timing`, `Clip::frame_at`, `Clip::nearest_frame`): with a table, time maps to frame
  through `FrameTiming::frame_at` (equal at every frame start, mid-frame and last tick on the four W3
  clips, indigofera and the timed fixtures); the range ends at the next frame's start or the track's
  end; seek / step / cues land on real starts; bounce plays the same times backward. A grid clip is
  unchanged. **Source change**: `Clip` is no longer `Copy`, and a struct literal needs the new field
  (`Clip { frames, rate, timing: None }`, or `Clip::new(frames, rate)`).
- **Fixtures** (CC0, ours, `scripts/make-audio-fixtures.py` + `make-aac-source.swift`):
  `audio_pcm_formats.mov` (27 PCM layouts), `audio_pcm_edits.mov`, `audio_aac_priming.mov`,
  `audio_aac_trim.mp4`, `audio_aac_noroll.mov`, and AVFoundation's decode of the AAC ones as the
  tests' oracle. Cross-test probe `scripts/swift-audio-probe.swift`; example
  `dxvkit-plus-apple --example audio_dump`; `core --example transport_timing`.
- **Dependencies** (security, lockfile only): `ruzstd` 0.9.0 → 0.9.1 (RUSTSEC-2026-0344, a
  decompression bomb in the pure-Rust LMBD backend), `zstd` 0.14.2 → 0.14.4, `zstd-safe` 8.1.0 →
  8.3.0, `zstd-sys` 2.1.1 → 2.1.3 (RUSTSEC-2026-0391 / 0398 / 0403 / 0410), published since 0.10.0;
  LMBD vectors and fixtures unchanged on both backends.

## 0.10.0 — 2026-11-15

**Container timing: every frame at its real start, on every path** (W3). Frame `n` is now the same
picture on the DXV, HAP, LMBD and native paths, and the same frame Swift Glance's
`GlanceCore.FrameTiming` names `n`. Every change to the API is an addition, except the meaning of
three existing numbers (below).

- **`core::timing`** (new): `FrameTiming` — the frame count, the exact rate (`FrameRate`) and the rule
  that gave it (`RateSource`, `#[repr(u32)]` 0..4, pinned), every frame's real start
  (`time_of_frame`, an exact `MediaTime` in the media time scale, or the least common multiple with
  the movie time scale when an edit starts between media ticks), the inverse (`frame_at`, floor),
  and the sample that shows a frame (`sample_of_frame`). Built from `stts` + `ctts` + `elst` with
  `mdhd` / `mvhd` time scales by Swift's rule: presentation times mapped through the edit list,
  samples outside every edit dropped, a sample in two edits two frames, empty edits shifting;
  the grid when an edit changes speed or nothing maps. Rate: Swift's five rules (mean snapped,
  dominant duration snapped, shortest sample when it agrees with the mean, nominal, shortest; else
  30) — never the shortest sample alone. Also `rate_of`, `snap`, `STANDARD_RATES`, `Edit`, `Tables`.
- **Container**: reads `mvhd`, `elst` and `ctts` (`VideoTrack::edits`, `ctts`, `movie_timescale`,
  `timing`, `frames()`); the `elst` / `ctts` readers are ported from Loombda-rs `loombda-media`
  (Amrit's, MIT by the author's leave; `ATTRIBUTION.md`). An edit list whose count runs past its atom or
  exceeds `MAX_EDITS` (65 536) is not applied; mapped frames are capped at `MAX_SAMPLES`; every
  hostile table takes the grid or the stored times, never a panic or a hang (fuzzed).
- **Every path numbers frames by it**: DXV and HAP decode frame `n` from `sample_of_frame(n)`;
  `MediaInfo::frames` / `rate` are the timing's (served frames, exact rate) for every movie;
  `FrameSource::timing()` and `NativeDecoder::timing()` (new, defaulted) hand it out; LMBD,
  sequences and stills give their grid.
- **Native (Apple island)**: `NativeReader` takes its frames, count and exact-seek rule from core's
  timing of the same file (the grid of Swift's rules over AVFoundation's own timing only where core
  cannot parse the file — fragmented MP4). AVAssetReader serves exactly those starts (measured).
  Fixed: the four real clips that seeked one frame off on 0.8.0 / 0.9.0 (the grid of
  `minFrameDuration`, the SHORTEST sample: 19 / 600 or 23 / 600) and the H.264 clip counted 753 frames
  of which AVFoundation serves 751 — all now pass `verify --block-path exact`.
- **Changed meaning** (same fields): `VideoTrack::frame_rate()` is the timing's rate (was timescale /
  first `stts` delta); `NativeInfo::frame_count` is the frames served and `frame_duration` one period
  at the exact rate (were duration / `minFrameDuration` and `minFrameDuration`).
  `VideoTrack::frame_count()` stays the number of samples in the table.
- **Cross-test** against Swift FrameTiming (a probe built from glance's own source,
  `scripts/swift-frametiming-probe.swift`; comparer `scripts/crosstest-frame-timing.py`; example
  `frame_times`): rate, rule, count and every frame start equal on all 168 movies of the test folder
  that either side opens (6 open on neither), Glance's 11 frame-timing fixtures and the 5 new ones.
- **Fixtures** (ours, CC0, `scripts/make-edit-list-fixtures.swift`, AVFoundation): an empty + trimming
  edit on DXV, empty / copied / repeating edits on HAP (17 frames from 14 samples), a speed edit,
  H.264 with B-frames and a trim, ProRes 4444 on jittered timing.

## 0.9.0 — 2026-11-14

**The probe opens files as Swift Glance does; BC7 on the exact path; the MediaInfo gaps** (W2: the
eight findings of glance-core C1 as Cowork decided them, and item 6 of the Glance family's needs).
Every change to the API is an addition.

- **Device limit** (`dxvkit-plus-wgpu`): `Gpu::headless` / `with_adapter` ask for the adapter's
  largest 2D texture up to `MAX_EDGE` (16384 on Apple M5 Max; wgpu's default is 8192). A frame larger
  than the device holds is `GpuError::Unsupported` with the numbers — from `render`, every upload,
  `render_native` and `create_bc_texture*` — never a wgpu validation error with `Ok` and an invalid
  texture; new `check_device_size`. The Apple island's imports refuse it the same way.
- **Track choice**: Swift Glance's order — the first DXV track anywhere; else HAP only when the first
  video track is HAP; else the platform backend. `ImportOptions::track` opens a chosen video track
  (index in file order); `MediaInfo::track` says which plays and `source::open` opens it.
- **A cut-off track keeps its whole samples**: a sample past the end of the file stays in the table
  and fails when read (`Movie::read_sample`: `Corrupt`, nothing allocated), DXV and HAP alike —
  Swift Glance's behaviour (DXVKit's C demuxer refuses the track). A uniform sample size may not
  claim more samples than the file has bytes.
- **Content before name**: LMBD by its magic, movies by their atoms, PNG by its signature; the
  extension only where the content says nothing. A HAP movie named `.png` or `.lmbd` is HAP.
- **Damaged containers**: damage is per track (`Movie::damaged`, `DamagedTrack`,
  `Movie::open_all`); a movie our parser cannot read — a fragmented MP4, whose `moov` has empty
  sample tables — goes to the platform backend unless a DXV or HAP track was identified in it.
  Verified on a real fragmented MP4 written by AVFoundation (new CC0 fixture
  `tests/fixtures/frag_h264.mp4`, generator `scripts/make-fragmented-mp4.swift`).
- **BC7 on `BlockPath::Exact`**: HAP R and LMB7 frames (as planes) upload as `Rgba32Uint` texels and
  `BC_EXACT_WGSL` mode 4 decodes them, `core::bc7::bc7_block` line for line, so reserved-mode blocks
  (first byte 0, which no encoder writes) are transparent black on every GPU — GitHub's virtual Metal
  GPU decodes them as opaque black in hardware. The sampled path keeps the hardware decode and its
  `direct_view`; on the exact path BC7 frames have none. Proof: the exactness sweep (now 10 variants;
  BC7 with every mode forced in turn and reserved blocks, 1x1 ... 3840x2160), every BC7 fixture frame
  (HAP R + five LMB7 files), a frame of reserved blocks, the flipped-bit control: max 0. Cost: about
  210-225 µs per 1080p pass against 36-56 µs sampled (`docs/data/w2-bc7-convert-cost-m5max.jsonl`).
- **MediaInfo** (appended; `MediaInfo` now implements `Default`): `track`; `dxv_variant` (the first
  packet's `dxv::Variant`); `alpha` (`StatedAlpha`: `None` 0, `Straight` 1, `Premultiplied` 2,
  `Unstated` 3 — HAP / LMBD / PNG straight, DXV with alpha unstated, native clips as their format
  description says); `codec_name`, `container_name`. `NativeInfo::alpha` (+ `Default`): the Apple
  island reads it from the format description with Swift Glance's rule.
- **`core::names`**: `codec_name` (Swift Glance's table + `Hap7` "HAP R", `HapH` "HAP HDR"),
  `codec_label`, `container_name`, `unsupported_message` (Swift Glance's "<codec> in <CONTAINER> is
  not supported" line, Matroska included). **`container::first_video_fourcc(_in)`**: the first video
  track's FourCC from atom headers alone, for files whose tables are beyond reading.
- **Apple targets**: `x86_64-apple-darwin` builds and its CLI runs under Rosetta (verify on the exact
  path max 0); its binaries must target macOS ≥ 10.14.4 or they do not load (rustc's default 10.12
  links `@rpath/libswiftCoreMedia.dylib`), so `.cargo/config.toml` sets `MACOSX_DEPLOYMENT_TARGET =
  11.0`. `dxvkit-plus-apple` now compiles its decoder for `aarch64-apple-ios` and links there
  (`IPHONEOS_DEPLOYMENT_TARGET = 15.0`; with none set the link fails on libzstd built for the SDK's
version); not run on a device.
- Fuzzer: also `first_video_fourcc_in`, damaged tracks and reads past the end. Manifests: the
  `homepage` field (equal to `repository`) is gone (cargo 1.100 warns on it).

## 0.8.0 — 2026-11-14

**The exact path** (W1 of the Glance family's needs): a second way for `dxvkit-plus-wgpu` to turn
BC1 / BC3 / BC4 frames into pixels, bit-exact with the CPU decode. The default path, its output and
every file format are unchanged.

- **`BlockPath`** (`dxvkit-plus-wgpu`, `#[repr(u32)]`: `Sampled` = 0, the default; `Exact` = 1), chosen
  per renderer: `FrameRenderer::with_path(device, path)`, `set_path`, `path`. `FrameRenderer::new` is
  the sampled path as before; its output is byte-identical to 0.7.1's (checked on three real 1080p
  clips).
- **`BlockPath::Exact`**: the blocks upload as integer texels (one `Rg32Uint` texel per 8-byte
  block, one `Rgba32Uint` per 16-byte block — the same bytes and rows as the BC upload) and the new
  `BC_EXACT_WGSL` decodes them with the CPU decoders' integer arithmetic: BC1 and BC3 colour, BC3 /
  BC4 alpha (DXVKit's truncating convention), un-premultiply, and HAP Q's scaled YCoCg from the exact
  palettes. Covers DXV DXT1 / DXT5 / legacy DXT (straight and premultiplied) and HAP Hap1 / Hap5 /
  HapY / HapM / HapA, through every upload route (`upload`, `upload_staged`, `upload_from_stage`).
  Such frames have no `direct_view`. DXV High Quality, BC7, LMBX and RGBA8 were already exact and
  take the same route on both paths; HAP HDR is always sampled.
- **Proof** (`crates/dxvkit-plus-wgpu/tests/exact.rs`, Metal): GPU read-back equals
  `Decoded::to_rgba`, max 0 on all four channels, on every frame of the committed fixtures and
  vectors (63 file / alpha-mode rows, 488 frames; 348 of them BC1 / BC3 / BC4 frames, the other 140
  DXV High Quality) and on movies the test writes from random blocks
  for each of the 9 variants (+ the 2 premultiplied readings) at 1x1, 2x2, 3x3, 4x4, 5x7, 15x9,
  17x33, 1920x1080 and 3840x2160 (99 rows). Written first and run on 0.7.1, where it failed on 93 of
  the 99 and 35 of the 63 (`docs/data/w1-exact-path-red-v0.7.1.txt`). One flipped bit in one block
  fails it, for every variant. Also 0 on seven of Amrit's real clips, every frame (1 272; the DXT5
  clip's 300 again read premultiplied) (`dxvkit-plus verify --block-path exact`; 1080p HapM / HapY /
  Hap1 / Hap5 / DXT1 / DXT5 and a 2160p HapM). "Every size" means every size tested.
- **HAP Q on the CPU is now exact integer arithmetic** (`hap::ycocg_scaled_exact`;
  `bc::bc3_block_exact` returns whole thirds and 35ths as `u16`; `hap::ycocg_scaled_to_rgb_f` is
  gone). The `f64` transform rounded exact halves down some of the time — 574 662 of 200 000 000
  random texels — which no shader can reproduce. `Decoded::to_rgba` of HapY / HapM frames is 1
  higher in one or more channels on those texels: 2.1% of the fixtures' texels, 7.0% of a real
  1080p clip's.
- **Cost** (release, Mac17,6 Apple M5 Max, Resolume Arena running on the same GPU): the conversion
  pass per 1080p layer takes 30-48 µs sampled, 50-73 µs exact (HAP Q 84-93 µs); 16 layers 0.5-0.8 ms
  per step sampled, 0.8-1.5 ms exact (wall time from submission to the GPU being done, 64 passes per
  submission: an upper bound on GPU time).
  A pipelined player that converts every layer runs at the same speed on both paths within the
  run-to-run spread (median of exact / sampled over 18 clip and layer-count cases 1.04, range
  0.70-1.25; 5 rounds); what the exact path costs is `direct_view`: 16 layers of plain BC1 / BC3
  frames sampled directly (`pipelined2_direct`) run at 1792 steps/s (Hap1), 1006 (Hap5), 1279 (DXT1)
  and 671 (DXT5) against 925, 706, 884 and 611 for the same variant on the exact path.
- **CLI**: `--block-path sampled|exact` for `decode`, `bench` and `verify` (rows carry
  `block_path`); with `exact`, `verify` allows nothing between CPU and GPU, colour under alpha 0
  included. On the sampled path `verify` now allows HAP Q 3/255 (was 2): 0.7.1 itself measures 3 on
  two real 1080p HAP Q clips on this Mac.
- The conversion shaders (`BC_EXACT_WGSL`, `DXV_HQ_WGSL` — now exported — and `CONVERT_WGSL`) are
  validated by naga and translated to MSL and HLSL in the test suite. Nothing has run on D3D12 or
  Vulkan yet; D3D12 runs at the Windows wave.
- `examples/convert_cost.rs` (wall time of the conversion pass per path, the GPU waited for).
- Lints: clippy 1.99's new `chunks_exact_to_as_chunks` is allowed (59 sites that predate it).

## 0.7.1 — 2026-10-14

LMBX **encoder** improvement (W11, from W10's exploration). The bitstream (v3) and every decoder are
unchanged: 0.7.0 decodes 0.7.1's files bit-exactly (CPU and GPU, checked against the v0.7.0 tag).

- **Rate-distortion quantiser steps** (`LmbxParams::rd_steps`, default on; `--rd-steps on|off`). In
  4:4:4 frames with tile modes, each 8x8 block of a DCT tile takes, of the AC-energy rule's step and
  the one either side, the step of least `J` (AC error over every plane with v3's weights + lambda x
  AC bits), re-chosen on every RDO pass; the colour guard runs on the result. Tiles of at most 64
  colours and 4:2:2 frames keep 0.7.0's steps. Deterministic at any thread count.
- At LMB7's bytes (shipped rate control): real detail shown 54.86 -> 55.58 dB, real alpha 55.32 ->
  55.79, glow 42.99 -> 43.31, detail card 21.00 -> 21.60; graphics, graphics with alpha and film
  grain byte-identical; synthetic alpha -0.06 dB at 0.7% fewer bytes. Colour guard holds (worst
  flat-region error 0.00-0.01). Reproduces W10's control-arm numbers exactly
  (`docs/data/w11-lmbx-quality.txt`).
- Encode time per 1080p frame +4% (real detail) to +6-10% (glow).
- Rate control (`encode_frame_to_size`) with RD steps keeps bisecting to 1/64 while its best frame
  is more than 3% under the budget (the step rule's walls); with `--rd-steps off` it is 0.7.0's.
- The two 4:4:4 plasma vectors' re-encode hashes are re-pinned (the committed vectors are
  unchanged); every graphics vector re-encodes byte-identically.
- Not adopted: adaptive transform sizes (8/16/32, a v4 prototype on branch `w10-explore`): +0.0 to
  +0.07 dB on real footage over these steps, for +17-24% GPU decode time. BC7 tiles stay parked on
  `w9-explore`.
- `examples/lmbx_quality.rs`: `ladder` command and `rule` arm.

## 0.7.0 — 2026-10-13

**LMBX bitstream v3** (W7 explored it, W8 made it fast and froze it; decision LMBX-D4: Amrit chose
"speed recovery" — ship v3 after recovering its GPU decode speed before the freeze). Versions 1 and 2
are frozen and still decode bit-exact (every v1 and v2 vector); LMB7 is unchanged (byte-identical).

- Bitstream v3 (`docs/LMBD.md` §11.6a, normative): context-coded palette indices (copy-left,
  copy-above or a literal, eight contexts, 10-bit tables); exact palettes of up to 64 colours (lossy
  ones up to 16); **edge alpha** — a residual per pixel of partial alpha makes anti-aliased edges
  exact; **quad tiles** — four 16x16 sub-tiles, flat or palette each; DCT colour with an **alpha
  palette**. A direct tile's payload is its stream 0 (as in v2).
- Graphics with alpha: lossless at LMB7's bytes (960x540 card 4.4 KB against LMB7's 5.2 KB; the
  1080p eye clip 6.5 KB/frame against 9.4 KB); LMB7's quality at 3.7 KB (0.6.1 needed 6.4 KB).
  Opaque graphics lossless at 5.2 KB (LMB7 5.8 KB). Real alpha +0.1 dB, synthetic alpha +0.5 dB
  shown, grain equal, glow and detail within 0.06 dB of 0.6.1 / 0.03 dB of the W7 prototype
  (`docs/data/w8-lmbx-v3-quality.txt`).
- GPU decode (`dxvkit-plus-wgpu`): profiled with Metal System Trace before the freeze
  (`docs/data/w8-lmbx-v3-profile.txt`). The prototype was 21-40% slower than 0.6.1; v3 itself adds
  nothing to DCT tiles. The CPU now builds a tile list from the mode map; one entropy dispatch runs
  DCT streams and direct tiles in separate workgroups (one direct tile every 8 lanes: a SIMD group
  of palette decodes serialised on memory), with one-word index-table slots, word-cached rANS reads
  and word reads of direct colours. 16 x 1080p glow 59-63 steps/s (0.6.1 61), 4 x 4K Shroomies
  116 (108), 4 x 4K graphics 140 (146), 16 x 1080p graphics 120-121 (142; the context-coded palette
  decode's own cost). GPU == CPU bit-exact on every vector, 96 encoded and 288 hostile v3 frames.
- Encoder (`dxvkit-plus-lmbd-enc`): writes v3 whenever tile modes are on (`--modes dct` still
  writes v1); `LmbxParams::alpha_palette`; deterministic at any thread count. The v2 writer is gone.
- Dropped from the W7 prototype after measurement: escape colours, direct colour with a DCT alpha
  plane, visibility-weighted alpha, lossy palettes above 16 colours, BC7 tiles (README roadmap).
  Rejected in W8: row-run symbols, a row-start context, index tables in workgroup memory.
- Five CC0 v3 conformance vectors (one hand-built: quad tiles with edge alpha); the re-encode
  hashes of the v2 vectors now pin v3 files. Fuzzing 600 s over the v1-v3 vectors: 0 crashes.
- Tools: `examples/lmbx_passes.rs` (per-pass GPU time), `examples/lmbx_quality.rs` (quality at a
  byte budget), `examples/lmbx_v3_quad_edge.rs` (the hand-built vector).

## 0.6.1 — 2026-10-12

Regression fix (W6b): LMBX shifted colours on the flat-graphics eye clips where LMB7 did not.
Encoder only — the bitstream stays v2, the decoder (CPU and GPU) is unchanged, and every v1 and v2
vector decodes bit-exact as before. Diagnosis, per-colour tables and A/B in
`docs/data/w6b-lmbx-colour.txt`.

- Proven causes (each with a falsifying measurement; the writer, the container and the decoder
  were ruled out — our decode, the eye .mov read back through AVFoundation and Arena's own preview
  agree to the code value):
  - **Forward YCoCg-R scale.** The encoder lifted in code values and scaled by 4; the decoder
    inverts in quarter units, where the floors do not scale. Every colour with odd `R - B` and odd
    `G - t` — 4,194,304 of 16,777,216, a quarter — decoded 1 low in R and B at any quality. The
    encoder now uses the decoder's own quarter-unit forward: 0 of 16,777,216 wrong.
  - **DC lattice at coarse steps.** A block's DC is a residual from the previous reconstructed DC at
    step `dc_step(q)`, so a flat block lands on a lattice of `q / 8` code values. The 0.5.0 (v1) eye
    arm, starved at its rate floor (q 96, chroma 154), moved flat fields by up to 12 code values;
    the lattice predicts every flat colour's decoded value exactly (9 of 9).
  - **v2 mode decision.** The rate-distortion choice coded a gradient's 32x32 tiles as flat tiles:
    32-row stripes, rows off by up to 7 code values in R, at a good PSNR. On the small card the
    lossy palettes also pulled white 1.7 low (Lloyd centroids dragged by anti-aliased edges).
- `dxvkit-plus-lmbd-enc::lmbx`: the exact forward transform; a **colour guard**
  (`LmbxParams::colour_tol`, default 1 code value, LMB7's own worst on the card being 1.02): smooth
  DCT blocks take a finer step only where their DC would decode off their colour (exact integer
  check, in stream order with every plane's DC chain); flat and lossy-palette tiles that move a
  region (a colour filling at least 16 uniform 2x2 cells) beyond the tolerance are not candidates;
  lossy palettes seed with the regions, move a region-holding centroid to the regions' mean only,
  and are offered for tiles of at most 16 colours too. CLI `encode-lmbd --colour-tol T|off`.
- Measured at LMB7's bytes per frame (Mac Studio): graphics card 45.35 dB (0.6.0 38.41, LMB7
  45.50), every flat region within 0.02 code values (0.6.0 1.81, LMB7 1.00); with alpha 43.77 dB
  shown (0.6.0 35.92, LMB7 46.66); the 1080p graphics eye clip 60.0 dB mean over 60 frames (0.6.0
  51.2, LMB7 49.7), flat regions exact. Natural content equal or better: glow 43.06 (43.00), real
  alpha 48.66 / 55.35 / 50.39 (48.63 / 55.34 / 50.38), synthetic alpha +0.8, grain +1.5 (the
  transform fix), detail equal; 4:2:2 likewise.
- Tests: the DCT path reproduces flat colours exactly at quality 1 (both chroma modes); the colour
  guard keeps every flat region of the graphics card within 1 code value at a coarse quality (v2,
  both chroma modes, with and without alpha; DCT-only per flat block, its control without the guard
  off by more than 3). The committed vectors stay (decoder conformance); the identity test pins the
  0.6.1 encoder's re-encodings (`reencoded_sha256` in the sidecars) at 1, 3 and 8 threads.
- `scripts/mint-lmbx-vectors.sh` built only its example, not the CLI it runs (cargo builds just the
  example when `--example` is given): fixed.

## 0.6.0 — 2026-10-12

LMBX bitstream v2 (`docs/LMBD.md` §11, decision LMBX-D3): fixes the two weak spots 0.5.0 left — real
alpha footage and flat hard-edged graphics. v1 is frozen and still decodes bit-exact (its five
vectors unchanged); the encoder writes v2 by default.

- Bitstream v2: a palette-index rANS table and a **tile mode map** after the coefficient table —
  per 32x32 tile `0` DCT (v1's coding), `1` flat (one RGBA8 colour), `2` palette (up to 16 RGBA8
  colours and a rANS-coded, left-predicted index per pixel); and a stream directory of lengths
  instead of offsets (12% of a graphics frame once compressed). Direct tiles write the sample
  planes, so the 4:2:2 halo of a neighbouring DCT tile stays defined.
- `dxvkit-plus-core::lmbx`: decodes v1 and v2 (`TileMode`, `Frame::mode`, `direct_tile`,
  `FrameHeader::version`, `Sections::{palette_table, modes}`).
- `dxvkit-plus-wgpu`: v2 on the GPU, bit-exact with the CPU on every vector (every tile mode, both
  chroma modes) and on hostile frames with random tile modes; a third table workgroup turns the
  stream lengths into offsets; tiles stay independent.
- `dxvkit-plus-lmbd-enc::lmbx`: per-tile rate-distortion choice between DCT, flat, exact palette and
  lossy palettes (2/4/8/16 most frequent colours, Lloyd-refined); `LmbxParams::{flat, palette,
  palette_lossy}` (on by default; all off writes v1); `stored_size`, `frame_payload` (Zstandard
  frames when smaller; rate control counts the stored size).
- CLI: `encode-lmbd --profile lmbx` writes v2 and Zstandard frames by default; `--modes
  dct|flat,palette,lossy`, `--compressor zstd|none`; `decode --float` (LMBX); `gen-pattern
  --graphics [--alpha]` (a CC0 flat-graphics card: UI bars, buttons, text, logo, gradient);
  `compare` reports PSNR of RGB as shown (premultiplied).
- Four new CC0 v2 conformance vectors (`lmbx_v2_*`), with the normative output hashes; the encoder
  re-creates all nine byte for byte at 1, 3 and 8 threads.
- `--example lmbx_diag`: error by alpha class, bytes by section, plane, tile class and tile mode.
- Measured (Mac Studio, `docs/data/w6-lmbx-v2-ab.txt`; at LMB7's bytes per frame): real alpha
  48.21 dB RGB / 55.20 shown / 50.2 alpha against LMB7's 46.85 / 52.51 / 45.0 (v1: 45.49 / 52.37 /
  48.1); glow 43.00 (v1 41.97, LMB7 41.40); a flat graphics card 38.41 dB at 5.7 KB against LMB7's
  45.50 at 5.8 KB, equal quality at +14% bytes (v1: a 25 KB floor at 27.8 dB); with alpha +23%;
  noise-like detail +3.0 dB over v1.
- Built, measured and removed (ADD then prune; numbers in the data file): premultiplied-colour
  coding, an alpha quantiser ratio, alpha-aware colour fill and visibility-weighted RDO,
  alpha-weighted direct-mode distortion, lossless (MED) tiles, copy tiles, palettes of 4 or 8.
  The chroma default stays 4:4:4 (better on both real clips).
- Decode speed (Mac Studio, v2 files, Arena running; `docs/data/w6-lmbx-v2-speed-macstudio.jsonl`):
  16 x 1080p 67-70 steps/s (4:4:4) / 79-82 (4:2:2) on Amrit's glow and alpha clips, 154-157 on the
  graphics card; 4 x 4K 8.3-8.5 ms (4:4:4) / 7.4 ms (4:2:2) per step. Found and fixed before
  release: palette tiles were expanded by one GPU invocation each, which put a whole 32x32 tile on
  the critical path (+42% GPU time on the glow clip from four palette tiles a frame); the
  expansion now runs per 8x8 block in the IDCT pass (v2 within 4% of v1 on the same frames). The
  encoder's tile-mode search runs tile-parallel (5x faster encodes).
- Eye-test arms (`docs/data/w6-lmbx-eye-arms.txt`, 60 frames 1080p at LMB7's size): glow v2 42.0-43.6
  dB vs LMB7 41.4-41.6; real alpha v2 RGB 42.8-44.1 / shown 48.8-50.4 / alpha 44.1-45.4 vs LMB7
  43.2-43.8 / 49.1-50.1 / 42.4-43.1 (v1: 39.4-40.2 / 45.9-47.0); a 1080p graphics card v2 47.3-50.9
  dB vs LMB7 49.4-49.7 (v1: 30.3 at 8x the bytes).

## 0.5.0 — 2026-10-11

LMBX: LMBD profile `0x10`, frozen as bitstream v1 (`docs/LMBD.md` §11). Additions; one
`PixelFormat` variant and one `Shading` variant are new.

- `dxvkit-plus-core::lmbx`: the normative reference decoder. YCoCg-R, 8x8 DCT with an exactly
  specified integer inverse (LMBX-D1), per-block quantisers (a raw 4-bit map), rANS with one
  independent stream per plane of every 32x32 tile, DC predicted within each stream, chroma
  4:2:2-halo or 4:4:4 (LMBX-D2), optional alpha, any frame size. Output: RGBA in quarter code
  values (10 bits); 8-bit `(v + 2) >> 2`. Every input that passes validation has one defined
  result (short streams read zeros; renormalisation is bounded), so decoders agree bit for bit.
- LMBD container: profile `0x10` with texture format `0x11`; the never-frozen prototype (texture
  format `0x10`, bitstream "LMXS") is refused as `Unsupported`. `Header::new_lmbx`.
- `source`: LMBX files open as `SourceKind::Lmbd` with codec `LMBX`; a frame is its bitstream
  (`PixelFormat::LmbxBitstream`, `Shading::Lmbx`), validated on the CPU and decoded on the GPU.
- `dxvkit-plus-wgpu`: `FrameRenderer` decodes LMBX with compute passes (table expansion, one
  invocation per stream for rANS, one per 8x8 block for the IDCT as generated straight-line WGSL)
  and a fragment pass for chroma and colour; only the bitstream is uploaded (`write_buffer` or
  the staging belt). Bit-exact with the CPU on every conformance frame and on hostile frames.
- `dxvkit-plus-lmbd-enc::lmbx`: the encoder, from Amrit's B1d prototype (per-block quantiser from AC
  energy, deadzone, RDOQ with an end-of-block trellis, low-frequency protection), with rate
  control (`encode_frame_to_size`), deterministic at any thread count; `float_reference_rgba8`
  (the prototypes' float decoder, for measuring LMBX-D1).
- CLI: `encode-lmbd --profile lmbx [--chroma 422halo|444] [--quality Q | --frame-bytes N]`;
  `compare --float`; `bench` adds CPU LMBX decode measures.
- Five CC0 conformance vectors (`tests/fixtures/lmbx_*.lmbd`, `scripts/mint-lmbx-vectors.sh`) with
  the normative output hashes; `--example lmbx_hashes`; fuzz target `lmbx`.
- Fixed: a chroma step below 2 could not represent chroma DC (now at least 2; a DC step of at least
  2 / 4 bounds DC residuals) — found by measurement before the freeze.
- Measured (Mac Studio; `docs/data/w5-*`): the integer transform costs nothing measurable (float
  decode of the same bitstreams: equal or lower PSNR in every row, SSIM within 0.001). At LMB7's
  size, LMBX gains 4.8 dB on gradients over black, 6.9 dB on film grain, 5.9 dB on synthetic alpha,
  0.6 dB on Amrit's glow footage, and loses on hard-edged flat graphics and 1.4 dB on his
  real-alpha footage. GPU decode: 16 x 1080p at 93 (4:2:2) / 74 (4:4:4) steps per second, a 4K
  frame in 1.9 / 2.5 ms; 4:4:4 is the encoder default by measurement (better on both real clips),
  pending Amrit's eye. 32x32 tiles: +3.5% bytes for 2.2-2.4x faster decode than 64x64 (measured).
  DC prediction: 6-28% fewer bytes at equal quality. Fuzz: 600 s, 6.09 M execs, 0 crashes.

## 0.4.0 — 2026-10-11

DXV decodes. Additions, plus two enum variants and one `ImportOptions` field (below).

- `dxvkit-plus-core::dxv`: DXV decode, every variant — DXV3 `DXT1` (BC1), `DXT5` (BC3), `YCG6`
  (Y BC4 + CoCg BC5), `YG10` (Y + A BC5 + CoCg BC5), stored payloads, legacy DXV1/2 `DXDI` (LZF) —
  to block streams. A safe-Rust port of DXVKit 1.0.0's C decoder (Amrit's MIT library), carried over
  from Loombda-rs. Bit-exact on DXVKit's 334 test vectors (366 block streams, 287 RGBA, 47 rejects;
  `DXVKIT_DIR`) and against the C core on every frame of the fixtures and committed vectors
  (`DXVTOOL`). The MIT subset of the vectors (74 rows, synthetic content) and four CC0 DXV tile
  fixtures are committed.
- `source`: DXV movies open (`SourceKind::Dxv` now decodes; `FrameSource::layout` from the first
  packet, so `decode_into` and staging work); `AlphaMode` (`Straight` default — Resolume Alley's
  convention — or `Premultiplied`, un-premultiplied on output) as `ImportOptions::alpha_mode`;
  `Shading::DxvYcocg { alpha, premultiplied }` and `Shading::RgbaPremultiplied`;
  `bc::unpremul`; `MediaError::Dxv` (code 12). `planes_to_rgba` now strides by the plane's own
  width (DXV planes are coded to 16).
- `dxvkit-plus-wgpu`: DXV High Quality converts in its own pass (`DXV_HQ_WGSL`): the BC4 / BC5
  blocks upload as integer texels and the shader decodes the exact palettes and DXVKit's YCoCg
  folding in integers — bit-exact with the CPU on every vector frame (the fixed-function BC4
  decode was up to 5/255 off). Premultiplied colour un-premultiplies in integers (flag 4). DXT1 /
  DXT5 (straight) qualify for `direct_view`.
- CLI: `--alpha-mode straight|premultiplied`; `probe` prints `dxv_variant` and `alpha_mode`;
  `verify` tolerances: DXV High Quality exact, DXT1 / DXT5 2/255 (fixed-function BC vs DXVKit's
  truncating convention, DXVKit spec 8.1; premultiplied compared as shown).
- Fuzz: `--example fuzz -- 600 8 dxv` (DXV packets and movies; with `DXVKIT_DIR`, DXVKit's full
  vector streams join the corpus).
- P1-1 carried over (Loombda-rs W3): on a 512x256 straight-alpha card encoded by DXVKit, ours =
  the C core (0) for DXT5 and YG10; premultiplied mode vs ffmpeg's DXT5 decode as shown: 1.9/255
  (CPU), 2.6/255 (GPU). `docs/data/w4-p11-dxv-alpha.json`.
- 16 layers of 1080p DXV on the Mac Studio (glenc-cli clips, Arena running), steps per second,
  pipelined + direct, two rounds: DXT1 832 · 722, DXT5 358 · 279, YCG6 429 · 392, YG10 269 · 270;
  decode-into-staging latency p50 2.7-10 ms. `docs/data/w4-dxv-layers-macstudio.jsonl`.
- Fuzz: 600 s, 8 threads, DXV corpus 374, 27.0 M execs, 0 crashes, 0 hangs
  (`docs/data/fuzz-dxv-600s.txt`).

## 0.3.1 — 2026-10-11

- `dxvkit-plus verify`: the HAP Q (HapY, HapM) CPU-vs-GPU tolerance is 2/255, the project's stated
  HAP Q tolerance (it was 1, so the 1080p HAP Q plasma clip, CPU vs GPU 2/255, failed). Other HAP
  stays 1/255; LMBD and native frames stay exact. Pinned by a unit test.

## 0.3.0 — 2026-10-11

Getting decoded frames onto the GPU is fast. API additions only; nothing removed or changed.

- Diagnosis (Metal System Trace, wgpu timestamp queries, microbenchmarks): wgpu's
  `Queue::write_texture` allocates a new staging buffer per call — 2.8 of the 3.45 ms it took to
  upload 16 1080p BC7 frames — and the GPU sat mostly idle while the CPU staged, uploaded and waited.
- `dxvkit-plus-wgpu`: `FrameRenderer::upload` + `encode_convert` (the two halves of `render`, so many
  layers share one submission; optional timestamp writes on the conversion pass);
  `FrameRenderer::upload_staged` (persistent `StagingBelt` + `copy_buffer_to_texture`);
  `Uploader` (staging belt + at most `depth` submissions in flight, no device-wide wait;
  `stage`, `submit`, `wait_for`); `StagedFrame` (mapped staging for one frame, `Send`, a
  `PlaneSink`) + `FrameRenderer::upload_from_stage`; `FrameRenderer::direct_view` / `DirectView`
  (sample LMB7, HAP R / RGBA / RGB as stored, skipping the conversion pass; exact);
  `GpuError::code()` (pinned). `Gpu::with_adapter` also requests `TIMESTAMP_QUERY` when available.
- `dxvkit-plus-core`: `FrameSource::layout` (a block source's fixed frame shape: `FrameLayout`,
  `PlaneLayout`) and `FrameSource::decode_into` into a `PlaneSink` (default: decode, then write each
  plane; LMBD streams chunk by chunk through a reused buffer: `lmbd::decode_payload_into`,
  `LmbdFile::decode_frame_into`).
- Every new path produces exactly the pixels of `render`: GPU tests on every HAP fixture and LMBD
  vector frame; `dxvkit-plus verify` now checks the staged, decode-into and direct paths against
  the render on every frame (0 difference on all fixtures and four 1080p clips, 164 frames).
- 16 layers of 1080p on the Mac Studio, steps per second, 0.2.1 → 0.3.0 (pipelined + direct):
  LMBD λ 1 132 → 463-516, HAP 163-202 → 692-939, HAP Q 116-139 → 259-273 (pipelined). Decoding into
  staging: 16-layer LMBD latency 3.5 ms p50 (0.2.1 step: 7.5).
- `dxvkit-plus bench --layers N`: `--layers-only`, `--variants` (`per_layer`, `batched`, `staged`,
  `pipelined2`, `pipelined3`, `pipelined2_direct`, `into2`, `into2_direct`), a per-bucket breakdown
  (decode, upload, encode, submit, GPU wait, GPU conversion time from timestamps), sustained
  throughput and decode-to-texture latency.
- Fuzz: the LMBD target also runs `decode_frame_into` through a contract-checking sink and compares
  it with `decode_frame`.

## 0.2.1 — 2026-10-11

LMBD decodes with libzstd by default; the pure-Rust decoder stays as a feature.

- `dxvkit-plus-core`: features `zstd-c` (default: libzstd 1.5.7, the standard C library, bundled)
  and `zstd-rust` (`ruzstd`, pure Rust) pick the Zstd decode backend for LMBD chunks; `zstd-c` wins
  when both are on, and neither is a compile error. Chunks decompress straight into the frame
  buffer either way. No public API change; errors are still `MediaError::Lmbd`.
- Every crate that uses the core forwards both features; the workspace now depends on its own
  crates with default features off, so `--no-default-features --features zstd-rust` switches the
  whole build.
- Both backends decode every LMBD vector frame (13/13, equal to the original decoder) and 44 1080p
  frames to identical RGBA. 16 layers of 1080p LMB7 (λ 1, 8 chunks), Mac Studio: decode-all p50
  3.30 ms with libzstd vs 11.30 ms with `ruzstd`; λ 0: 2.76 vs 8.79 ms.
- `dxvkit-plus` CLI: `probe` and `bench` print `zstd_backend` (`libzstd` or `ruzstd`) for LMBD.
- Notices: `LICENSES/libzstd-BSD-3-Clause.txt`, `LICENSES/zstd-rs-BSD-3-Clause.txt` (the encoder
  has linked libzstd since 0.2.0; its notice was missing). The `zstd` crates are BSD-3-Clause, not
  MIT as a 0.2.0 comment said.

## 0.2.0 — 2026-10-11

LMBD, our own GPU codec (BC7 + rate-distortion optimisation + Zstd), encoder and decoder.

- `dxvkit-plus-core`: the `lmbd` module — read (validated, hostile-input safe, chunks decompress in
  parallel with the pure-Rust `ruzstd`) and write the LMBD v1 container, profile LMB7;
  `SourceKind::Lmbd` (= 5) through `source::probe` / `open`, decoding to one BC7 plane;
  `MediaError::Lmbd` (code 11). Files written by the original C encoder decode bit-exact (five
  compatibility vectors in `tests/fixtures/lmbd_*.lmbd`).
- `dxvkit-plus-lmbd-enc` (new): the LMBD encoder — a faithful Rust port of bc7enc_rdo's 4-mode BC7
  encoder and RDO pass (MIT), reproducing the original's fused multiply-adds, + libzstd level 9.
  Writes byte-identical files to the original encoder; frames encode in parallel.
- `dxvkit-plus-wgpu`: `LmbdTexture` (a BC7 texture with an sRGB view; the GPU decodes the blocks
  when it samples, bit-exact with the CPU), `FrameRenderer::render_view`,
  `create_bc_texture_with_views`.
- `dxvkit-plus` CLI: `encode-lmbd`, `compare` (PSNR / SSIM against a reference),
  `gen-pattern --alpha`; `verify` requires LMBD GPU == CPU exactly; `probe`, `decode`, `bench`
  accept `.lmbd`.
- Fuzzer: the LMBD reader is a target (`fuzz ... lmbd` runs it alone).
- Docs: `docs/LMBD.md` (the container and bitstream spec), LMBD vs HAP Q measurements.


## 0.1.0 — 2026-10-11

First public release.

- `dxvkit-plus-core`: QuickTime / MP4 demux with the `tmcd` timecode track; HAP decode for every
  variant (Hap1, Hap5, HapY, HapM, HapA, Hap7 / HAP R, HapH), Snappy and chunked frames (parallel);
  CPU block decoders (BC1, BC3, BC4, BC7) for CPU RGBA on request; a frame cache with read-ahead;
  an exact-time transport (loop, bounce, once, random frame; reverse and any speed; frame-exact
  seek, step, scrub, cues; beat and timecode sync); the platform `Backend` trait with a documented
  Windows (Media Foundation + DX12) stub. DXV files are recognised and probed; DXV decoding is on
  the roadmap.
- `dxvkit-plus-wgpu`: BC block uploads into BC textures on wgpu 30; WGSL conversion for HAP Q,
  alpha-only, HDR and 4:2:0 YCbCr.
- `dxvkit-plus-apple`: AVFoundation / VideoToolbox decode (H.264, HEVC, ProRes incl. 4444 alpha,
  MJPEG), frame-accurate, imported zero-copy into wgpu Metal textures (IOSurface and
  `CVMetalTextureCache` routes).
- `dxvkit-plus` CLI: `probe`, `decode`, `bench`, `verify`, `gen-pattern`.
