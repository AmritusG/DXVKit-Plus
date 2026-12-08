//! Media sources: probe a path, then decode frame `n` into something a GPU uploads directly.
//!
//! | Path | Decoder | Decoded as |
//! |---|---|---|
//! | `.mov` with a `Hap*` track | [`crate::hap`] (Vidvox spec) | BC1 / BC3 / BC7 / BC4 / BC6H block planes |
//! | `.mov` with a `DXD3`/`DXD4`/`DXDI` track | [`crate::dxv`] (port of DXVKit) | BC1 / BC3 / BC4 + BC5 / BC5 + BC5 block planes |
//! | `.lmbd` (LMB7) | [`crate::lmbd`] (`docs/LMBD.md`) | one BC7 block plane |
//! | any other movie the platform reads | a [`Backend`] (macOS: `dxvkit-plus-apple`) | a platform frame, imported zero-copy |
//! | a folder of numbered PNGs | image sequence, frame rate chosen on import | RGBA8 |
//! | one PNG | a still | RGBA8 |
//!
//! [`Decoded::to_rgba`] turns any CPU-decoded frame (blocks or RGBA8) into straight RGBA8 on the
//! CPU when asked — the oracle for the GPU path, and the route for tools without a GPU.

use crate::backend::{Backend, CpuFrame, NativeDecoder, NativeFrame, PixelLayout};
use crate::container::{Codec, DamagedTrack, Movie, VideoTrack};
use crate::error::MediaError;
use crate::hap;
use crate::time::FrameRate;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Kind of a probed source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub enum SourceKind {
    Hap = 0,
    Native = 1,
    ImageSequence = 2,
    Still = 3,
    /// A DXV movie (DXV3 or legacy DXV1/2): block streams, see [`crate::dxv`].
    Dxv = 4,
    /// An LMBD file (profile LMB7): BC7 blocks.
    Lmbd = 5,
}

/// What a probe learned about a path.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct MediaInfo {
    pub path: String,
    pub kind: SourceKind,
    /// Sample-entry FourCC, or the image extension.
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    #[serde(serialize_with = "ser_rate")]
    pub rate: FrameRate,
    /// Whether the source can carry alpha (HAP Alpha / Q Alpha / Alpha-only / R, ProRes 4444 with
    /// depth 32, RGBA images).
    pub has_alpha: bool,
    /// The embedded timecode track's start (QuickTime `tmcd`), if any.
    pub timecode: Option<crate::container::TimecodeStart>,
    /// The video track that plays: its index among the movie's video tracks in file order
    /// ([`VideoTrack::index`]); `None` for files that are not movies we parse (stills, sequences,
    /// LMBD, and files only the platform backend reads). 0.9.0.
    pub track: Option<u32>,
    /// A DXV clip's variant, from its first packet (the packet decides, DXVKit spec 2.2); `None`
    /// for other clips and for a first packet that states no variant. 0.9.0.
    pub dxv_variant: Option<crate::dxv::Variant>,
    /// The alpha the clip states ([`StatedAlpha`]). 0.9.0.
    pub alpha: StatedAlpha,
    /// The codec's display name ([`crate::names::codec_label`]: Swift Glance's names, else the
    /// FourCC; `LMB7` / `LMBX`, `PNG`). 0.9.0.
    pub codec_name: String,
    /// The container's display name ([`crate::names::container_name`]). 0.9.0.
    pub container_name: String,
    /// The movie's sound tracks, file order, damaged ones included (`crate::audio`; empty for
    /// files that are not movies we parse). 0.11.0.
    pub audio: Vec<crate::audio::AudioInfo>,
}

impl Default for MediaInfo {
    fn default() -> Self {
        MediaInfo {
            path: String::new(),
            kind: SourceKind::Native,
            codec: String::new(),
            width: 0,
            height: 0,
            frames: 0,
            rate: FrameRate::FPS_30,
            has_alpha: false,
            timecode: None,
            track: None,
            dxv_variant: None,
            alpha: StatedAlpha::None,
            codec_name: String::new(),
            container_name: String::new(),
            audio: Vec::new(),
        }
    }
}

/// The alpha a clip states, as a viewer reports it (Swift Glance: "Alpha Type: Straight (HAP)", the
/// stated mode of ProRes 4444 / HEVC with alpha, or the user's choice for DXV). `#[repr(u32)]` with
/// fixed values (C ABI; pinned by `tests/abi.rs`). 0.9.0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub enum StatedAlpha {
    /// No alpha: an opaque clip.
    #[default]
    None = 0,
    /// Alpha, colour stored straight: HAP Alpha / Q Alpha / Alpha-only / R (the HAP
    /// specification), LMBD (`docs/LMBD.md`), PNG, and native clips whose format description says
    /// so or says nothing about the mode (Swift Glance's rule, `AlphaType.probeAVFoundation`).
    Straight = 1,
    /// Alpha, colour stored premultiplied: native clips whose format description says so
    /// (`kCMFormatDescriptionAlphaChannelMode_PremultipliedAlpha`).
    Premultiplied = 2,
    /// Alpha, mode not stated by the file: DXV DXT5 / YG10 / legacy DXT5 (DXVKit spec 8.5) — the
    /// user's choice ([`AlphaMode`]).
    Unstated = 3,
}

fn ser_rate<S: serde::Serializer>(r: &FrameRate, s: S) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeStruct;
    let mut st = s.serialize_struct("rate", 2)?;
    st.serialize_field("num", &r.num)?;
    st.serialize_field("den", &r.den)?;
    st.end()
}

/// How the colour of a clip with alpha is read. DXV files carry no straight / premultiplied flag
/// (DXVKit spec 8.5), so it is a per-clip choice, like Resolume Arena's per-clip "Alpha Type". The
/// output is always straight RGBA.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub enum AlphaMode {
    /// Colour stored straight — Resolume Alley's convention: shown as stored. The default.
    #[default]
    Straight = 0,
    /// Colour stored premultiplied by alpha: un-premultiplied on output
    /// ([`crate::bc::unpremul`]: `min(255, round(c * 255 / a))`).
    Premultiplied = 1,
}

/// Import options: the image-sequence frame rate (chosen on import), the platform backend for
/// native codecs (none = native codecs are `Unsupported`), how the colour of DXV clips that carry
/// alpha (DXT5, YG10, legacy DXT5) is read, and which video track of a movie plays.
#[derive(Clone)]
pub struct ImportOptions {
    pub sequence_rate: FrameRate,
    pub backend: Option<Arc<dyn Backend>>,
    pub alpha_mode: AlphaMode,
    /// The video track to open, by its index among the movie's video tracks in file order
    /// ([`VideoTrack::index`]). `None` (the default): Swift Glance's order — the first DXV track;
    /// else the first video track if it is HAP; else the platform backend on the file. A chosen
    /// native track must be the first video track (the platform decoder plays that one). 0.9.0.
    pub track: Option<u32>,
}

impl Default for ImportOptions {
    fn default() -> Self {
        ImportOptions { sequence_rate: FrameRate::FPS_30, backend: None, alpha_mode: AlphaMode::Straight, track: None }
    }
}

impl std::fmt::Debug for ImportOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImportOptions")
            .field("sequence_rate", &self.sequence_rate)
            .field("backend", &self.backend.as_ref().map(|b| b.name()))
            .field("alpha_mode", &self.alpha_mode)
            .field("track", &self.track)
            .finish()
    }
}

/// Image extensions a sequence / still may use (only PNG decodes; the rest report `Unsupported`).
pub const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "tif", "tiff", "exr", "gif", "bmp", "webp", "heic"];
/// Most frames an image sequence may have.
pub const MAX_SEQUENCE: usize = 1 << 20;

