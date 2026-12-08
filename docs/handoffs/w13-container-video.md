# W13: length, rate and size of Matroska / WebM, AVI and MXF files; DNx and the other QuickTime FourCCs named (v0.17.0), 2026-12-08

Briefed by macrate-rs (`~/claude-handoffs/macrate-rs_2026-12-08_length-size-other-containers_brief.md`).
- MaCrate 0.18.1 named the codec of MKV / WebM / AVI / MXF clips but showed no length or size. Their missing
  length made the library re-read them on every launch.
- A DNxHD MOV showed its FourCC, `AVdn`.

## What shipped
- **`container_codec::container_video(path)` / `container_video_in`** (public) → `ContainerVideo { container, tag,
  duration, frame_rate, size }`. `container_video_codec` is now its `codec()`; what it returns is unchanged.
- **Sources.** Clean room, from the sources 0.16.0 used, read again for this release:
  - RFC 8794 / RFC 9559: Info, TimestampScale, Duration, DefaultDuration, Video, PixelWidth / Height,
    PixelCrop*, Projection / ProjectionPoseRoll.
  - Microsoft's AVI references: AVIMAINHEADER, AVISTREAMHEADER (dwScale / dwRate / dwLength), BITMAPINFOHEADER.
  - The SMPTE registry: Groups for the local tags, Elements and Types for the value types, Labels for the picture
    essence track data definition. Covers the File / Picture Descriptor tags 3001 3002 3202–3209 320C, Package 4403,
    Track 4803 / TimelineTrack 4B01, Component 0201 / 0202, and the LayoutType enumeration.
- **Rules**: details in the module notes.
  - Matroska size: the picture less its crops, turned by a ±90° roll.
  - AVI: a `dwLength` whose frames, each at least an 8-byte chunk, cannot fit in the file is not a length.
  - MXF length:
    - The material package's first picture track comes first. FFmpeg's MXF has no ContainerDuration, so the
      package track is the only stated length there.
    - The descriptor's ContainerDuration is the fallback.
  - MXF size: Display, else Sampled, else Stored. FrameLayout 1 (separate fields) doubles the height (FFmpeg's DV,
    MPEG-2 and DNxHD 1080i: 288 → 576, 540 → 1080).
  - MXF footer: its metadata fills whatever the header leaves unsaid.
- **`names`**:
  - `codec_name` names 74 more QuickTime / MP4 sample-entry FourCCs. Each was checked by rewriting a real MOV's
    sample entry and asking ffprobe which codec it is; 74 / 74 agree (`docs/data/w13-container-video/fourcc-check.txt`).
  - Left unnamed:
    - `dvh1`: ffprobe reads it as DVCPRO HD, Dolby Vision as HEVC.
    - FourCCs ffprobe does not know.
- **DNx in MOV**: FFmpeg writes `AVdn` for DNxHD and `AVdh` for DNxHR.
  - `vc3_name(frame)` reads the compression ID at byte 0x28 behind the `00 00 02 80` prefix. Valid IDs come from
    the registry's `SMPTE VC-3 ID nnnn` labels.
  - The position was confirmed by data, not taken from any decoder: on six FFmpeg streams, the 4 bytes at 0x28 equal
    the ID the same stream's MXF coding label states (`docs/data/w13-container-video/dnx-mov.txt`).
  - The text of SMPTE ST 2019-1 could not be fetched this session.
  - `track_codec_label` names a DNx track by its first frame, else by FourCC. `MediaInfo::codec_name` uses it, and so
    does glance-library.
  - `Movie::read_sample_head` reads 44 bytes instead of the frame.

## Proof
- `tests/container_video.rs`, 12 tests:
  - Every layout (now also Info and Tracks both after the first Cluster).
  - Float32 / 64 durations and scales.
  - Crops and rolls; AVI top-down DIBs, no strf, placeholder lengths.
  - MXF run-in / footer, package vs descriptor length, display / sampled / stored, field layouts.
  - What must stay blank.
  - VC-3 names and DNx track labels; the new FourCCs, and the ones left out.
- Negative controls: without the field doubling, the AVI fit check or the Info seek, one test fails each.
- Real muxers: 46 files from FFmpeg 9.0.2 (`real-muxers.txt`, generators `mkmedia.sh` + `mkmedia2.sh`; the media is
  not committed). 46 / 46 agree with ffprobe on length, rate and size, including:
  - 23.976 / 29.97 / 50 / 60 fps, odd sizes, a rotated MKV, interlaced MXF, OP-Atom.
  - Streamed MKV / WebM / AVI / MXF, left blank where the header states nothing.
  - Reads take 26–45 µs once warm.
- Gates:
  - fmt; clippy --workspace --all-targets (release and debug) -D warnings.
  - `DXVKIT_PLUS_REQUIRE_GPU=1 cargo test --workspace --release`: 280 passed, 0 failed, 3 ignored. zstd-rust: 280 / 0.
  - deny ok.
  - fuzz `headers` 60 s × 8: 257 M execs, 0 crashes, 0 hangs.
  - Path guard clean.

## Not done
- AVI OpenDML `dmlh` total frames: not read. strh `dwLength` is the stream's length by Microsoft's reference, and
  FFmpeg writes it.
- MXF SegmentedFrame (FrameLayout 4): heights are taken as stored. Not seen in any file here.
