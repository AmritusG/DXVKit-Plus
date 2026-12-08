# DXVKit Plus

**Rust video for VJs: DXV, HAP, native OS codecs and the LMBD GPU codec, frame-exact, zero-copy into wgpu.**

DXVKit Plus plays video the way VJ software uses it: GPU-texture codecs (DXV, HAP, and our own LMBD)
decompressed to blocks and uploaded straight into BC textures, platform codecs (H.264, HEVC, ProRes, MJPEG)
decoded by the operating system's hardware decoder and imported into the GPU without a copy, a
QuickTime demuxer that reads the timecode track, and a frame-exact transport (loop, bounce,
reverse, any speed, seek, step, beat and timecode sync). Pure Rust where it can be, MIT-licensed,
no FFmpeg, GStreamer or libmpv.

> DXVKit Plus is an independent, clean-room project. It is not affiliated with or endorsed by
> Resolume or Vidvox; DXV and HAP are named only to describe compatibility.

This is release **0.11.0**: **audio tracks** — every sound track of a movie is described
(`MediaInfo::audio`), PCM in every common layout is read as `f32` with each frame's exact position
through the edit list, and AAC is decoded by the OS (AudioToolbox on macOS) with its priming
trimmed as AVFoundation trims it; on the test folder the samples equal what AVFoundation serves for
34 of its 37 audio tracks (the others: a cut-off file and FLAC, which neither reads, and one GlEnc
file whose wrapped 16.16 rate we read as its 96 kHz media rate). The transport now maps time to frame through a clip's real frame starts
([Audio](#audio-0110)). 0.10.0 was **container timing** — edit lists (`elst`) and composition offsets
(`ctts`) are applied, so frame `n` is the frame that really starts `n`-th, at its exact start, on
every path (DXV, HAP, LMBD, native) and the same frame Swift Glance's `FrameTiming` names `n`
(cross-tested on every movie of the test folder). Native clips count the frames the OS decoder
serves and no longer seek one frame off on jittered timing ([Frame timing](#frame-timing-0100)).
0.9.0: the **probe opens files the way Swift Glance does**, and the exact path
covers **BC7**. Which track of a movie plays follows Swift Glance's order (DXV first; HAP only when
it is the first video track; else the platform decoder), and a chosen track can be opened; the
content decides before the file name; a file cut off in its sample data plays up to the cut; a movie
our parser cannot read goes to the platform decoder unless it holds DXV or HAP (a fragmented MP4 is
read since 0.15.0: its `moof` fragments give the exact sample table); a
frame larger than the GPU's largest texture is an error value, and the device asks for the adapter's
own limit (16384, not wgpu's 8192). `MediaInfo` now says which track plays, the DXV variant, the
alpha the clip states and the display names for "<codec> in <CONTAINER> is not supported"
([Probing](#probing-and-routing-090)). On `BlockPath::Exact` BC7 (HAP R, LMB7) is decoded in the shader too, so the
exact path equals the CPU decode for every input on every GPU, hostile files included. The Apple
island builds for Intel Macs and for iOS. 0.8.0 was an **exact path** for the GPU. DXV DXT1 / DXT5 / legacy DXT and HAP
Hap1 / Hap5 / HapY / HapM / HapA frames can now be decoded in the conversion shader, from the blocks
uploaded as integer texels, **bit-exact with the CPU decode** — every channel of every texel, at
every tested size from 1x1 to 3840x2160 — instead of by the GPU's fixed-function BC decoder, which
is 1-3 code values off on Apple silicon. It is chosen per renderer (`BlockPath::Exact`); the default is the
sampled path, unchanged ([Exact path](#exact-path-080)). 0.7.1 was an LMBX **encoder** improvement — each 8x8 block's quantiser step is now
chosen by rate-distortion — that gains **+0.3 to +0.7 dB on real footage at the same bytes** (Amrit's
real-detail, real-alpha and glow clips at LMB7's size). The bitstream is unchanged (plain v3, which
0.7.0 decoders read bit-exactly), graphics files are byte-identical, and `--rd-steps off` gives
0.7.0's encoder. 0.7.0 was **LMBX bitstream v3** — context-coded palette indices, palettes of up to
64 colours, exact edge alpha and 16x16 quad tiles — codes graphics with alpha **losslessly in fewer
bytes than LMB7** (the 1080p eye clip at 69% of LMB7's size), and its GPU decode was made faster
before the format was frozen: natural footage decodes as fast as 0.6.1 or faster, graphics within
15% ([LMBX](#lmbx)). v1 and v2 files still decode bit-exact. 0.6.1 was an LMBX encoder fix for a
colour shift on flat graphics — an inexact
forward colour transform, flat colours landing on a coarse DC lattice, and gradients coded as flat
tiles — with a **colour guard** that holds every flat region within 1 code value; flat graphics now
match LMB7 at LMB7's size ([LMBX](#lmbx)). The bitstream and decoder are unchanged. 0.6.0 brought
**LMBX bitstream v2** — flat and palette tiles chosen per tile by rate-distortion, and Zstandard
frames — which lifts real-alpha footage past LMB7 at LMB7's size; v1 files still decode bit-exact.
0.5.0 added **LMBX**, the variable-rate profile of our LMBD codec — YCoCg, an
integer DCT and rANS, decoded on the GPU by compute shaders bit-exactly with the CPU, with a
frozen specification. 0.4.0 added **DXV**: it decodes — DXV3 Normal and High Quality, with and without alpha,
and legacy DXV1/2 — through a safe-Rust port of DXVKit's decoder that is bit-exact on DXVKit's 334
test vectors and against its C core; High Quality converts on the GPU bit-exactly with the CPU;
alpha reads as straight (Resolume Alley's convention, the default) or premultiplied, per clip
([DXV](#dxv)). 0.3.0 made getting decoded frames onto the GPU fast. Block frames go up
through persistent staging memory instead of a new buffer per upload, a pipelined player keeps the
GPU busy while the next frames decode (or decodes straight into GPU-visible memory), and frames
that are plain BC (LMBD, HAP R / RGBA / RGB) can be sampled as they are, skipping the conversion
pass. 16 layers of 1080p LMBD went from 132 to 463-516 steps per second on the Mac Studio, HAP from
163-202 to 692-939 ([numbers](#getting-frames-onto-the-gpu-030)). 0.2.0 added **LMBD**, our own GPU
codec — BC7 with rate-distortion optimisation, then Zstd, in a documented container
([`docs/LMBD.md`](docs/LMBD.md)) — and 0.2.1 decodes its Zstd chunks with libzstd by default.

## Codec support

| Format | Decode | Output | Notes |
|---|---|---|---|
| HAP (`Hap1`) | ✅ pure Rust | BC1 blocks | Snappy and chunked frames (chunks decompress in parallel); GPU: sampled ≤ 1/255 of the CPU, or exact |
| HAP Alpha (`Hap5`) | ✅ pure Rust | BC3 blocks | GPU: sampled ≤ 1/255, or exact |
| HAP Q (`HapY`) | ✅ pure Rust | BC3 scaled YCoCg → RGB in WGSL | GPU: sampled ≤ 3/255, or exact |
| HAP Q Alpha (`HapM`) | ✅ pure Rust | BC3 YCoCg + BC4 alpha | GPU: sampled ≤ 3/255, or exact |
| HAP Alpha-Only (`HapA`) | ✅ pure Rust | BC4 | GPU: sampled ≤ 1/255, or exact |
| HAP R (`Hap7`) | ✅ pure Rust | BC7 blocks | GPU: sampled (the GPU's BC7 decode, bit-exact on Apple M5 Max) or exact (decoded in the shader, 0.9.0) |
| HAP HDR (`HapH`) | ✅ pure Rust | BC6H blocks (unsigned and signed) | GPU only (no CPU BC6H decoder) |
| H.264, HEVC | ✅ macOS (VideoToolbox) | NV12 planes, zero-copy | WGSL BT.601 / 709 / 2020; fragmented MP4 (0.9.0 through the platform; 0.15.0 its fragments read for the sample table) |
| ProRes 422 / 4444 (alpha) | ✅ macOS | BGRA, zero-copy | |
| MJPEG | ✅ macOS | BGRA, zero-copy | |
| LMBD (`LMB7`: BC7 + RDO + Zstd) | ✅ Rust + libzstd (pure Rust with `zstd-rust`), **and encode** | BC7 blocks | chunks decompress in parallel; GPU decode bit-exact with the CPU (sampled or exact); both Zstd backends decode identically |
| LMBD (`LMBX`: YCoCg + integer DCT + rANS, variable rate; flat, palette and quad tiles, edge alpha) | ✅ pure Rust, **and encode** | the bitstream itself, decoded by WGSL compute | 4:2:2-halo or 4:4:4 chroma, optional alpha; GPU bit-exact with the CPU; frozen spec (v1, v2, v3) + conformance vectors |
| DXV3 Normal Quality (`DXT1`) | ✅ pure Rust | BC1 blocks | block-copy layer; bit-exact with DXVKit; GPU: sampled ≤ 2/255, or exact |
| DXV3 Normal Quality With Alpha (`DXT5`) | ✅ pure Rust | BC3 blocks | alpha straight (default) or premultiplied; GPU: sampled ≤ 2/255, or exact |
| DXV3 High Quality (`YCG6`) | ✅ pure Rust | Y BC4 + CoCg BC5 → RGB in WGSL, bit-exact with the CPU | FSE-coded opcode streams; the two sections decode in parallel |
| DXV3 High Quality With Alpha (`YG10`) | ✅ pure Rust | Y + A BC5 + CoCg BC5 → RGB in WGSL | |
| DXV1 / 2 (`DXDI`, LZF) | ✅ pure Rust | BC1 / BC3 blocks | GPU: sampled ≤ 2/255, or exact |
| Native codecs on Windows | 🔜 `Backend` stub | — | Media Foundation + DX12 import, designed |
| PNG stills / sequences | ✅ | RGBA8 | |

"GPU: sampled …, or exact": the two [block paths](#exact-path-080) of `dxvkit-plus-wgpu`. *Sampled*
(the default) is the GPU's own BC decode; the distance from the CPU decode is what was measured on
encoded footage on Apple M5 Max, not a guarantee (arbitrary blocks reach 3, HAP Q 6). *Exact*
(`BlockPath::Exact`) decodes the same blocks in the shader and equals the CPU decode. The other
rows are the same on both paths.

Every decode path is frame-accurate: frame `n` is exactly frame `n`, also after seeks (tested on
every frame of every fixture), and every error is a value — hostile files never panic (fuzzed).

## Crates

| Crate | What |
|---|---|
| [`dxvkit-plus-core`](crates/dxvkit-plus-core) | demux, DXV, HAP, the LMBD container (read and write), CPU block decoders, frame cache, transport, the platform `Backend` trait. `#![forbid(unsafe_code)]`, no GPU dependency. Links libzstd (C) for LMBD by default; pure Rust with the `zstd-rust` feature ([below](#zstd-decode-backend)). |
| [`dxvkit-plus-lmbd-enc`](crates/dxvkit-plus-lmbd-enc) | the LMBD encoder: 4-mode BC7 + rate-distortion optimisation (a faithful port of bc7enc_rdo) + Zstd. Byte-identical to the original LMBD encoder. |
| [`dxvkit-plus-enc`](crates/dxvkit-plus-enc) | the DXV3 (DXT1 / DXT5 / YCG6 / YG10) and HAP (Hap1 / Hap5 / HapY / HapA / HapM, chunked) encoders and their QuickTime writer (PCM audio, > 4 GiB files). Byte-identical to Swift GlEnc 1.6.2 for the same pixels (0.12.0). |
| [`dxvkit-plus-wgpu`](crates/dxvkit-plus-wgpu) | BC texture upload and WGSL conversion on wgpu 30, on two block paths (`BlockPath`: sampled — the GPU's BC decode — or exact — decoded in the shader, bit-exact with the CPU); persistent staging and pipelined submission (`Uploader`, `StagedFrame`), direct sampling of plain-BC frames (`DirectView`); `LmbdTexture` (GPU LMBD decode, with an sRGB view). |
| [`dxvkit-plus-apple`](crates/dxvkit-plus-apple) | macOS (Apple silicon and Intel; iOS builds): AVFoundation / VideoToolbox → IOSurface → wgpu Metal texture, zero-copy; since 0.12.0 also GlEnc's 32BGRA reader, s32le audio reader, AVAssetWriter writer (ProRes / H.264 / HEVC / MJPEG) and vImage scaler; since 0.13.0 MaCrate's track facts, plane-0 reader (BGRA / Y of 420v / 420f) and AVAssetImageGenerator picture grab. The only crate with `unsafe`. |
| [`dxvkit-plus-cli`](crates/dxvkit-plus-cli) | the `dxvkit-plus` command. |

See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) and [`docs/PROVENANCE.md`](docs/PROVENANCE.md).

## Quick start

Not on crates.io yet; depend on the git repository:

```toml
[dependencies]
dxvkit-plus-core = { git = "https://github.com/AmritusG/DXVKit-Plus", tag = "v0.9.0" }
dxvkit-plus-wgpu = { git = "https://github.com/AmritusG/DXVKit-Plus", tag = "v0.9.0" }
dxvkit-plus-apple = { git = "https://github.com/AmritusG/DXVKit-Plus", tag = "v0.9.0" } # macOS
# No C in the decoder: add `default-features = false, features = ["zstd-rust"]` to every
# DXVKit Plus crate you depend on (see "Zstd decode backend" below).
```

```rust
use dxvkit_plus_core::source::{self, Decoded, ImportOptions};
use dxvkit_plus_wgpu::{FrameRenderer, Gpu};
use std::sync::Arc;

let opts = ImportOptions { backend: Some(Arc::new(dxvkit_plus_apple::AppleBackend)), ..Default::default() };
let info = source::probe("clip.mov", &opts)?;           // codec, size, frames, exact rate, timecode
let mut clip = source::open(&info, &opts, true)?;
let gpu = Gpu::headless()?;
let mut renderer = FrameRenderer::new(&gpu.device);
let importer = dxvkit_plus_apple::surface::TextureCacheImporter::new(&gpu.device)?; // macOS, once per device
match clip.decode(42)? {
    d @ Decoded::Planes { .. } => { renderer.render(&gpu.device, &gpu.queue, &d)?; }  // HAP, LMBD: blocks → BC texture
    Decoded::Native(frame) => {                                                       // zero-copy import
        let planes = importer.import(&gpu.device, &frame)?;
        let textures: Vec<_> = planes.into_iter().map(|p| p.texture).collect();
        renderer.render_native(&gpu.device, &gpu.queue, &dxvkit_plus_wgpu::NativePlanes {
            textures: &textures, layout: frame.layout, matrix: frame.matrix, width: frame.width, height: frame.height,
        })?;
    }
}
let rgba_texture = renderer.output();                    // Rgba8Unorm, the clip's size
```

For playback, `cache::Player` decodes ahead on worker threads and `transport::Transport` says which
frame to show at each clock tick (exact integer time).

**Exact pictures (0.8.0).** `FrameRenderer::with_path(&gpu.device, BlockPath::Exact)` makes a
renderer whose DXV DXT1 / DXT5 and HAP frames equal `Decoded::to_rgba` bit for bit
([Exact path](#exact-path-080)); `FrameRenderer::new` stays on the sampled path.

**Many layers (0.3.0).** `render` is the simple path; a player with many layers records every
layer into one submission through an `Uploader` (persistent staging memory, at most 2 steps in
flight, no device-wide wait) and samples plain-BC frames directly:

```rust
use dxvkit_plus_wgpu::{FrameRenderer, Uploader};

let mut up = Uploader::new(&gpu.device, step_bytes, 2);       // ~ one step's frames; 2 in flight
let mut enc = gpu.device.create_command_encoder(&Default::default());
for (layer, decoded) in layers.iter_mut().zip(&frames) {      // frames from cache::Player
    layer.upload_staged(&gpu.device, &mut enc, up.belt(), decoded)?;
    if layer.direct_view().is_none() {                         // HAP Q, alpha-only, HDR: convert
        layer.encode_convert(&gpu.device, &gpu.queue, &mut enc, None)?;
    }
}
up.submit(&gpu.device, &gpu.queue, enc)?;                      // blocks only if 2 steps are still running
// sample layer.direct_view() (BC texture; alpha = 1 if `opaque`) or layer.output() (RGBA8)
```

For the lowest latency, decode straight into staging instead: `up.stage(&layout)`, with the
clip's `clip.layout()` (fixed for LMBD and HAP), gives a `StagedFrame` that a decoder thread fills with `clip.decode_into(frame, &mut staged)`, then
`layer.upload_from_stage(&gpu.device, &mut enc, staged)`.

## CLI

```sh
cargo install --git https://github.com/AmritusG/DXVKit-Plus --tag v0.9.0 dxvkit-plus-cli

dxvkit-plus probe clip.mov                 # JSON: codec, size, frames, rate, alpha, timecode
dxvkit-plus decode clip.mov 42 frame.png   # frame 42 through the GPU path (--cpu for the CPU path)
dxvkit-plus decode clip.mov 42 frame.png --alpha-mode premultiplied   # a DXV clip whose colour is premultiplied
dxvkit-plus decode clip.mov 42 frame.png --block-path exact           # GPU path, decoded in the shader: the CPU decode's pixels
dxvkit-plus verify --block-path exact clip.mov                        # GPU must equal CPU on every frame, nothing allowed
dxvkit-plus verify --tiles tests/fixtures/*.mov tests/fixtures/*.mp4
dxvkit-plus bench clip.mov --frames 60 --layers 16 --import
dxvkit-plus bench clip.lmbd --layers 16 --layers-only --variants per_layer,staged,pipelined2_direct,into2_direct
dxvkit-plus gen-pattern frames/ --plasma --width 1920 --height 1080 --frames 60
dxvkit-plus encode-lmbd frames/ clip.lmbd --chunks 8   # any decodable source → LMBD (lambda 1, look-back 16384)
dxvkit-plus compare frames/ clip.lmbd --frame 3       # PSNR / SSIM of frame 3 against the source
```

`verify` checks every frame: GPU vs CPU (exact for LMBD, native frames and DXV High Quality; on the
default sampled path HAP Q within 3/255, DXV DXT1 / DXT5 within 2/255 and other HAP within 1/255;
with `--block-path exact` nothing is allowed for any CPU-decoded frame), frame identity (fixtures),
shuffled seeks vs sequential decode, and zero-copy for native frames. `bench` prints p50 / p99 per
measurement as JSON lines; `--block-path` chooses the path it measures.

## DXV

DXV (Resolume's codec) decodes through `dxvkit_plus_core::dxv`, a safe-Rust port of DXVKit's C
decoder (DXVKit is Amrit's MIT, clean-room DXV library). Every variant: DXV3 Normal Quality
(`DXT1`, BC1) and Normal Quality With Alpha (`DXT5`, BC3), High Quality (`YCG6`: Y BC4 + CoCg BC5)
and High Quality With Alpha (`YG10`: Y + A BC5 + CoCg BC5), stored payloads, and the legacy DXV1 / 2
`DXDI` packets (LZF). Frames come out as block planes like HAP's, so every 0.3.0 upload path works
(staged, pipelined, decode-into-staging; DXT1 / DXT5 also sample directly).

- **Bit-exact with DXVKit**: the 334 rows of DXVKit's test vectors (Resolume Alley and Media Encoder
  streams included) give byte-identical block streams and RGBA, and every frame of our DXV fixtures
  and the committed vectors equals DXVKit's C core (`dxvtool`).
- **GPU**: High Quality converts YCoCg on the GPU with DXVKit's integer arithmetic (the blocks
  uploaded as integer texels, palettes decoded in the shader), bit-exact with the CPU. DXT1 / DXT5
  by default sample as BC textures: the GPU's own BC decode, within 2/255 of DXVKit's truncating CPU
  convention — what Resolume Arena's GPU upload does too. On the [exact path](#exact-path-080) they
  are decoded in the shader like High Quality and equal DXVKit's RGBA bit for bit, straight and
  premultiplied.
- **Alpha**: a DXV file does not say whether its colour is straight or premultiplied. The default is
  **straight** (Resolume Alley writes straight colour); `ImportOptions { alpha_mode:
  AlphaMode::Premultiplied, .. }` (CLI `--alpha-mode premultiplied`) reads it as premultiplied and
  un-premultiplies on output, per clip — the counterpart of Arena's per-clip "Alpha Type". That
  reading is what ffmpeg assumes for DXT5; on a straight-alpha test card our premultiplied mode
  is within 1.9/255 (CPU) / 2.6/255 (GPU) of ffmpeg's output as shown.

## Frame timing (0.10.0)

What "frame `n`" means is one rule for every path, Swift Glance's `GlanceCore.FrameTiming`, applied
to the container's own tables (`core::timing`):

- **Frames** are the samples in presentation order (decode time + `ctts` offset) mapped through the
  edit list onto the movie timeline: samples outside every edit are dropped, a sample in two edits
  plays twice, empty edits shift what follows. `FrameTiming::time_of_frame(n)` is frame `n`'s real
  start as an exact rational, `frame_at(t)` the frame showing at `t` (floor), `sample_of_frame(n)`
  the sample DXV / HAP decode for it.
- **Rate** is exact (`30000/1001`, not 29.97): the mean snapped to a standard rate, else the
  dominant sample duration, else the shortest sample when it agrees with the mean, else the nominal
  rate — never the shortest sample alone (a jittered 25 fps ProRes is not 26.09 fps).
- **Native clips** use the same timing of the same file, so the platform decoder's frame `n` is the
  picture DXV / HAP / Swift Glance call `n`, and `MediaInfo::frames` is what it serves (a trimmed
  H.264 clip: 751, not the 768 samples nor the 753 of duration / shortest sample).
- `FrameSource::timing()` gives any open source's timing (LMBD, sequences and stills: their grid).

```rust
let movie = dxvkit_plus_core::container::Movie::open(path)?;
let t = &movie.first().unwrap().timing;
let start = t.time_of_frame(10);            // MediaTime { value, timescale }, exact
assert_eq!(t.frame_at(start), 10);
```

0.11.0: the transport maps time to frame through the same timing when a clip carries it
(`transport::Clip::from_timing(source.timing())`); `FrameTiming::nearest_frame` is the audio-master
clock's pick.

## Audio (0.11.0)

Sound tracks for a host's audio-master clock (`core::audio`); mixing, resampling and device output
are the host's.

| Track | Read by | Notes |
| --- | --- | --- |
| `sowt` / `twos` (16- or 8-bit) | core | version 0 / 1 entries |
| `in24` / `in32` / `fl32` / `fl64` | core | big-endian unless an `enda` atom says little-endian (GlEnc's `in32`) |
| `lpcm` (version 2) | core | float or integer, either byte order, signed or unsigned, packed or aligned high / low; non-interleaved refused |
| AAC (`mp4a` + `esds`) | the platform backend | macOS: AudioToolbox (`dxvkit-plus-apple`); Windows: W5 |
| anything else (FLAC, MP3, ALAC…) | — | listed in `MediaInfo::audio`; `AudioReader::open` names it in an `Unsupported` error |

```rust
use dxvkit_plus_core::{audio::AudioReader, container::Movie};
let movie = Movie::open(path)?;
let mut r = AudioReader::open(&movie, 0, Some(&dxvkit_plus_apple::AppleBackend))?;
r.seek(start);                                  // MediaTime: the frame playing then
while let Some(block) = r.read(4096)? {
    // block.samples: interleaved f32, block.channels x block.frames, at block.rate;
    // block.position: the first frame's exact start on the movie timeline.
}
```

- **Positions** follow AVFoundation, measured: frames kept per PCM frame through the edit list, an
  empty edit as silence, no edit list = the track's `tkhd` duration, AAC priming in the edit (or,
  without a `roll` sample group, AudioToolbox's 2112-frame encoder delay on top);
  `AudioTiming::position_of(n)` is frame `n`'s real start.
- **Values** are AVFoundation's: bit-exact on every PCM layout it reads and on the test folder;
  AAC through the same AudioToolbox decoder, with AVFoundation's one packet of pre-roll after a seek.
- An undecodable or damaged track is an error value; the picture never waits for it.

## Probing and routing (0.9.0)

`source::probe` looks at what a file holds, and routes movies as Swift Glance does:

- **Which track plays.** The first DXV track anywhere; else HAP, only when the movie's first video
  track is HAP; else the platform decoder on the file. `ImportOptions { track: Some(i), .. }` opens
  video track `i` instead (file order); `MediaInfo::track` says which one plays.
- **Content before name.** LMBD by its magic, movies by their atoms, PNG by its signature; a HAP
  movie named `clip.png` is HAP. The extension speaks only when the content cannot.
- **Damaged files.** A track whose tables do not parse does not stop the others
  (`Movie::damaged`). A file cut off inside its sample data opens with its whole frames; the cut
  ones fail one by one. A movie our parser cannot read goes to the platform decoder — unless a
  DXV or HAP track was found in it. A fragmented MP4 is read (0.15.0): `moof` / `traf` / `trun` with
  the `trex` defaults.
- **What it says.** `MediaInfo::dxv_variant`, `alpha` (`StatedAlpha`: none / straight /
  premultiplied / unstated — a DXV clip's alpha is the user's choice), `codec_name` and
  `container_name`; `names::unsupported_message(path)` is Swift Glance's "HAP Q in MOV is not
  supported" line, `container::first_video_fourcc(path)` names the codec of files whose tables are
  beyond reading, and `container_codec::container_video_codec(path)` (0.16.0) names the video codec
  of Matroska / WebM, AVI and MXF files from their headers; `container_codec::container_video(path)`
  (0.17.0) adds their length, frame rate and picture size where the headers state them. A DNx track in
  a MOV is named DNxHD or DNxHR by its first frame's compression ID (`names::track_codec_label`).
- **GPU size.** `Gpu::headless` asks for the adapter's largest texture (up to 16384); a frame larger
  than the device holds is `GpuError::Unsupported` with the numbers (`check_device_size`), never a
  wgpu validation error and a blank texture.

Details and sources in [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md#probe-and-routing-090).

## Exact path (0.8.0)

A GPU's fixed-function BC decoder is not required to be bit-exact, and on Apple silicon it is not:
against the CPU decode, encoded DXT1 / DXT5 / Hap1 / Hap5 footage comes out up to 1-2 code values
off and HAP Q up to 3 (arbitrary blocks: up to 3, HAP Q 6). Colour that is un-premultiplied on
output multiplies that step by 255 / alpha. For a player whose picture must equal a reference decode, a
`FrameRenderer` can decode those frames itself:

```rust
use dxvkit_plus_wgpu::{BlockPath, FrameRenderer};

let mut exact = FrameRenderer::with_path(&gpu.device, BlockPath::Exact);
exact.render(&gpu.device, &gpu.queue, &decoded)?;       // == decoded.to_rgba(), every channel of every texel
let mut fast = FrameRenderer::new(&gpu.device);          // BlockPath::Sampled, as before 0.8.0
```

| | `BlockPath::Sampled` (default) | `BlockPath::Exact` |
|---|---|---|
| How | blocks into a BC texture; the GPU decodes them when the texel is read | the same bytes as integer texels (one per block); the conversion shader decodes them with the CPU decoder's integer arithmetic |
| Against `Decoded::to_rgba` | encoded footage within 1/255 (Hap1, Hap5, HapA), 2/255 (DXT1, DXT5), 3/255 (HAP Q), measured on Apple M5 Max | **equal** — max 0, RGB and alpha, at every tested size (1x1 … 3840x2160, odd and non-16 sizes) |
| Conversion pass | not needed for plain BC1 / BC3 frames (`direct_view`) | always (integer texels cannot be sampled) |
| The pass, one 1080p layer (wall time, GPU waited for) | 30-48 µs | 50-73 µs (HAP Q 84-93 µs) |
| … 16 layers | 0.5-0.8 ms per step | 0.8-1.5 ms per step |

It covers DXV DXT1 / DXT5 / legacy DXT (straight and premultiplied), HAP Hap1 / Hap5 / HapY /
HapM / HapA and, since 0.9.0, BC7 (HAP R, LMB7 frames as planes): a GPU's BC7 decoder is exact for
valid blocks, but blocks of a reserved mode, which no encoder writes, came out opaque black on
GitHub's virtual Metal GPU where the format (and our CPU decoder, and the M5 Max) says transparent
black; on the exact path the shader decodes them, so the contract holds for every file on every GPU.
BC7 on the exact path costs more than the other variants: about 210-225 µs per 1080p pass against
36-56 µs sampled (16 layers 3.4 against 0.85 ms per step; LMB7 encoded from a real clip,
`docs/data/w2-bc7-convert-cost-m5max.jsonl`). DXV High Quality, LMBX and RGBA8 frames take the same
route on both paths; HAP HDR has no CPU decoder and is always sampled. `set_path` changes a
renderer's path between frames; the uploads (`upload`, `upload_staged`, `upload_from_stage`) and the
`Uploader` work the same on both. The path's values are fixed (`Sampled` = 0, `Exact` = 1) for the
planned C ABI.

Which rounding each variant uses, and the rules that keep the shader's result the same on every
backend, are in [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md#block-paths-080). Measured on a
Mac17,6 (Apple M5 Max, 18 cores, 128 GB, macOS 27.0.1), release build, Metal, with Resolume Arena
running on the same GPU:
`cargo run --release -p dxvkit-plus-wgpu --example convert_cost -- <clip> <layers>` for the pass,
`dxvkit-plus bench <clip> --layers N --layers-only --variants pipelined2,pipelined2_direct
--block-path exact|sampled` for throughput. A pipelined player that converts every layer runs at the same speed on both paths
within the run-to-run spread (the median of exact / sampled over 18 clip and layer-count cases is
1.04, range 0.70-1.25, five rounds). What the exact path costs is `direct_view`: 16 layers of plain
BC1 / BC3 frames sampled directly (`pipelined2_direct`) run at 1792 steps/s (Hap1), 1006 (Hap5),
1279 (DXT1) and 671 (DXT5), against 925, 706, 884 and 611 for the same variant on the exact path,
which has no direct view and converts (medians; raw lines in `docs/data/w1-exact-path-*`). The
0-difference test has run on Metal; the shaders also translate to HLSL, and D3D12 runs with the
Windows backend.

One thing changed for the CPU side: the HAP Q transform (`Decoded::to_rgba` of HapY / HapM frames)
is now exact integer arithmetic, rounded half up, where it was `f64`. The float code rounded exact
halves down some of the time, so about 2% of the fixtures' texels (7% of a real 1080p clip's) are
now 1 higher in one or more channels. The sampled GPU path's output is byte-identical to 0.7.1's.

## LMBX

LMBX is LMBD's second profile (`0x10`): instead of BC7's fixed 8 bits per pixel it spends bits
where the picture needs them — YCoCg-R, an 8x8 DCT, a quantiser per 8x8 block chosen by rate-
distortion optimisation, and rANS — and the GPU decodes it with compute shaders (only the
compressed bitstream is uploaded). It grew out of Amrit's LMBX prototypes and is specified in
[`docs/LMBD.md`](docs/LMBD.md) §11 as three frozen bitstream versions — v1 (0.5.0, DCT only), v2
(0.6.0, tile modes) and v3 (0.7.0, what the encoder writes):

- **Exact integer decoding** (LMBX-D1). The inverse transform, the colour conversion and every
  rounding are specified in integers, so every conforming decoder — CPU or GPU, ours or anyone's —
  produces the same samples bit for bit (10 bits of precision; 8-bit output is `(v + 2) >> 2`).
  Fourteen CC0 conformance vectors (v1, v2, v3) carry the expected hashes.
- **Two chroma modes** (LMBX-D2): `444` (the encoder's default, by measurement) and `422halo`
  (half-width chroma, interpolated across tile edges; ~26% faster to decode), signalled per clip.
- **Parallel by construction.** Every plane of every 32x32 tile is its own stream: a 1080p frame is
  6,000-8,000 independent streams.
- **Tile modes** (v2, LMBX-D3). Each 32x32 tile is coded as DCT, as one flat colour, or as a palette
  of up to 16 colours (exact, or a lossy palette of 2-16 refined colours), whichever costs least in
  rate and distortion. Flat graphics, UI and mattes stop paying for a transform they don't need.
  Frames are stored Zstandard-compressed when that is smaller. `--modes dct` writes v1.
- **Graphics and alpha** (v3, LMBX-D4). Palette indices are coded with contexts (copy-left,
  copy-above or a literal, eight contexts from the neighbours), palettes hold up to 64 exact colours,
  a residual makes every partial alpha of an anti-aliased edge exact, a tile can split into four
  16x16 sub-tiles (flat or palette each), and a DCT tile can carry its alpha as a palette of levels.
- **Rate-distortion steps** (0.7.1, encoder only). Each 8x8 block of a DCT tile takes, of the step
  the AC-energy rule gives and the one either side, the step of least rate-distortion cost over all
  planes; the colour guard still applies; tiles of at most 64 colours keep the rule's steps
  (`--rd-steps off` = 0.7.0's encoder). About +5-10% encode time per frame.
- **Colour guard** (0.6.1). A good PSNR can hide a shifted flat colour or a striped gradient; the
  encoder holds every flat region's mean within a tolerance (`--colour-tol`, default 1 code value,
  LMB7's own worst on the graphics card): smooth DCT blocks take a finer step only where their DC
  would decode off their colour, and flat or lossy-palette tiles may not move a region of colour.

```sh
dxvkit-plus encode-lmbd frames/ clip.lmbd --profile lmbx --quality 16                 # 4:4:4
dxvkit-plus encode-lmbd frames/ clip.lmbd --profile lmbx --chroma 422halo --quality 16
dxvkit-plus encode-lmbd frames/ clip.lmbd --profile lmbx --chroma 444 --frame-bytes 400000   # rate control
dxvkit-plus encode-lmbd frames/ clip.lmbd --profile lmbx --modes dct --compressor none        # bitstream v1
dxvkit-plus compare frames/ clip.lmbd --frame 3 [--float]
```

**Rate-distortion steps at LMB7's size** (0.7.1 against 0.7.0, both bitstream v3; one frame each,
`encode-lmbd --frame-bytes`, 4:4:4; `docs/data/w11-lmbx-quality.txt`):

| Content | 0.7.0 | 0.7.1 |
|---|---|---|
| Amrit's real-detail crop (374 KB) | shown 54.86 | **shown 55.58** |
| Amrit's real-alpha clip (354 KB) | 48.77, shown 55.32 | **49.35, shown 55.79** |
| Amrit's glow-over-dark clip (753 KB) | 42.99 | **43.31** |
| detail card (159 KB) | 21.00 | **21.60** |
| synthetic alpha (396 KB) | **shown 50.85** (351 KB) | shown 50.79 (348 KB) |
| graphics, graphics with alpha, film grain | lossless / lossless / 53.30 | the same files, byte for byte |

**Bitstream v3 at LMB7's size** (0.7.0; one frame each, rate-controlled to LMB7's frame size,
4:4:4, the W7 references; `docs/data/w8-lmbx-v3-quality.txt`):

| Content | LMB7 | LMBX v2 (0.6.1) | LMBX v3 (0.7.0) |
|---|---|---|---|
| graphics card with alpha, 960x540 (5.2 KB) | 49.65, shown 46.66 | 52.55, shown 43.77 | **lossless at 4.4 KB**; LMB7's quality at 3.7 KB |
| graphics card, 960x540 (5.8 KB) | 45.50 | 45.35 | **lossless at 5.2 KB**; LMB7's quality at 3.2 KB |
| 1080p graphics eye clip with alpha, 60 frames (9.4 KB/frame) | shown 48.87 | shown 49.78 | **lossless at 6.5 KB/frame** |
| Amrit's real-alpha clip (354 KB) | 46.82, shown 52.68 | 48.64, shown 55.32 | **48.75, shown 55.29** |
| Amrit's glow-over-dark clip (753 KB) | 41.40 | 43.05 | 42.99 |
| synthetic alpha / film grain / detail (re-created in W7; 396 / 384 / 159 KB) | — | shown 50.35 / 53.30 / 21.35 | **shown 50.85** / 53.30 / 20.99 |

**Decode speed, bitstream v3** (0.7.0; Mac Studio, release, two rounds, Arena running;
`docs/data/w8-lmbx-v3-speed-macstudio.jsonl`; each version decoding its own encode of the same
frames). W8 profiled the v3 prototype with Metal System Trace and moved the serial palette decode
out of the DCT streams' SIMD groups (`docs/data/w8-lmbx-v3-profile.txt`):

| Clip (quality 16; graphics at LMB7's bytes) | Layers | 0.6.1 (v2) | v3 prototype (W7) | 0.7.0 (v3) |
|---|---|---|---|---|
| 1080p Shroomies glow, 4:4:4 | 16 | 61.3-61.6 steps/s | 44.8-46.7 | **59.1-62.6** |
| 1080p graphics eye clip with alpha | 16 | 141.9-142.5 | 85.4-86.0 | **120.2-121.3** |
| 4K Shroomies (alpha), 4:4:4 | 4 | 107.1-108.5 | 76.2-77.0 | **115.6-115.8** |
| 4K graphics card with alpha | 4 | 144.3-147.4 | 125.8-128.3 | **140.4-140.8** |

**Bitstream v2 at LMB7's size** (0.6.0; one frame each, LMBX rate-controlled to LMB7's frame size,
4:4:4; PSNR of RGB, and for alpha content of RGB as shown — premultiplied — and of alpha;
`docs/data/w6-lmbx-v2-ab.txt` has every arm, including the candidates that were measured and
removed):

| Content | LMB7 (λ 1) | LMBX v1 (0.5.0) | LMBX v2 (0.6.0) |
|---|---|---|---|
| Amrit's real-alpha clip, 1080p (362 KB) | 46.85 dB, shown 52.51, alpha 45.0 | 45.49, shown 52.37, alpha 48.1 | **48.21, shown 55.20, alpha 50.2** |
| Amrit's glow-over-dark clip, 1080p (753 KB) | 41.40 | 41.97 | **43.00** |
| graphics card, 960x540 (5.8 KB) | **45.50** | 27.82 (25 KB: its floor) | 38.41 (5.7 KB); **equal quality at +14% bytes** |
| graphics card with alpha (5.2 KB) | **49.65, shown 46.66** | 27.79 (38 KB: its floor) | 42.61, shown 35.92 (5.7 KB); equal quality at +23% bytes |
| synthetic alpha (175 KB) | 46.64, alpha 45.5 | **52.56**, alpha 53.4 (151 KB) | **52.56**, alpha 53.4 (138 KB) |
| film grain (321 KB) | 44.76 | 50.88 | **52.30** |
| noise-like detail (353 KB) | 16.99 | 18.27 | **21.31** |

**0.6.1** (the colour fix, `docs/data/w6b-lmbx-colour.txt`; the same rows re-run with 0.6.0 and
0.6.1 against the same LMB7 references; "flat" = the worst flat-region mean colour error, code
values):

| Content | LMB7 | LMBX v2, 0.6.0 | LMBX v2, 0.6.1 |
|---|---|---|---|
| graphics card, 960x540 (5.8 KB) | 45.50, flat 1.00 | 38.41, flat 1.81 | **45.35, flat 0.00** |
| graphics card with alpha (5.2 KB) | **49.65, shown 46.66** | 42.61, shown 35.92 | 52.55, shown 43.77 |
| 1080p graphics eye clip, 60 frames (10.9 KB) | 49.7, flat 1.00 | 51.2, flat 0.53, gradient rows off by 7 | **60.0, flat 0.00**, rows within 1 |
| Amrit's real-alpha clip (354 KB) | 46.82, shown 52.68 | 48.63, shown 55.34 | **48.66, shown 55.35** |
| Amrit's glow-over-dark clip (753 KB) | 41.40 | 43.00 | **43.06** |
| synthetic alpha / film grain / detail | 46.64 / 44.76 / 16.99 | 52.57 / 52.30 / 21.31 | **53.38 / 53.84 / 21.31** |

v2 passes LMB7 on real alpha at its size (+1.4 dB RGB, +2.7 dB as shown, +5.2 dB alpha) and gains
on every other natural row. Flat graphics remain LMB7's strength: BC7 + Zstd codes a flat card in a
few kilobytes, and at exactly that size 0.6.0's v2 was still 7 dB short (it reached LMB7's quality at
14% / 23% more bytes, where v1 could not get below 25-38 KB at all). 0.6.1 closes the opaque gap
(45.35 against 45.50 dB at LMB7's size) and halves the alpha one (shown 43.77 against 46.66).

**Quality at matched size, bitstream v1** (0.5.0; one frame each, PSNR of RGB / SSIM; LMBX
rate-controlled to the other codec's frame size, the better chroma mode shown;
`docs/data/w5-lmbx-quality.txt` has every row):

| Content | LMB7 (λ 1) | LMBX at LMB7's size | HAP Q | LMBX at HAP Q's size |
|---|---|---|---|---|
| gradient over black, 960x540 | 48.25 dB / .9901 (53 KB) | **53.03 / .9980** (52 KB, 4:2:2) | 49.48 / .9976 (309 KB) | **54.05 / .9983** (77 KB) |
| flat hard-edged shapes | **53.72 / .9995 (1.6 KB)** | 30.81 / .9681 (20 KB, its floor) | **50.97 / .99997** (26 KB) | 35.14 / .9869 (25 KB) |
| film grain | 44.76 / .9895 | **51.71 / .9985** | 44.24 / .9929 | **52.51 / .9989** |
| synthetic alpha | 46.64 / .9942, alpha 45.5 | **52.56 / .9981**, alpha 53.4 | 43.45 / .9968 | **53.53 / .9985**, alpha 55.7 |
| Amrit's glow-over-dark clip, 1080p | 41.40 / .9827 (753 KB) | **41.97 / .9830** (644 KB, 4:4:4) | 45.39 / .9969 (1.83 MB) | **48.96 / .9971** (4:4:4) |
| Amrit's real-alpha clip, 1080p | **46.85 / .9975**, alpha 45.0 | 45.49 / .9949, alpha 48.1 (4:4:4) | **52.46 / .9995**, alpha 59.9 | 52.00 / .9988, alpha 54.4 (12% smaller) |

LMBX wins on gradients, grain and alpha, ties or wins on the glow footage, and trails on hard-edged
flat graphics (where BC7 + Zstd is nearly free) and slightly on the real-alpha footage. The integer
transform costs nothing measurable: decoding the same bitstreams with a floating-point inverse DCT
gives equal or lower PSNR in every row (0 to 1.8 dB lower) and SSIM within 0.001.

**Decode speed, bitstream v2** (0.6.0; Mac Studio, release, two rounds, Arena running;
`docs/data/w6-lmbx-v2-speed-macstudio.jsonl`):

| Clip (v2, quality 16) | Layers | GPU per layer, steps/s | CPU (reference decoder) |
|---|---|---|---|
| 1080p Shroomies glow, 4:4:4 / 4:2:2 halo | 16 | 67.4-67.6 / 80.6-81.5 | 6.2-6.4 / 6.6-6.7 ms on all cores |
| 1080p Shroomies alpha, 4:4:4 / 4:2:2 halo | 16 | 69.3-69.8 / 78.7-79.1 | 5.0 / 5.0-5.2 ms |
| 1080p graphics card, 4:4:4 / 4:2:2 halo | 16 | 155.9-157.2 / 154.0-155.5 | 3.8 / 3.7 ms |
| 4K Shroomies (alpha), 4:4:4 / 4:2:2 halo | 4 | 117.7-120.1 / 135.1-135.2 (8.3-8.5 / 7.4 ms) | 17.8-17.9 ms |

Flat and palette tiles skip the transform, so graphics decode about twice as fast as natural
footage. On the same frames v2 costs within 4% of v1's GPU time.

**Decode speed, bitstream v1** (0.5.0; Mac Studio, release, Arena not running, two rounds; `docs/data/w5-lmbx-speed-macstudio.jsonl`):

| Clip | Layers | GPU per layer, steps/s | CPU (reference decoder) |
|---|---|---|---|
| 1080p plasma, 4:2:2 halo | 16 | 92.6-92.8 (10.8 ms/step) | 6.4 ms/frame on all cores, 18.3 single-threaded |
| 1080p plasma, 4:4:4 | 16 | 73.6-74.2 (13.5 ms) | 5.9 / 19.4 ms |
| 1080p Shroomies, 4:2:2 halo | 16 | 49.6-92.4 (10.8-15.3 ms) | 6.4 / 16.7 ms |
| 1080p Shroomies, 4:4:4 | 16 | 70.9-72.6 (13.7-14.0 ms) | 6.1 / 17.1 ms |
| 4K Shroomies (alpha), 4:2:2 halo | 4 | 129.4-129.6 (7.7 ms) | 23.4 / 50.7 ms |
| 4K Shroomies (alpha), 4:4:4 | 4 | 99.3-102.1 (9.9-10.0 ms) | 21.6 / 54.3 ms |
| LMB7 1080p plasma (λ 1), for reference | 16 | 147-151 per layer; 526-530 pipelined | — |

One 4K LMBX frame decodes on the GPU in about 1.9 ms (4:2:2) / 2.5 ms (4:4:4) — the prototype it
came from measured 5.75 / 7.2 ms — and 4:4:4 costs about 26% more than 4:2:2. LMBX is GPU-bound,
so pipelining does not add throughput the way it does for LMB7.

## LMBD

LMBD is the codec of Amrit's original LMBD project (its C encoder and Metal player), carried over
with its frozen v1 format. Files the original wrote decode here bit-exact, and
`dxvkit-plus-lmbd-enc` writes **byte-identical files** for the same frames and settings — a
faithful port of bc7enc_rdo's 4-mode BC7 encoder and RDO pass, down to the fused multiply-adds the
original's compiler forms (see [`docs/LMBD.md`](docs/LMBD.md), §9). Checked on five compatibility
vectors written by the original encoder (`tests/fixtures/lmbd_*.lmbd`) and on 1080p frames.

```rust
use dxvkit_plus_core::lmbd::Header;
use dxvkit_plus_lmbd_enc::{EncodeParams, encode_frames};

let frames: Vec<Vec<u8>> = load_frames();  // straight RGBA8, 1920x1080 each
let mut p = EncodeParams::default();      // lambda 1.0, look-back 16384, Zstd 9, 1 chunk
p.chunks = 8;                             // chunks decompress in parallel on playback
let out = std::fs::File::create("clip.lmbd")?;
encode_frames(std::io::BufWriter::new(out), Header::new(1920, 1080, 30, 1), &p, 8,
    |i| (i < frames.len() as u32).then(|| Ok(frames[i as usize].clone())), |_, _| {})?;
```

**Quality against HAP Q at matched size**, measured on our own CC0 clips (512×288, 4 frames each,
PSNR over RGB and SSIM on luma, each codec decoded on the CPU and compared with the source; raw
lines in `docs/data/lmbd-vs-hapq.jsonl`):

| Clip | HAP Q (glenc-cli `hapy`) | LMBD at about the same size | Difference |
|---|---|---|---|
| smooth gradient | 47 580 B/frame, 52.01 dB, SSIM 0.99887 | λ 0: 36 894 B (78 %), 65.00 dB, SSIM 0.99985 | **+13.0 dB** at 78 % of the size; λ 0.25 matches HAP Q's PSNR −1.1 dB at **8 %** of the size |
| flat tiles | 16 046 B, 51.67 dB, SSIM 0.9999 | λ 0: 9 327 B (58 %), 58.04 dB, SSIM 1.0000 | **+6.4 dB** at 58 % of the size |
| plasma with film grain | 134 688 B, 40.88 dB, SSIM 0.9946 | λ 0.5: 128 983 B (96 %), 41.24 dB, SSIM 0.9844 | +0.35 dB PSNR, **−0.010 SSIM** |

LMBD wins clearly on smooth and flat content and ties on noise-like grain, where neither codec can
compress much. Encoding is slow by design at the default settings (RDO with a 16 KB look-back:
about 8.6 CPU-minutes per 1080p frame of detailed footage — 14 frames took 15 minutes on the 14-core
Mac Studio, frames encoding in parallel); `--lambda 0` encodes 30 such frames in 8 seconds, and a
shorter `--lookback` sits in between.

### Zstd decode backend

LMBD's CPU work on playback is Zstd decompression, and it has two interchangeable backends in
`dxvkit-plus-core`, chosen at build time:

| Feature | Library | When |
|---|---|---|
| `zstd-c` (default) | libzstd 1.5.7, the standard C library (bundled, built by `zstd-sys`; BSD-3-Clause) | always, unless you opt out |
| `zstd-rust` | `ruzstd`, pure Rust (MIT) | `--no-default-features --features zstd-rust`, for a C-free core |

Every crate that uses the core forwards both features (`zstd-c` on by default). Both on: libzstd is
used. Neither: the core does not compile, with an error naming the two. Both backends decode every
LMBD frame identically — every compatibility-vector frame and 44 1080p frames hash to the same RGBA
under each, equal to the original decoder's — and `dxvkit-plus probe` / `bench` print which one
the binary was built with (`"zstd_backend": "libzstd"` or `"ruzstd"`). The encoder always uses
libzstd. libzstd is used under its BSD-3-Clause licence (it is dual BSD / GPLv2); the notice is in
[`LICENSES/libzstd-BSD-3-Clause.txt`](LICENSES/libzstd-BSD-3-Clause.txt).

## Benchmarks (Mac Studio)

Measured on the project's Mac Studio (Mac16,9, Apple M4 Max, 14 cores, 36 GB, macOS 26.6.2), release build, with `dxvkit-plus bench` on
our own plasma footage minted by `scripts/mint-bench.sh` (glenc-cli encodes). Times are per frame,
milliseconds, p50 / p99. *These are numbers from one machine, not a guarantee.*

| Codec | Size | Decode (CPU, or platform) | Decode, 1 thread (HAP) | Upload or import + convert (GPU) | End to end |
|---|---|---|---|---|---|
| HAP (Hap1) | 1920×1080 | 0.58 / 0.98 | 0.59 / 0.73 | 1.59 / 10.20 | 2.52 / 9.37 |
| HAP (Hap1) | 3840×2160 | 2.36 / 3.42 | 2.38 / 2.85 | 2.15 / 6.05 | 4.43 / 6.63 |
| HAP (Hap1), 8 chunks | 1920×1080 | 0.25 / 0.72 | 0.58 / 0.73 | 1.37 / 11.34 | 1.71 / 8.51 |
| HAP (Hap1), 8 chunks | 3840×2160 | 0.69 / 1.52 | 2.37 / 2.82 | 1.07 / 2.44 | 1.99 / 2.92 |
| HAP Alpha (Hap5), 8 chunks | 1920×1080 | 0.37 / 0.86 | 1.07 / 1.22 | 1.70 / 9.25 | 2.52 / 11.24 |
| HAP Alpha (Hap5), 8 chunks | 3840×2160 | 0.96 / 1.87 | 4.26 / 4.67 | 1.68 / 3.12 | 2.80 / 3.80 |
| HAP Q (HapY) | 1920×1080 | 0.90 / 1.52 | 0.91 / 1.10 | 1.65 / 12.82 | 2.85 / 12.48 |
| HAP Q (HapY) | 3840×2160 | 3.38 / 4.60 | 3.42 / 3.93 | 1.71 / 2.87 | 5.25 / 7.09 |
| HAP Alpha-Only (HapA) | 1920×1080 | 0.13 / 0.28 | 0.13 / 0.18 | 1.32 / 13.13 | 1.43 / 6.27 |
| HAP Alpha-Only (HapA) | 3840×2160 | 0.48 / 0.74 | 0.48 / 0.59 | 1.01 / 2.95 | 1.62 / 2.94 |
| HAP Q Alpha (HapM) | 1920×1080 | 1.04 / 1.71 | 1.04 / 1.28 | 1.73 / 11.51 | 3.63 / 7.80 |
| HAP Q Alpha (HapM) | 3840×2160 | 3.95 / 5.06 | 3.91 / 4.51 | 2.37 / 3.77 | 6.51 / 7.28 |
| LMBD (λ 1), 8 chunks, libzstd | 1920×1080 | 0.40 / 0.71 | — | 1.61 / 14.42 | 2.80 / 5.49 |
| LMBD (λ 0), 8 chunks, libzstd | 1920×1080 | 0.37 / 0.61 | — | 1.80 / 9.44 | 2.55 / 9.43 |
| LMBD (λ 0), 1 chunk, libzstd | 1920×1080 | 0.97 / 1.60 | — | 1.61 / 11.02 | 2.95 / 5.94 |
| LMBD (λ 1), 8 chunks, `ruzstd` | 1920×1080 | 1.05 / 1.36 | — | 1.95 / 11.85 | 2.98 / 6.93 |
| LMBD (λ 0), 8 chunks, `ruzstd` | 1920×1080 | 0.77 / 1.21 | — | 1.43 / 9.70 | 3.00 / 10.21 |
| LMBD (λ 0), 1 chunk, `ruzstd` | 1920×1080 | 3.81 / 4.36 | — | 1.16 / 6.29 | 5.33 / 11.11 |
| H.264 | 1920×1080 | 0.27 / 12.40 | — | 1.58 / 10.05 | 1.18 / 9.86 |
| H.264 | 3840×2160 | 1.28 / 29.07 | — | 1.34 / 12.46 | 1.68 / 31.01 |
| HEVC | 1920×1080 | 0.24 / 8.73 | — | 1.46 / 10.00 | 2.42 / 10.01 |
| HEVC | 3840×2160 | 1.20 / 23.41 | — | 0.78 / 2.33 | 0.84 / 23.22 |
| ProRes 422 | 1920×1080 | 0.95 / 43.50 | — | 1.23 / 10.75 | 1.92 / 37.21 |
| ProRes 422 | 3840×2160 | 3.14 / 42.33 | — | 0.94 / 2.03 | 3.22 / 43.70 |
| ProRes 4444 | 1920×1080 | 0.98 / 47.55 | — | 1.51 / 12.32 | 1.37 / 35.81 |
| ProRes 4444 | 3840×2160 | 3.24 / 50.88 | — | 0.96 / 2.77 | 3.21 / 49.93 |
| MJPEG | 1920×1080 | 2.23 / 13.63 | — | 1.39 / 9.88 | 1.20 / 14.67 |
| MJPEG | 3840×2160 | 8.29 / 25.09 | — | 0.97 / 2.63 | 8.14 / 20.26 |

| 16 layers of | Size | Decode all 16 (parallel) | Decode + upload + convert all 16 |
|---|---|---|---|
| HAP (Hap1) | 1920×1080 | 1.66 / 1.96 | 6.12 / 22.54 |
| HAP (Hap1) | 3840×2160 | 5.25 / 6.03 | 20.86 / 28.60 |
| HAP (Hap1), 8 chunks | 1920×1080 | 1.63 / 3.33 | 12.22 / 21.36 |
| HAP (Hap1), 8 chunks | 3840×2160 | 5.32 / 6.22 | 13.87 / 15.19 |
| HAP Alpha (Hap5), 8 chunks | 1920×1080 | 2.63 / 3.48 | 15.56 / 22.82 |
| HAP Alpha (Hap5), 8 chunks | 3840×2160 | 9.10 / 10.56 | 24.61 / 27.01 |
| HAP Q (HapY) | 1920×1080 | 2.45 / 2.97 | 13.52 / 23.00 |
| HAP Q (HapY) | 3840×2160 | 7.57 / 8.68 | 22.86 / 25.23 |
| HAP Alpha-Only (HapA) | 1920×1080 | 0.48 / 0.75 | 10.63 / 17.85 |
| HAP Alpha-Only (HapA) | 3840×2160 | 1.41 / 1.71 | 9.03 / 10.72 |
| HAP Q Alpha (HapM) | 1920×1080 | 2.63 / 3.74 | 14.08 / 24.28 |
| HAP Q Alpha (HapM) | 3840×2160 | 8.74 / 9.78 | 30.90 / 34.61 |
| LMBD (λ 1), 8 chunks, libzstd | 1920×1080 | **3.30** / 3.68 | 16.28 / 23.10 |
| LMBD (λ 0), 8 chunks, libzstd | 1920×1080 | **2.76** / 3.83 | 16.18 / 23.43 |
| LMBD (λ 1), 8 chunks, `ruzstd` | 1920×1080 | 11.30 / 12.78 | 20.94 / 32.30 |
| LMBD (λ 0), 8 chunks, `ruzstd` | 1920×1080 | 8.79 / 11.23 | 20.85 / 35.85 |

| Codec | Size | Route | Import + convert + GPU wait |
|---|---|---|---|
| H.264 | 1920×1080 | `cv_texture_cache` | 1.47 / 6.69 |
| H.264 | 1920×1080 | `iosurface` | 1.17 / 6.93 |
| H.264 | 3840×2160 | `cv_texture_cache` | 1.23 / 10.85 |
| H.264 | 3840×2160 | `iosurface` | 1.80 / 8.43 |
| HEVC | 1920×1080 | `cv_texture_cache` | 1.26 / 8.19 |
| HEVC | 1920×1080 | `iosurface` | 1.51 / 10.47 |
| HEVC | 3840×2160 | `cv_texture_cache` | 0.68 / 1.99 |
| HEVC | 3840×2160 | `iosurface` | 0.73 / 1.89 |

How to read these: *Decode* is reading + decompressing one frame on the CPU (HAP; chunked frames
decompress on worker threads) or the platform decoder delivering one frame (native). *Upload or
import + convert* is the GPU side for a frame already decoded — HAP blocks written into BC
textures, native frames imported zero-copy — plus the conversion pass and a full GPU wait. *End to
end* is both, per frame, sequentially. The p99 columns include one-off costs (a native reader
restarting at frame 0 at the start of each pass, which is a seek; GPU clock ramp-up); a real
player overlaps decode and GPU work and keeps frames in the read-ahead cache. The layer table runs
16 independent decoders of the same clip (one thread each) plus 16 uploads + conversions on one
device per step. Raw JSON lines: `docs/data/bench-macstudio.jsonl` (LMBD:
`docs/data/bench-lmbd-zstd-backends-macstudio.jsonl`, both backends, two interleaved rounds — the
tables show round 1; 0.2.0's `ruzstd`-only run is `docs/data/bench-lmbd-macstudio.jsonl`; the LMBD
clips are our CC0 plasma, 1920×1080, encoded by `dxvkit-plus encode-lmbd`).

LMBD's CPU side is Zstd decompression. Per thread, on the same chunks, libzstd runs at 968 MB/s on
the λ 1 clip where `ruzstd` runs at 122 MB/s (λ 0: 2119 vs 446 MB/s). With libzstd, the default
since 0.2.1, decoding 16 layers of 1080p takes 3.30 ms at λ 1 (3.37 ms in the second round) and
2.76 ms at λ 0 (2.93 ms), against 11.30 ms and 8.79 ms with `ruzstd`. That is about 10 GB/s of BC7 across the 14
cores — the libzstd rate on the 10 performance cores, with the 4 efficiency cores adding less — so
λ 1 lands a little above the 2-3 ms the per-thread rates suggested. At 16 layers the step was then
dominated by the 16 uploads and conversions, not by decode — which 0.3.0 addresses (below).


### Getting frames onto the GPU (0.3.0)

16 (or, at 4K, 4 and 8) independent decoders of one clip, all on one device — `dxvkit-plus bench
<clip> --layers N --layers-only --variants ...`, Mac Studio, release, two interleaved rounds (both
shown, `round 1 · round 2`). *Before* is the v0.2.1 binary; the other columns are 0.3.0 paths:

- **staged** — persistent staging + one submission, waiting for the GPU every step (step mode);
- **pipelined** — staged, decoding ahead on per-layer threads, 2 steps in flight (sustained);
- **+ direct** — as pipelined, sampling plain-BC frames directly (no conversion pass; HAP Q and the
  other YCoCg / alpha-only / HDR variants still convert, so their numbers equal pipelined);
- **into + direct** — decoding straight into staging memory, 2 steps in flight (lowest latency).

Steps per second (sustained; for the step modes 1000 / mean step):

| Clip | Layers | Before (0.2.1) | staged | pipelined | pipelined + direct | into + direct |
|---|---|---|---|---|---|---|
| LMBD λ 1, 8 chunks, 1080p | 16 | 132 · 133 | 154 · 159 | 259 · 276 | **463 · 516** | 336 · 330 |
| LMBD λ 0, 8 chunks, 1080p | 16 | 141 · 137 | 160 · 160 | 264 · 266 | **533 · 471** | 402 · 362 |
| HAP (Hap1), 8 chunks, 1080p | 16 | 202 · 163 | 203 · 191 | 293 · 272 | **939 · 692** | 620 · 470 |
| HAP Q (HapY), 1080p | 16 | 139 · 116 | 173 · 141 | **261 · 273** | 274 · 259 | 254 · 259 |
| LMBD λ 0, 8 chunks, 4K | 4 | 111 · 107 | 145 · 140 | **224 · 221** | 221 · 223 | 203 · 209 |
| LMBD λ 0, 8 chunks, 4K | 8 | 77 · 79 | 104 · 101 | 211 · 201 | **212 · 206** | 179 · 180 |
| HAP (Hap1), 8 chunks, 4K | 4 | 187 · 191 | 211 · 205 | 405 · 396 | **419 · 415** | 360 · 353 |
| HAP (Hap1), 8 chunks, 4K | 8 | 133 · 134 | 173 · 165 | 326 · 332 | **388 · 396** | 304 · 306 |
| HAP Q (HapY), 4K | 4 | 127 · 130 | 166 · 165 | **293 · 285** | 289 · 286 | 235 · 229 |
| HAP Q (HapY), 4K | 8 | 85 · 89 | 119 · 116 | **257 · 255** | 254 · 236 | 191 · 192 |

Latency, p50 ms, from the first layer's decode starting to that step's textures being ready on
the GPU (for the step modes: the step time):

| Clip | Layers | Before (0.2.1) | staged | pipelined | pipelined + direct | into + direct |
|---|---|---|---|---|---|---|
| LMBD λ 1, 1080p | 16 | 7.50 · 7.69 | 6.59 · 6.26 | 22.7 · 22.0 | 10.7 · 9.7 | **3.56 · 3.54** |
| HAP (Hap1), 1080p | 16 | 5.00 · 6.07 | 4.77 · 4.97 | 19.8 · 21.5 | 5.3 · 8.1 | **2.11 · 2.77** |
| HAP Q (HapY), 1080p | 16 | 7.20 · 8.58 | **5.80 · 6.82** | 22.4 · 22.1 | 21.9 · 22.9 | 11.4 · 11.0 |
| LMBD λ 0, 4K | 8 | 13.0 · 12.6 | 9.98 · 9.84 | 13.5 · 18.8 | 9.7 · 14.7 | **6.41 · 6.29** |

Where the 16-layer 1080p LMBD step went (p50 ms; CPU wall clocks per phase, GPU from Metal System
Trace): before, decode 2.7-2.8 · `write_texture` 3.3-3.5 (2.8 of it wgpu allocating a new staging
buffer per call) · encode + submit 0.5 · GPU wait 0.6; GPU work 1.68 ms per step (blits 1.16,
conversions ~0.5). After (pipelined + direct): the main thread copies into persistent staging
(0.9-2.4) and submits (0.07), decoders run ahead (wait 0.03), and the GPU does 0.32 ms per step
(copies only). Decoding into staging takes the copy off the main thread altogether (0.008 ms).

*Caveat:* Resolume Arena was running on the Mac Studio throughout and held 66-95% of the GPU
(Metal System Trace, `docs/data/w3-metal-system-trace-summary.jsonl`), so the paths that still
convert are contending for a mostly busy GPU; the numbers compare like with like (interleaved), but
the absolutes are lower than on an idle machine, and the laptops (more GPU cores) will differ. Raw
data: `docs/data/w3-layers-macstudio.jsonl` (final rounds), `w3-candidates-ab-macstudio.jsonl`
(every candidate's A/B), `w3-upload-microbench.txt`.

### DXV, 16 layers of 1080p (0.4.0)

The same bench on the four DXV variants: 60-frame 1920×1080 plasma clips encoded by glenc-cli
(`scripts/mint-bench.sh`; DXT5 and YG10 from the plasma with an alpha ramp), straight alpha, Mac
Studio, release, two interleaved rounds (`round 1 · round 2`). DXT1 and DXT5 sample directly in
the `+ direct` columns; DXV High Quality always runs its integer conversion pass.

Steps per second:

| Clip | per layer | staged | pipelined | pipelined + direct | into + direct |
|---|---|---|---|---|---|
| DXV DXT1 | 235 · 202 | 305 · 296 | 588 · 615 | **832 · 722** | 602 · 534 |
| DXV DXT5 (alpha) | 128 · 107 | 186 · 179 | 331 · 290 | **358 · 279** | 277 · 239 |
| DXV YCG6 (High Quality) | 152 · 144 | 173 · 176 | 382 · 355 | **429 · 392** | 281 · 297 |
| DXV YG10 (High Quality, alpha) | 95 · 100 | 131 · 125 | 246 · 258 | **269 · 270** | 163 · 198 |

Latency, p50 ms (decode start to textures ready; step modes: the step):

| Clip | per layer | staged | pipelined | pipelined + direct | into + direct |
|---|---|---|---|---|---|
| DXV DXT1 | 4.24 · 4.60 | 3.27 · 3.39 | 8.57 · 9.13 | 6.22 · 7.34 | **2.67 · 3.08** |
| DXV DXT5 | 7.75 · 8.51 | 5.37 · 5.59 | 15.5 · 17.9 | 13.3 · 17.1 | **4.27 · 6.78** |
| DXV YCG6 | 6.52 · 6.97 | 5.74 · 5.69 | 13.4 · 14.0 | 13.1 · 13.8 | **5.97 · 5.62** |
| DXV YG10 | 10.4 · 10.0 | 7.66 · 8.00 | 19.9 · 19.7 | 18.5 · 19.2 | **9.98 · 8.09** |

GlEnc's DXV is large (48-146 MB for 60 frames: its High Quality streams use only the stored and fill
opcode codings), so these clips are heavier to read and copy than Resolume Alley's; decode of all
16 layers takes 1.6 ms (DXT1) per step. Resolume Arena was running (load 12-16), as in 0.3.0. Raw
data: `docs/data/w4-dxv-layers-macstudio.jsonl`.

## Testing

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace
cargo deny check licenses bans sources
# the same gates on the pure-Rust Zstd backend
cargo clippy --workspace --all-targets --no-default-features --features zstd-rust -- -D warnings
cargo nextest run --workspace --no-default-features --features zstd-rust
cargo deny --no-default-features --features zstd-rust check licenses bans sources
cargo run --release -p dxvkit-plus-core --example fuzz -- 600 8
cargo run --release -p dxvkit-plus-core --example fuzz -- 600 8 lmbd   # the LMBD reader alone (decode_frame and decode_frame_into)
cargo run --release -p dxvkit-plus-core --example fuzz -- 600 8 dxv    # the DXV decoder (packets and movies)
# DXV against DXVKit itself: its full 334-row vector set and the live C-core differential
DXVKIT_DIR=<dxvkit checkout> DXVTOOL=<dxvkit checkout>/build/dxvtool cargo nextest run -p dxvkit-plus-core --test dxv
```

All test media are our own procedural CC0 fixtures (`tests/fixtures`, each with an `.attribution`
sidecar), plus the MIT subset of DXVKit's test vectors (`tests/fixtures/dxvkit`, synthetic content
only). Builds and tests run on the Mac Studio; there is no remote CI yet.

## Roadmap

- **LMBD** — a faster GPU (compute) BC7 encoder for LMB7; GPU-side LMBX encoding.
- **LMBX BC7 tiles** — W7 measured BC7 blocks as an LMBX tile mode: no gain on graphics, but +4.6 dB
  on noise-like detail at LMB7's bytes (at a 2-4 minute BC7 encode per 1080p frame); not in v3.
- **Windows** — Media Foundation decode and DX12 shared-handle zero-copy import behind the existing
  `Backend` trait.
- **Encoders** — DXV3 and HAP encode ship in 0.12.0 (`dxvkit-plus-enc`; LMBD encode in 0.2.0). Next: Windows writers.
- **C ABI** — a C wrapper over the public API (already kept C-wrappable; see `docs/ARCHITECTURE.md`).
- **crates.io** — publishing the crates.

## Licence

MIT — see [`LICENSE`](LICENSE). Adapted code and assets are listed in [`ATTRIBUTION.md`](ATTRIBUTION.md).