fn ext_of(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default()
}

/// The numbered images of a folder, in numeric order of the LAST digit run of each name
/// (`shot_0009.png` < `shot_0010.png`); files without digits sort after, by name.
pub fn sequence_files(dir: &Path) -> Result<Vec<PathBuf>, MediaError> {
    let rd = std::fs::read_dir(dir).map_err(|e| MediaError::Io(format!("{}: {e}", dir.display())))?;
    let mut files: Vec<(u64, String, PathBuf)> = Vec::new();
    for entry in rd {
        let p = entry.map_err(|e| MediaError::Io(e.to_string()))?.path();
        if !p.is_file() || !IMAGE_EXTS.contains(&ext_of(&p).as_str()) {
            continue;
        }
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_string();
        let digits: String =
            stem.chars().rev().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect();
        let n = digits.parse::<u64>().unwrap_or(u64::MAX);
        files.push((n, stem, p));
        if files.len() > MAX_SEQUENCE {
            return Err(MediaError::Invalid(format!("{}: more than {MAX_SEQUENCE} images", dir.display())));
        }
    }
    files.sort();
    Ok(files.into_iter().map(|(_, _, p)| p).collect())
}

/// Decode one image file to straight RGBA8.
pub fn load_image(path: &Path) -> Result<(u32, u32, Vec<u8>), MediaError> {
    let ext = ext_of(path);
    if ext != "png" {
        return Err(MediaError::Unsupported(format!("{}: .{ext} images (only PNG decodes in this build)", path.display())));
    }
    let file = std::fs::File::open(path).map_err(|e| MediaError::Io(format!("{}: {e}", path.display())))?;
    let mut dec = png::Decoder::new(std::io::BufReader::new(file));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().map_err(|e| MediaError::Image(format!("{}: {e}", path.display())))?;
    let (w, h) = (reader.info().width, reader.info().height);
    if w == 0 || h == 0 || w > crate::MAX_DIMENSION || h > crate::MAX_DIMENSION {
        return Err(MediaError::Image(format!("{}: size {w}x{h} out of range", path.display())));
    }
    let size = reader.output_buffer_size().ok_or_else(|| MediaError::Image("image too large".into()))?;
    let mut buf = vec![0u8; size];
    let info = reader.next_frame(&mut buf).map_err(|e| MediaError::Image(format!("{}: {e}", path.display())))?;
    let px = (w as usize).saturating_mul(h as usize);
    let src = buf.get(..info.buffer_size()).unwrap_or_default();
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => src.to_vec(),
        png::ColorType::Rgb => src.chunks_exact(3).filter_map(|p| <[u8; 3]>::try_from(p).ok()).flat_map(|[r, g, b]| [r, g, b, 255]).collect(),
        png::ColorType::GrayscaleAlpha => src.chunks_exact(2).filter_map(|p| <[u8; 2]>::try_from(p).ok()).flat_map(|[v, a]| [v, v, v, a]).collect(),
        png::ColorType::Grayscale => src.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        png::ColorType::Indexed => return Err(MediaError::Image("indexed PNG not expanded".into())),
    };
    if rgba.len() != px.saturating_mul(4) {
        return Err(MediaError::Image(format!("{}: decoded {} bytes for {w}x{h}", path.display(), rgba.len())));
    }
    Ok((w, h, rgba))
}

fn png_size(path: &Path) -> Result<(u32, u32), MediaError> {
    let file = std::fs::File::open(path).map_err(|e| MediaError::Io(format!("{}: {e}", path.display())))?;
    let reader = png::Decoder::new(std::io::BufReader::new(file)).read_info().map_err(|e| MediaError::Image(format!("{}: {e}", path.display())))?;
    Ok((reader.info().width, reader.info().height))
}

/// Probe `path` without decoding pixels (movies: the container + the backend; images: headers).
///
/// The content decides, the name only where the content cannot tell (0.9.0): a folder is an image
/// sequence; a file with the LMBD magic is LMBD; a QuickTime / MP4 movie is routed by its tracks
/// ([`ImportOptions::track`], else Swift Glance's order); a PNG by its signature is a still; then
/// an image extension names an image this build reads or not; anything else goes to the platform
/// backend. A movie our parser cannot read is offered to the backend too, unless a DXV or HAP
/// track was identified in it (the platform decodes neither): then our parser's error stands.
pub fn probe(path: &str, opts: &ImportOptions) -> Result<MediaInfo, MediaError> {
    let p = Path::new(path);
    let base = MediaInfo { path: path.into(), container_name: crate::names::container_name(p), ..MediaInfo::default() };
    if p.is_dir() {
        let files = sequence_files(p)?;
        let first = files.first().ok_or_else(|| MediaError::Invalid(format!("{path}: no images in folder")))?;
        if ext_of(first) != "png" {
            return Err(MediaError::Unsupported(format!("{path}: .{} sequences (only PNG decodes in this build)", ext_of(first))));
        }
        let (width, height) = png_size(first)?;
        let frames = u32::try_from(files.len()).unwrap_or(u32::MAX);
        return Ok(MediaInfo {
            kind: SourceKind::ImageSequence,
            codec: "png".into(),
            codec_name: "PNG".into(),
            width,
            height,
            frames,
            rate: opts.sequence_rate,
            has_alpha: true,
            alpha: StatedAlpha::Straight,
            ..base
        });
    }
    if !p.exists() {
        return Err(MediaError::Io(format!("{path}: no such file")));
    }
    if starts_with_magic(p, crate::lmbd::is_lmbd) {
        let f = crate::lmbd::LmbdFile::open(p)?;
        let h = f.header();
        let codec = if h.profile == crate::lmbd::Profile::Lmbx { "LMBX" } else { "LMB7" };
        return Ok(MediaInfo {
            kind: SourceKind::Lmbd,
            codec: codec.into(),
            codec_name: codec.into(),
            width: h.width,
            height: h.height,
            frames: h.frame_count,
            rate: h.rate(),
            has_alpha: true,
            alpha: StatedAlpha::Straight,
            ..base
        });
    }
    match Movie::open_all(p) {
        Ok(movie) => probe_movie(base, &movie, opts),
        Err(MediaError::NotMovie | MediaError::NoVideoTrack) => {
            let ext = ext_of(p);
            if starts_with_magic(p, |b| b == PNG_SIGNATURE) || IMAGE_EXTS.contains(&ext.as_str()) {
                return probe_image(base, &ext, opts);
            }
            // Not a QuickTime / MP4 we parse: the platform may still read it.
            probe_backend(MediaInfo { codec: ext, ..base }, opts, None)
        }
        // The moov itself does not parse: the backend, unless the atom headers name DXV / HAP.
        Err(e @ MediaError::Corrupt(_)) => match crate::container::first_video_fourcc(p).map(Codec::of) {
            Some(Codec::Dxv | Codec::Hap) => Err(e),
            _ => probe_backend(base, opts, Some(e)),
        },
        Err(e) => Err(e),
    }
}

const PNG_SIGNATURE: &[u8] = b"\x89PNG";

/// A still (PNG decodes; other image formats are named and refused).
fn probe_image(base: MediaInfo, ext: &str, opts: &ImportOptions) -> Result<MediaInfo, MediaError> {
    let p = Path::new(&base.path);
    if !starts_with_magic(p, |b| b == PNG_SIGNATURE) && ext != "png" {
        return Err(MediaError::Unsupported(format!("{}: .{ext} images (only PNG decodes in this build)", base.path)));
    }
    let (width, height) = png_size(p)?;
    Ok(MediaInfo {
        kind: SourceKind::Still,
        codec: "png".into(),
        codec_name: "PNG".into(),
        width,
        height,
        frames: 1,
        rate: opts.sequence_rate,
        has_alpha: true,
        alpha: StatedAlpha::Straight,
        ..base
    })
}

/// The track that plays a movie: the chosen one, or Swift Glance's order.
enum Pick<'a> {
    Track(&'a VideoTrack),
    Damaged(&'a DamagedTrack),
    /// The platform backend on the file.
    Backend,
}

fn pick<'a>(movie: &'a Movie, opts: &ImportOptions) -> Result<Pick<'a>, MediaError> {
    let at = |i: u32| -> Option<Pick<'a>> { movie.track_at(i).map(Pick::Track).or_else(|| movie.damaged.iter().find(|d| d.index == i).map(Pick::Damaged)) };
    if let Some(i) = opts.track {
        return at(i).ok_or_else(|| MediaError::Invalid(format!("track {i}: the movie has {} video tracks", movie.video_track_count())));
    }
    let codec_at =
        |i: u32| -> Option<Codec> { movie.track_at(i).map(|t| t.codec).or_else(|| movie.damaged.iter().find(|d| d.index == i).and_then(DamagedTrack::codec)) };
    let n = movie.video_track_count();
    // A DXV / HAP track the order reaches but whose tables do not parse: nothing else of the movie
    // is tried on the platform (it decodes neither); its error stands if no other track plays.
    let mut damaged: Option<Pick<'a>> = None;
    // 1. The first DXV track anywhere (DXVKit mov.c: the first trak whose entry is DXV).
    if let Some(i) = (0..n).find(|&i| codec_at(i) == Some(Codec::Dxv)) {
        match at(i) {
            Some(Pick::Track(t)) => return Ok(Pick::Track(t)),
            other => damaged = other,
        }
    }
    // 2. HAP only when the first video track is HAP (HAPDemuxer.parseMoov takes the first video trak).
    if codec_at(0) == Some(Codec::Hap) {
        return Ok(match at(0) {
            Some(Pick::Track(t)) => Pick::Track(t),
            other => damaged.or(other).unwrap_or(Pick::Backend),
        });
    }
    // 3. The OS decoder on the file, with our view of its first video track when that parsed.
    Ok(match (at(0), damaged) {
        (Some(Pick::Track(t)), _) => Pick::Track(t),
        (_, Some(d)) => d,
        (Some(d), None) => d,
        (None, None) => Pick::Backend,
    })
}

/// A movie's sound tracks as `MediaInfo::audio` lists them (0.11.0).
pub fn audio_infos(movie: &Movie) -> Vec<crate::audio::AudioInfo> {
    use crate::audio::{AudioCodec, AudioInfo};
    let mut out: Vec<AudioInfo> = movie
        .audio
        .iter()
        .map(|t| AudioInfo {
            index: t.index,
            track_id: t.track_id,
            fourcc: String::from_utf8_lossy(&t.fourcc).into_owned(),
            codec: t.codec,
            codec_name: crate::names::audio_codec_label(t),
            channels: t.channels,
            sample_rate: t.timing.rate,
            bits: t.bits,
            frames: t.timing.frame_count(),
            error: t.pcm.and_then(|f| f.supported().err()),
        })
        .collect();
    out.extend(movie.damaged_audio.iter().map(|d| AudioInfo {
        index: d.index,
        fourcc: d.fourcc.map(|f| String::from_utf8_lossy(&f).into_owned()).unwrap_or_default(),
        codec: AudioCodec::Other,
        codec_name: d.fourcc.map(|f| crate::names::codec_label(&f)).unwrap_or_default(),
        error: Some(d.error.to_string()),
        ..AudioInfo::default()
    }));
    out.sort_by_key(|a| a.index);
    out
}

fn probe_movie(base: MediaInfo, movie: &Movie, opts: &ImportOptions) -> Result<MediaInfo, MediaError> {
    let base = MediaInfo { audio: audio_infos(movie), ..base };
    let track = match pick(movie, opts)? {
        Pick::Track(t) => t,
        // A damaged DXV / HAP track: our parser's error (the platform decodes neither format).
        Pick::Damaged(d) if matches!(d.codec(), Some(Codec::Dxv | Codec::Hap)) => return Err(d.error.clone()),
        Pick::Damaged(d) => {
            if opts.track.is_some_and(|i| i != 0) {
                return Err(d.error.clone());
            }
            let codec = d.fourcc.map(|f| String::from_utf8_lossy(&f).into_owned()).unwrap_or_default();
            let codec_name = d.fourcc.map(|f| crate::names::codec_label(&f)).unwrap_or_default();
            return probe_backend(MediaInfo { codec, codec_name, timecode: movie.timecode, ..base }, opts, Some(d.error.clone()));
        }
        Pick::Backend => return probe_backend(MediaInfo { timecode: movie.timecode, ..base }, opts, None),
    };
    let kind = match track.codec {
        Codec::Dxv => SourceKind::Dxv,
        Codec::Hap => SourceKind::Hap,
        Codec::Native => SourceKind::Native,
    };
    if kind == SourceKind::Native && track.index != 0 {
        return Err(MediaError::Unsupported(format!("{}: track {}: the platform decoder plays the movie's first video track only", base.path, track.index)));
    }
    let dxv_variant = if kind == SourceKind::Dxv { dxv_first_variant(movie, track) } else { None };
    let has_alpha = match track.codec {
        Codec::Hap => hap_alpha(&track.fourcc),
        Codec::Dxv => dxv_variant.is_none_or(|v| v.has_alpha()),
        Codec::Native => native_alpha(track),
    };
    let alpha = match (track.codec, has_alpha) {
        (_, false) => StatedAlpha::None,
        (Codec::Dxv, true) => StatedAlpha::Unstated,
        (_, true) => StatedAlpha::Straight,
    };
    let mut info = MediaInfo {
        kind,
        codec: String::from_utf8_lossy(&track.fourcc).into_owned(),
        codec_name: crate::names::track_codec_label(movie, track),
        width: track.width,
        height: track.height,
        // The frames that play and their exact rate (`crate::timing`, 0.10.0).
        frames: track.frames(),
        rate: track.timing.rate,
        has_alpha,
        timecode: movie.timecode,
        track: Some(track.index),
        dxv_variant,
        alpha,
        ..base
    };
    if kind == SourceKind::Native {
        native_probe(&mut info, track, opts)?;
    }
    Ok(info)
}

/// A file only the platform backend reads (its size, length, rate and alpha from the backend).
/// `ours`: our own parser's error, returned when there is no backend to ask or the backend cannot
/// read the file either (it says what is wrong with the file; the backend's refusal does not).
fn probe_backend(mut info: MediaInfo, opts: &ImportOptions, ours: Option<MediaError>) -> Result<MediaInfo, MediaError> {
    let Some(backend) = opts.backend.as_ref() else { return Err(ours.unwrap_or_else(|| no_backend(&info.path))) };
    let dec = match backend.open(Path::new(&info.path), PixelLayout::Bgra) {
        Ok(d) => d,
        Err(e) => return Err(ours.unwrap_or(e)),
    };
    let n = dec.info();
    info.kind = SourceKind::Native;
    info.track = None;
    info.width = n.width;
    info.height = n.height;
    info.frames = n.frame_count;
    info.rate = FrameRate::new(i64::from(n.frame_duration.1), n.frame_duration.0);
    info.alpha = n.alpha;
    info.has_alpha = n.alpha != StatedAlpha::None;
    Ok(info)
}

/// Whether the file's first 4 bytes pass `test` (the LMBD magic, the PNG signature).
fn starts_with_magic(p: &Path, test: impl Fn(&[u8]) -> bool) -> bool {
    use std::io::Read;
    let mut b = [0u8; 4];
    std::fs::File::open(p).and_then(|mut f| f.read_exact(&mut b)).is_ok() && test(&b)
}

/// The variant of a DXV track's first packet (the packet decides, DXVKit spec 2.2); `None` for an
/// empty or unreadable first packet.
fn dxv_first_variant(movie: &Movie, track: &VideoTrack) -> Option<crate::dxv::Variant> {
    let mut packet = Vec::new();
    movie.read_sample(track, 0, &mut packet).ok()?;
    crate::dxv::parse_header(&packet).ok().map(|h| h.variant)
}

/// Whether a HAP FourCC can carry alpha (HAP Alpha, HAP Q Alpha, HAP Alpha-Only, HAP R).
fn hap_alpha(fourcc: &[u8; 4]) -> bool {
    matches!(fourcc, b"Hap5" | b"HapM" | b"HapA" | b"Hap7")
}

/// Whether a native track carries alpha: ProRes 4444 / 4444 XQ (and the other alpha-capable
/// entries) with depth 32, QuickTime's rule.
fn native_alpha(track: &VideoTrack) -> bool {
    track.depth == 32 && matches!(&track.fourcc, b"ap4h" | b"ap4x" | b"png " | b"raw " | b"rle " | b"BGRA" | b"hvc1" | b"hev1")
}

/// The layout a native clip is decoded in. 8-bit 4:2:0 planes (no conversion at all) only for the
/// codecs that are 4:2:0 (H.264, HEVC) and carry no alpha; everything else — ProRes 422 / 4444,
/// MJPEG (4:2:2 / 4:4:4), unknown files — as BGRA converted inside the platform decoder, so no
/// chroma resolution is thrown away. Both layouts are imported zero-copy.
pub fn layout_for(fourcc: &[u8], has_alpha: bool) -> PixelLayout {
    let yuv420 = matches!(fourcc, b"avc1" | b"avc3" | b"hvc1" | b"hev1");
    if yuv420 && !has_alpha { PixelLayout::Yuv420 { full_range: false } } else { PixelLayout::Bgra }
}

fn no_backend(path: &str) -> MediaError {
    MediaError::Unsupported(format!("{path}: native codecs need a platform backend (macOS: dxvkit-plus-apple; Windows: planned)"))
}

fn native_probe(info: &mut MediaInfo, track: &VideoTrack, opts: &ImportOptions) -> Result<(), MediaError> {
    // The platform must be able to open it. Frames and rate are the track's timing (the decoder
    // numbers its frames by the same timing, built from the same tables); the count is the one the
    // decoder serves when the two differ (never more than the container's frames).
    let backend = opts.backend.as_ref().ok_or_else(|| no_backend(&info.path))?;
    let dec = backend.open(Path::new(&info.path), layout_for(info.codec.as_bytes(), info.has_alpha))?;
    if track.frame_rate().is_none() {
        let (v, ts) = dec.info().frame_duration;
        info.rate = FrameRate::new(i64::from(ts), v);
    }
    if dec.info().frame_count > 0 {
        info.frames = info.frames.min(dec.info().frame_count);
    }
    // The alpha as the platform's format description states it (Swift Glance's rule), when the
    // backend can tell; else the sample entry's (depth 32 on an alpha-capable codec).
    let stated = dec.info().alpha;
    if stated != StatedAlpha::None || !info.has_alpha {
        info.alpha = stated;
        info.has_alpha = stated != StatedAlpha::None;
    }
    Ok(())
}

/// GPU-ready pixel formats of a CPU-decoded plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub enum PixelFormat {
    /// DXT1, 8 bytes per 4x4 block.
    Bc1 = 0,
    /// DXT5, 16 bytes per block.
    Bc3 = 1,
    /// One channel, 8 bytes per block.
    Bc4 = 2,
    /// Two channels, 16 bytes per block.
    Bc5 = 3,
    /// HDR RGB, unsigned half float, 16 bytes per block.
    Bc6hUfloat = 4,
    /// HDR RGB, signed half float, 16 bytes per block.
    Bc6hSfloat = 5,
    /// BPTC, 16 bytes per block.
    Bc7 = 6,
    /// Uncompressed straight RGBA8.
    Rgba8 = 7,
    /// An LMBX frame bitstream (`crate::lmbx`), variable size, decoded by a compute pass (or on
    /// the CPU): not a texture. `Plane::width` / `height` are the coded size.
    LmbxBitstream = 8,
}

impl PixelFormat {
    /// Block-compressed texture data (BC1..BC7).
    pub fn is_compressed(self) -> bool {
        !matches!(self, PixelFormat::Rgba8 | PixelFormat::LmbxBitstream)
    }
    /// Bytes per 4x4 block (BC), per pixel (RGBA8), or 1 (a byte stream).
    pub fn unit_bytes(self) -> u32 {
        match self {
            PixelFormat::Bc1 | PixelFormat::Bc4 => 8,
            PixelFormat::Rgba8 => 4,
            PixelFormat::LmbxBitstream => 1,
            _ => 16,
        }
    }
}

/// How a decoded frame becomes RGBA (on the GPU, or on the CPU by [`Decoded::to_rgba`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Shading {
    /// RGBA as stored; `opaque` forces alpha to 1 (HAP "RGB").
    Rgba { opaque: bool },
    /// HAP Q: scaled YCoCg in BC3 (+ a BC4 alpha plane for HAP Q Alpha).
    HapYcocg { alpha: bool },
    /// HAP Alpha-Only: one BC4 channel (shown as grey).
    AlphaOnly,
    /// HAP HDR (BC6H).
    Hdr,
    /// RGBA stored premultiplied (DXV DXT5 read with [`AlphaMode::Premultiplied`]): shown
    /// un-premultiplied ([`crate::bc::unpremul`]).
    RgbaPremultiplied,
    /// LMBX: one [`PixelFormat::LmbxBitstream`] plane, decoded per tile (`crate::lmbx`).
    Lmbx,
    /// DXV High Quality (YCG6 / YG10): a Y BC4 plane (YG10: Y + A BC5) and a CoCg BC5 plane at half
    /// size, DXVKit spec 8.4 (exact BC4 palettes, nearest chroma, midpoint 127.5, out-of-gamut
    /// folding, round half up). `premultiplied`: YG10 read with [`AlphaMode::Premultiplied`].
    DxvYcocg { alpha: bool, premultiplied: bool },
}

/// One plane to upload (block-compressed or RGBA8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plane {
    pub format: PixelFormat,
    /// Texture size (BC: multiples of 4).
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Plane {
    /// Bytes per row of 4x4 blocks (BC) or of pixels (RGBA8).
    pub fn bytes_per_row(&self) -> u32 {
        if self.format.is_compressed() { self.width.div_ceil(4).saturating_mul(self.format.unit_bytes()) } else { self.width.saturating_mul(4) }
    }
    pub fn rows(&self) -> u32 {
        if self.format.is_compressed() { self.height.div_ceil(4) } else { self.height }
    }
}

/// A decoded frame, ready for the GPU.
#[derive(Clone, Debug)]
pub enum Decoded {
    /// CPU-decoded planes (HAP blocks, RGBA8 images), uploaded as-is.
    Planes { index: u32, width: u32, height: u32, shading: Shading, planes: Vec<Plane> },
    /// A platform frame, imported zero-copy by the backend's crate.
    Native(NativeFrame),
}

impl Decoded {
    pub fn index(&self) -> u32 {
        match self {
            Decoded::Planes { index, .. } => *index,
            Decoded::Native(f) => f.index,
        }
    }
    /// Display size.
    pub fn size(&self) -> (u32, u32) {
        match self {
            Decoded::Planes { width, height, .. } => (*width, *height),
            Decoded::Native(f) => (f.width, f.height),
        }
    }
    /// Bytes held in CPU memory (cache accounting).
    pub fn cpu_bytes(&self) -> usize {
        match self {
            Decoded::Planes { planes, .. } => planes.iter().map(|p| p.data.len()).sum(),
            Decoded::Native(_) => 0,
        }
    }
    /// The frame as straight RGBA8 (`width * 4` stride), decoded on the CPU. Block planes decode
    /// with the integer BC1 / BC3 / BC4 conventions in [`crate::bc`] and the BC7 decoder in
    /// [`crate::bc7`]; HDR (BC6H) and native frames are `Unsupported` here (their GPU paths are
    /// verified separately).
    pub fn to_rgba(&self) -> Result<Vec<u8>, MediaError> {
        match self {
            Decoded::Planes { width, height, shading, planes, .. } => planes_to_rgba(*shading, planes, *width, *height),
            Decoded::Native(_) => Err(MediaError::Unsupported("CPU RGBA of a native frame (read it through its backend)".into())),
        }
    }
}

/// 16 RGBA pixels of block `i` of a plane (alpha-only planes come back as `[a, a, a, a]`).
fn block_rgba(plane: &Plane, i: usize) -> Result<[[u8; 4]; 16], MediaError> {
    use crate::bc::{bc1_block, bc4_block};
    let n = plane.format.unit_bytes() as usize;
    let s = i.saturating_mul(n);
    let blk = plane.data.get(s..s.saturating_add(n)).ok_or_else(|| MediaError::Invalid("block stream too short".into()))?;
    Ok(match plane.format {
        PixelFormat::Bc1 => bc1_block(blk, false),
        PixelFormat::Bc3 => {
            let mut c = bc1_block(blk.get(8..).unwrap_or_default(), true);
            for (p, a) in c.iter_mut().zip(bc4_block(blk)) {
                p[3] = a;
            }
            c
        }
        PixelFormat::Bc4 => bc4_block(blk).map(|a| [a, a, a, a]),
        PixelFormat::Bc7 => crate::bc7::bc7_block(blk),
        other => return Err(MediaError::Unsupported(format!("CPU decode of {other:?} blocks"))),
    })
}

/// CPU decode of block / RGBA8 planes to straight RGBA8 (the oracle of the GPU conversion).
pub fn planes_to_rgba(shading: Shading, planes: &[Plane], width: u32, height: u32) -> Result<Vec<u8>, MediaError> {
    match shading {
        Shading::DxvYcocg { alpha, premultiplied } => {
            let variant = if alpha { crate::dxv::Variant::Yg10 } else { crate::dxv::Variant::Ycg6 };
            let layout = crate::dxv::Layout::new(variant, width, height).map_err(dxv_error)?;
            let plane = |i: usize| planes.get(i).map(|p| p.data.clone()).ok_or_else(|| MediaError::Invalid("DXV HQ frame needs two planes".into()));
            let blocks = crate::dxv::Blocks { layout, planes: [plane(0)?, plane(1)?], used: 0 };
            let mut rgba = crate::dxv::rgba::blocks_to_rgba(&blocks, false).map_err(dxv_error)?;
            if premultiplied {
                unpremultiply(&mut rgba);
            }
            return Ok(rgba);
        }
        Shading::RgbaPremultiplied => {
            let mut rgba = planes_to_rgba(Shading::Rgba { opaque: false }, planes, width, height)?;
            unpremultiply(&mut rgba);
            return Ok(rgba);
        }
        Shading::Lmbx => {
            let p = planes.first().ok_or_else(|| MediaError::Invalid("LMBX frame without its bitstream".into()))?;
            return crate::lmbx::decode_rgba8(&p.data, width, height, true);
        }
        _ => {}
    }
    let (w, h) = (width as usize, height as usize);
    let first = planes.first().ok_or_else(|| MediaError::Invalid("frame without planes".into()))?;
    if first.format == PixelFormat::Rgba8 {
        let mut v = first.data.get(..w.saturating_mul(h).saturating_mul(4)).ok_or_else(|| MediaError::Invalid("RGBA plane too short".into()))?.to_vec();
        if shading == (Shading::Rgba { opaque: true }) {
            v.chunks_exact_mut(4).filter_map(|p| p.get_mut(3)).for_each(|a| *a = 255);
        }
        return Ok(v);
    }
    let mut out = vec![0u8; w.saturating_mul(h).saturating_mul(4)];
    // Blocks per row of the plane (its texture can be wider than the picture: DXV codes to 16).
    let stride = (first.width as usize).div_ceil(4);
    for by in 0..h.div_ceil(4) {
        for bx in 0..w.div_ceil(4) {
            let block = by.saturating_mul(stride).saturating_add(bx);
            let mut px = block_rgba(first, block)?;
            match shading {
                Shading::Rgba { opaque: true } => px.iter_mut().for_each(|p| p[3] = 255),
                Shading::Rgba { opaque: false } => {}
                Shading::HapYcocg { alpha } => {
                    // The exact (unrounded) BC3 palette, in whole thirds and 35ths.
                    let n = first.format.unit_bytes() as usize;
                    let s = block.saturating_mul(n);
                    let exact = crate::bc::bc3_block_exact(first.data.get(s..s.saturating_add(n)).unwrap_or_default());
                    let a = if alpha { planes.get(1).map(|p| block_rgba(p, block)).transpose()? } else { None };
                    for (i, p) in px.iter_mut().enumerate() {
                        let [r, g, b] = hap::ycocg_scaled_exact(exact.get(i).copied().unwrap_or_default());
                        let al = a.as_ref().and_then(|a| a.get(i)).map(|q| q[0]).unwrap_or(255);
                        *p = [r, g, b, al];
                    }
                }
                Shading::AlphaOnly => px.iter_mut().for_each(|p| p[3] = 255),
                Shading::Hdr => return Err(MediaError::Unsupported("CPU decode of HDR (BC6H) frames".into())),
                Shading::RgbaPremultiplied | Shading::DxvYcocg { .. } | Shading::Lmbx => {} // handled above
            }
            for (i, p) in px.iter().enumerate() {
                let (x, y) = (bx.saturating_mul(4).saturating_add(i % 4), by.saturating_mul(4).saturating_add(i / 4));
                if x < w && y < h {
                    let o = y.saturating_mul(w).saturating_add(x).saturating_mul(4);
                    if let Some(d) = out.get_mut(o..o.saturating_add(4)) {
                        d.copy_from_slice(p);
                    }
                }
            }
        }
    }
    Ok(out)
}

/// Straight RGBA from premultiplied, in place ([`crate::bc::unpremul`] per colour channel).
fn unpremultiply(rgba: &mut [u8]) {
    for p in rgba.chunks_exact_mut(4) {
        if let [r, g, b, a] = p {
            (*r, *g, *b) = (crate::bc::unpremul(*r, *a), crate::bc::unpremul(*g, *a), crate::bc::unpremul(*b, *a));
        }
    }
}

fn dxv_error(e: crate::dxv::DxvError) -> MediaError {
    MediaError::Dxv(e.to_string())
}

/// How a DXV variant is shaded, read with `mode`.
fn dxv_shading(variant: crate::dxv::Variant, mode: AlphaMode) -> Shading {
    use crate::dxv::Variant;
    let premultiplied = mode == AlphaMode::Premultiplied;
    match variant {
        Variant::Dxt1 | Variant::LegacyDxt1 => Shading::Rgba { opaque: true },
        Variant::Dxt5 | Variant::LegacyDxt5 if premultiplied => Shading::RgbaPremultiplied,
        Variant::Dxt5 | Variant::LegacyDxt5 => Shading::Rgba { opaque: false },
        Variant::Ycg6 => Shading::DxvYcocg { alpha: false, premultiplied: false },
        Variant::Yg10 => Shading::DxvYcocg { alpha: true, premultiplied },
    }
}

fn dxv_pixel_format(f: crate::dxv::BlockFormat) -> Result<PixelFormat, MediaError> {
    use crate::dxv::BlockFormat;
    match f {
        BlockFormat::Bc1 => Ok(PixelFormat::Bc1),
        BlockFormat::Bc3 => Ok(PixelFormat::Bc3),
        BlockFormat::Bc4 => Ok(PixelFormat::Bc4),
        BlockFormat::Bc5 => Ok(PixelFormat::Bc5),
        BlockFormat::None => Err(MediaError::Dxv("plane without a block format".into())),
    }
}

/// The frame layout of a DXV variant at `width` x `height`: planes at the coded size (rounded up
/// to 16), the HQ chroma plane at half of it.
fn dxv_layout(variant: crate::dxv::Variant, width: u32, height: u32, mode: AlphaMode) -> Result<FrameLayout, MediaError> {
    let l = crate::dxv::Layout::new(variant, width, height).map_err(dxv_error)?;
    let planes = (0..l.plane_count)
        .map(|i| {
            let format = dxv_pixel_format(l.format.get(i).copied().unwrap_or(crate::dxv::BlockFormat::None))?;
            Ok(PlaneLayout { format, width: l.pixels_x.get(i).copied().unwrap_or(0), height: l.pixels_y.get(i).copied().unwrap_or(0) })
        })
        .collect::<Result<Vec<_>, MediaError>>()?;
    Ok(FrameLayout { width, height, shading: dxv_shading(variant, mode), planes })
}

/// A decoder for one source. `fork` gives an independent decoder for a worker thread (stateless
/// codecs) or `None` when the decoder is sequential (native readers share one).
pub trait FrameSource: Send {
    fn info(&self) -> &MediaInfo;
    fn decode(&mut self, frame: u32) -> Result<Decoded, MediaError>;
    fn fork(&self) -> Option<Box<dyn FrameSource>>;
    /// What "frame n" means for this source (`crate::timing`): every frame's real start, the exact
    /// rate, and (movies) the sample that shows it. 0.10.0; the default is the grid of
    /// [`MediaInfo::frames`] at [`MediaInfo::rate`].
    fn timing(&self) -> crate::timing::FrameTiming {
        let info = self.info();
        crate::timing::FrameTiming::grid(info.rate, info.frames, crate::timing::RateSource::Fallback)
    }
    /// CPU RGBA of a decoded frame, through the backend for native frames (test oracle,
    /// thumbnails). Never used by playback.
    fn cpu_rgba(&self, decoded: &Decoded) -> Result<Vec<u8>, MediaError> {
        decoded.to_rgba()
    }
    /// The shape of this source's decoded frames when it is fixed and known before decoding (LMBD
    /// and HAP — except HAP HDR, whose signedness is per frame); `None` otherwise.
    fn layout(&self) -> Option<FrameLayout> {
        None
    }
    /// Decode `frame` straight into `sink` (for example mapped GPU staging memory) instead of new
    /// buffers: each plane's tight block rows, as [`Plane::data`] would hold them. A frame that does
    /// not have [`FrameSource::layout`]'s shape is an error. The default decodes and writes each
    /// plane whole; LMBD streams chunk by chunk through a small reused buffer.
    fn decode_into(&mut self, frame: u32, sink: &mut dyn PlaneSink) -> Result<(), MediaError> {
        let d = self.decode(frame)?;
        let Decoded::Planes { width, height, shading, planes, .. } = &d else {
            return Err(MediaError::Unsupported("decode_into: native frames are imported, not written".into()));
        };
        if let Some(l) = self.layout()
            && !l.matches(*width, *height, *shading, planes)
        {
            return Err(MediaError::Invalid(format!("frame {frame} does not have the clip's layout")));
        }
        planes.iter().enumerate().try_for_each(|(i, p)| sink.write(i, 0, &p.data))
    }
}

/// Where [`FrameSource::decode_into`] writes a frame: `bytes` of plane `plane` (tight block rows,
/// as [`Plane::data`]) at byte `offset`. Writes arrive in increasing offsets and cover each plane
/// exactly once.
pub trait PlaneSink {
    fn write(&mut self, plane: usize, offset: usize, bytes: &[u8]) -> Result<(), MediaError>;
}

/// One plane of a [`FrameLayout`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
pub struct PlaneLayout {
    pub format: PixelFormat,
    /// Texture size (BC: multiples of 4).
    pub width: u32,
    pub height: u32,
}

impl PlaneLayout {
    /// Exact byte size of the plane's tight rows.
    pub fn bytes(&self) -> Option<usize> {
        let (ux, uy) = if self.format.is_compressed() { (self.width.div_ceil(4), self.height.div_ceil(4)) } else { (self.width, self.height) };
        usize::try_from(u64::from(ux).checked_mul(u64::from(uy))?.checked_mul(u64::from(self.format.unit_bytes()))?).ok()
    }
}

/// The shape every frame of a block source decodes to ([`FrameSource::layout`]).
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize)]
pub struct FrameLayout {
    /// Display size.
    pub width: u32,
    pub height: u32,
    pub shading: Shading,
    pub planes: Vec<PlaneLayout>,
}

impl FrameLayout {
    /// Whether a decoded frame has this shape.
    pub fn matches(&self, width: u32, height: u32, shading: Shading, planes: &[Plane]) -> bool {
        self.width == width
            && self.height == height
            && self.shading == shading
            && self.planes.len() == planes.len()
            && self
                .planes
                .iter()
                .zip(planes)
                .all(|(l, p)| l.format == p.format && l.width == p.width && l.height == p.height && l.bytes() == Some(p.data.len()))
    }
}

/// The layout HAP frames of a track with `fourcc` decode to, at `width` x `height`.
fn hap_layout(fourcc: &[u8], width: u32, height: u32) -> Option<FrameLayout> {
    let (tw, th) = (width.div_ceil(4).saturating_mul(4), height.div_ceil(4).saturating_mul(4));
    let plane = |format| PlaneLayout { format, width: tw, height: th };
    let (shading, planes) = match fourcc {
        b"Hap1" => (Shading::Rgba { opaque: true }, vec![plane(PixelFormat::Bc1)]),
        b"Hap5" => (Shading::Rgba { opaque: false }, vec![plane(PixelFormat::Bc3)]),
        b"Hap7" => (Shading::Rgba { opaque: false }, vec![plane(PixelFormat::Bc7)]),
        b"HapY" => (Shading::HapYcocg { alpha: false }, vec![plane(PixelFormat::Bc3)]),
        b"HapM" => (Shading::HapYcocg { alpha: true }, vec![plane(PixelFormat::Bc3), plane(PixelFormat::Bc4)]),
        b"HapA" => (Shading::AlphaOnly, vec![plane(PixelFormat::Bc4)]),
        _ => return None,
    };
    Some(FrameLayout { width, height, shading, planes })
}

/// Open a decoder for a probed source. `parallel` lets HAP decompress a frame's chunks on worker
/// threads.
pub fn open(info: &MediaInfo, opts: &ImportOptions, parallel: bool) -> Result<Box<dyn FrameSource>, MediaError> {
    match info.kind {
        SourceKind::Hap => {
            let movie = Movie::open(Path::new(&info.path))?;
            let track = probed_track(&movie, info, Codec::Hap)?;
            Ok(Box::new(HapSource { info: info.clone(), movie, track: Arc::new(track), buf: Vec::new(), parallel }))
        }
        SourceKind::ImageSequence => {
            let files = sequence_files(Path::new(&info.path))?;
            Ok(Box::new(ImageSource { info: info.clone(), files: Arc::new(files) }))
        }
        SourceKind::Still => Ok(Box::new(ImageSource { info: info.clone(), files: Arc::new(vec![PathBuf::from(&info.path)]) })),
        SourceKind::Native => {
            let backend = opts.backend.as_ref().ok_or_else(|| no_backend(&info.path))?;
            let decoder = backend.open(Path::new(&info.path), layout_for(info.codec.as_bytes(), info.has_alpha))?;
            Ok(Box::new(NativeSource { info: info.clone(), decoder }))
        }
        SourceKind::Dxv => {
            let movie = Movie::open(Path::new(&info.path))?;
            let track = probed_track(&movie, info, Codec::Dxv)?;
            let layout = dxv_first_variant(&movie, &track).map(|v| dxv_layout(v, track.width, track.height, opts.alpha_mode)).transpose()?;
            Ok(Box::new(DxvSource { info: info.clone(), movie, track: Arc::new(track), buf: Vec::new(), parallel, alpha_mode: opts.alpha_mode, layout }))
        }
        SourceKind::Lmbd => {
            let file = crate::lmbd::LmbdFile::open(Path::new(&info.path))?;
            if file.header().profile == crate::lmbd::Profile::Lmbx {
                return Ok(Box::new(LmbxSource { info: info.clone(), file, scratch: Vec::new(), parallel }));
            }
            Ok(Box::new(LmbdSource { info: info.clone(), file, scratch: Vec::new(), chunk: Vec::new(), parallel }))
        }
    }
}

/// The track a probe chose ([`MediaInfo::track`]), or — for an info without one — the first
/// track of `codec`; it must be of `codec`.
fn probed_track(movie: &Movie, info: &MediaInfo, codec: Codec) -> Result<VideoTrack, MediaError> {
    let t = match info.track {
        Some(i) => movie.track_at(i),
        None => movie.track(codec),
    };
    t.filter(|t| t.codec == codec).cloned().ok_or(MediaError::NoVideoTrack)
}

/// The sample that shows frame `frame` of a track (its timing: edit list and composition offsets
/// applied, 0.10.0); past the last frame is `Range`.
fn sample_of(track: &VideoTrack, frame: u32) -> Result<u32, MediaError> {
    track.timing.sample_of_frame(frame).ok_or(MediaError::Range { index: frame, count: track.frames() })
}

/// LMBD (LMB7): each frame decodes to one BC7 block plane at the coded (block-rounded) size,
/// shaded as stored RGBA. The values are sRGB-encoded unless the header says linear; renderers
/// that want linear light sample the texture through an sRGB view.
struct LmbdSource {
    info: MediaInfo,
    file: crate::lmbd::LmbdFile,
    scratch: Vec<u8>,
    chunk: Vec<u8>,
    parallel: bool,
}

impl FrameSource for LmbdSource {
    fn info(&self) -> &MediaInfo {
        &self.info
    }
    fn decode(&mut self, frame: u32) -> Result<Decoded, MediaError> {
        let mut data = Vec::new();
        self.file.decode_frame(frame, &mut self.scratch, &mut data, self.parallel)?;
        let h = self.file.header();
        let (cw, ch) = h.coded_size();
        Ok(Decoded::Planes {
            index: frame,
            width: h.width,
            height: h.height,
            shading: Shading::Rgba { opaque: false },
            planes: vec![Plane { format: PixelFormat::Bc7, width: cw, height: ch, data }],
        })
    }
    fn fork(&self) -> Option<Box<dyn FrameSource>> {
        Some(Box::new(LmbdSource { info: self.info.clone(), file: self.file.clone(), scratch: Vec::new(), chunk: Vec::new(), parallel: self.parallel }))
    }
    fn layout(&self) -> Option<FrameLayout> {
        let h = self.file.header();
        let (cw, ch) = h.coded_size();
        Some(FrameLayout {
            width: h.width,
            height: h.height,
            shading: Shading::Rgba { opaque: false },
            planes: vec![PlaneLayout { format: PixelFormat::Bc7, width: cw, height: ch }],
        })
    }
    /// Sequential decoders stream chunk by chunk; `parallel` ones decompress the chunks on worker
    /// threads into a frame first (the default path).
    fn decode_into(&mut self, frame: u32, sink: &mut dyn PlaneSink) -> Result<(), MediaError> {
        if self.parallel {
            let d = self.decode(frame)?;
            if let Decoded::Planes { planes, .. } = &d {
                return planes.iter().enumerate().try_for_each(|(i, p)| sink.write(i, 0, &p.data));
            }
        }
        self.file.decode_frame_into(frame, &mut self.scratch, &mut self.chunk, sink)
    }
}

/// DXV: each packet decodes to its variant's block planes at the coded size (display size
/// rounded up to 16). The variant is the packet's (DXVKit spec 2.2); [`FrameSource::layout`] is
/// the first packet's, and a frame of another variant fails `decode_into` (never misread).
struct DxvSource {
    info: MediaInfo,
    movie: Movie,
    track: Arc<VideoTrack>,
    buf: Vec<u8>,
    parallel: bool,
    alpha_mode: AlphaMode,
    layout: Option<FrameLayout>,
}

impl FrameSource for DxvSource {
    fn info(&self) -> &MediaInfo {
        &self.info
    }
    fn decode(&mut self, frame: u32) -> Result<Decoded, MediaError> {
        let (w, h) = (self.track.width, self.track.height);
        self.movie.read_sample(&self.track, sample_of(&self.track, frame)?, &mut self.buf)?;
        let b = crate::dxv::decode_blocks(&self.buf, w, h, self.parallel).map_err(dxv_error)?;
        let l = b.layout;
        let planes = b
            .planes
            .into_iter()
            .take(l.plane_count)
            .enumerate()
            .map(|(i, data)| {
                let format = dxv_pixel_format(l.format.get(i).copied().unwrap_or(crate::dxv::BlockFormat::None))?;
                Ok(Plane { format, width: l.pixels_x.get(i).copied().unwrap_or(0), height: l.pixels_y.get(i).copied().unwrap_or(0), data })
            })
            .collect::<Result<Vec<_>, MediaError>>()?;
        Ok(Decoded::Planes { index: frame, width: w, height: h, shading: dxv_shading(l.variant, self.alpha_mode), planes })
    }
    fn fork(&self) -> Option<Box<dyn FrameSource>> {
        Some(Box::new(DxvSource {
            info: self.info.clone(),
            movie: self.movie.clone(),
            track: Arc::clone(&self.track),
            buf: Vec::new(),
            parallel: self.parallel,
            alpha_mode: self.alpha_mode,
            layout: self.layout.clone(),
        }))
    }
    fn layout(&self) -> Option<FrameLayout> {
        self.layout.clone()
    }
    fn timing(&self) -> crate::timing::FrameTiming {
        self.track.timing.clone()
    }
}

/// LMBX: each frame is its bitstream (the chunks reassembled), shaded by decoding it — on the
/// GPU by `dxvkit-plus-wgpu`'s compute pass (only these bytes are uploaded), on the CPU by
/// [`crate::lmbx`]. Frames vary in size, so there is no fixed [`FrameSource::layout`].
struct LmbxSource {
    info: MediaInfo,
    file: crate::lmbd::LmbdFile,
    scratch: Vec<u8>,
    parallel: bool,
}

impl FrameSource for LmbxSource {
    fn info(&self) -> &MediaInfo {
        &self.info
    }
    fn decode(&mut self, frame: u32) -> Result<Decoded, MediaError> {
        let mut data = Vec::new();
        self.file.decode_frame(frame, &mut self.scratch, &mut data, self.parallel)?;
        let h = self.file.header();
        // Validate the bitstream's header, tables and tile directory here, so a GPU decoder only
        // ever sees well-formed frames.
        let f = crate::lmbx::Frame::parse(&data, h.width, h.height)?;
        let (cw, ch) = f.header.coded_size();
        Ok(Decoded::Planes {
            index: frame,
            width: h.width,
            height: h.height,
            shading: Shading::Lmbx,
            planes: vec![Plane { format: PixelFormat::LmbxBitstream, width: cw, height: ch, data }],
        })
    }
    fn fork(&self) -> Option<Box<dyn FrameSource>> {
        Some(Box::new(LmbxSource { info: self.info.clone(), file: self.file.clone(), scratch: Vec::new(), parallel: self.parallel }))
    }
}

struct HapSource {
    info: MediaInfo,
    movie: Movie,
    track: Arc<VideoTrack>,
    buf: Vec<u8>,
    parallel: bool,
}

impl FrameSource for HapSource {
    fn info(&self) -> &MediaInfo {
        &self.info
    }
    fn decode(&mut self, frame: u32) -> Result<Decoded, MediaError> {
        let (w, h) = (self.track.width, self.track.height);
        self.movie.read_sample(&self.track, sample_of(&self.track, frame)?, &mut self.buf)?;
        let f = hap::decode(&self.buf, w, h, self.parallel)?;
        let (shading, planes) = hap::planes(f, w, h)?;
        Ok(Decoded::Planes { index: frame, width: w, height: h, shading, planes })
    }
    fn fork(&self) -> Option<Box<dyn FrameSource>> {
        Some(Box::new(HapSource {
            info: self.info.clone(),
            movie: self.movie.clone(),
            track: Arc::clone(&self.track),
            buf: Vec::new(),
            parallel: self.parallel,
        }))
    }
    fn layout(&self) -> Option<FrameLayout> {
        hap_layout(&self.track.fourcc, self.track.width, self.track.height)
    }
    fn timing(&self) -> crate::timing::FrameTiming {
        self.track.timing.clone()
    }
}

struct ImageSource {
    info: MediaInfo,
    files: Arc<Vec<PathBuf>>,
}

impl FrameSource for ImageSource {
    fn info(&self) -> &MediaInfo {
        &self.info
    }
    fn decode(&mut self, frame: u32) -> Result<Decoded, MediaError> {
        let path = self.files.get(frame as usize).ok_or(MediaError::Range { index: frame, count: self.info.frames })?;
        let (w, h, rgba) = load_image(path)?;
        Ok(Decoded::Planes {
            index: frame,
            width: w,
            height: h,
            shading: Shading::Rgba { opaque: false },
            planes: vec![Plane { format: PixelFormat::Rgba8, width: w, height: h, data: rgba }],
        })
    }
    fn fork(&self) -> Option<Box<dyn FrameSource>> {
        Some(Box::new(ImageSource { info: self.info.clone(), files: Arc::clone(&self.files) }))
    }
}

/// A backend's frame as it goes on: imported zero-copy (`Native`), or, when the backend handed it over as a
/// [`CpuFrame`], an RGBA8 plane (the bytes moved, not copied, when nothing else holds the frame).
fn native_or_cpu(f: NativeFrame) -> Result<Decoded, MediaError> {
    let NativeFrame { index, width, height, layout, matrix, surface_id, handle } = f;
    match handle.downcast::<CpuFrame>() {
        Ok(cpu) => {
            let CpuFrame { rgba, opaque } = std::sync::Arc::try_unwrap(cpu).unwrap_or_else(|shared| (*shared).clone());
            let want = (width as usize).saturating_mul(height as usize).saturating_mul(4);
            if rgba.len() != want {
                return Err(MediaError::Invalid(format!("frame {index}: {} RGBA bytes for {width} x {height}", rgba.len())));
            }
            Ok(Decoded::Planes {
                index,
                width,
                height,
                shading: Shading::Rgba { opaque },
                planes: vec![Plane { format: PixelFormat::Rgba8, width, height, data: rgba }],
            })
        }
        Err(handle) => Ok(Decoded::Native(NativeFrame { index, width, height, layout, matrix, surface_id, handle })),
    }
}

struct NativeSource {
    info: MediaInfo,
    decoder: Box<dyn NativeDecoder>,
}

impl FrameSource for NativeSource {
    fn info(&self) -> &MediaInfo {
        &self.info
    }
    fn decode(&mut self, frame: u32) -> Result<Decoded, MediaError> {
        // The decoder's frames (its timing) and the probe's agree when both read the same tables;
        // the shorter one bounds the clip. Past it is an error, never a silent clamp.
        let count = self.decoder.info().frame_count.min(self.info.frames.max(1));
        if frame >= count {
            return Err(MediaError::Range { index: frame, count });
        }
        native_or_cpu(self.decoder.frame(frame)?)
    }
    fn fork(&self) -> Option<Box<dyn FrameSource>> {
        None
    }
    fn timing(&self) -> crate::timing::FrameTiming {
        let grid = || crate::timing::FrameTiming::grid(self.info.rate, self.info.frames, crate::timing::RateSource::Fallback);
        self.decoder.timing().cloned().unwrap_or_else(grid)
    }
    fn cpu_rgba(&self, decoded: &Decoded) -> Result<Vec<u8>, MediaError> {
        match decoded {
            Decoded::Native(f) => self.decoder.cpu_rgba(f),
            other => other.to_rgba(),
        }
    }
}

#[cfg(test)]
mod cpu_frame_tests {
    use super::*;
    use crate::backend::YuvMatrix;
    use std::sync::Arc;

    fn frame(handle: Arc<dyn std::any::Any + Send + Sync>, w: u32, h: u32) -> NativeFrame {
        NativeFrame { index: 7, width: w, height: h, layout: PixelLayout::Bgra, matrix: YuvMatrix::Bt709, surface_id: 0, handle }
    }

    #[test]
    fn a_cpu_frame_becomes_an_rgba8_plane_and_anything_else_stays_native() {
        let rgba: Vec<u8> = (0..2 * 3 * 4).map(|i| i as u8).collect();
        match native_or_cpu(frame(Arc::new(CpuFrame { rgba: rgba.clone(), opaque: true }), 2, 3)) {
            Ok(Decoded::Planes { index: 7, width: 2, height: 3, shading: Shading::Rgba { opaque: true }, planes }) => {
                assert_eq!(planes.len(), 1);
                assert_eq!(planes[0].format, PixelFormat::Rgba8);
                assert_eq!(planes[0].data, rgba);
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(native_or_cpu(frame(Arc::new(5u32), 2, 3)), Ok(Decoded::Native(_))));
        // A size that does not match is an error, never a short plane.
        assert!(native_or_cpu(frame(Arc::new(CpuFrame { rgba: vec![0; 5], opaque: true }), 2, 3)).is_err());
    }
}
