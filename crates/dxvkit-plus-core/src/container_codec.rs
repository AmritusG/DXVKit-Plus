//! The first video track of a Matroska / WebM, AVI or MXF file, from its headers alone: its codec
//! (0.16.0), and its length, frame rate and picture size where the headers state them (0.17.0). No
//! frame is decoded and no index, cluster or essence is read. The QuickTime / MP4 counterpart is
//! [`crate::container::first_video_fourcc`] and the `moov` tables; together they describe the clips
//! of every container a VJ library holds.
//!
//! The container is recognised by its content, never by the file name:
//!
//! - **Matroska / WebM** (EBML header `1A 45 DF A3`, DocType `matroska` or `webm`): the first
//!   `TrackEntry` whose `TrackType` is 1 (video), its `CodecID` and, for the identifiers that carry
//!   their codec there, its `CodecPrivate`; its `DefaultDuration` (nanoseconds per frame) and its
//!   `Video` element's `PixelWidth` / `PixelHeight` less the `PixelCrop*` edges, turned by a quarter
//!   `ProjectionPoseRoll`; the `Info` element's `Duration` in `TimestampScale` units. `Tracks` and
//!   `Info` are found by walking the `Segment`'s top-level elements, or through the `SeekHead` when
//!   they come after the first `Cluster`. Written from RFC 8794 (EBML: variable-size element IDs and
//!   data sizes, the unknown size, floats of 4 or 8 bytes) and RFC 9559 (Matroska: `Segment`
//!   0x18538067, `SeekHead` 0x114D9B74, `Seek` 0x4DBB, `SeekID` 0x53AB, `SeekPosition` 0x53AC, `Info`
//!   0x1549A966, `TimestampScale` 0x2AD7B1 (default 1,000,000), `Duration` 0x4489, `Tracks`
//!   0x1654AE6B, `TrackEntry` 0xAE, `TrackType` 0x83, `CodecID` 0x86, `CodecPrivate` 0x63A2,
//!   `DefaultDuration` 0x23E383, `Video` 0xE0, `PixelWidth` 0xB0, `PixelHeight` 0xBA, `PixelCropBottom`
//!   0x54AA, `PixelCropTop` 0x54BB, `PixelCropLeft` 0x54CC, `PixelCropRight` 0x54DD, `Projection`
//!   0x7670, `ProjectionPoseRoll` 0x7675, `Cluster` 0x1F43B675) with the Matroska codec mappings
//!   (`V_MS/VFW/FOURCC`: `CodecPrivate` is a `BITMAPINFOHEADER`; `V_QUICKTIME`: the sample
//!   description from its size and FourCC on; `V_PRORES`: the FourCC of the MP4 sample entry).
//! - **AVI** (`RIFF` form `AVI `): the first stream list (`LIST 'strl'` inside `LIST 'hdrl'`) whose
//!   stream header (`strh`) has type `vids`. Its format chunk (`strf`, a `BITMAPINFOHEADER`) names the
//!   codec in `biCompression` (offset 16), else the stream header's `fccHandler`; the size is the
//!   format's `biWidth` × |`biHeight`| (else the main header's `dwWidth` × `dwHeight`); the rate is the
//!   stream header's `dwRate` ÷ `dwScale` and the length its `dwLength` in those units (unless that
//!   many frames, each a chunk of at least 8 bytes, cannot fit in the file). Written from
//!   Microsoft's "AVI RIFF File Reference" (`AVIMAINHEADER`, `AVISTREAMHEADER`, `BITMAPINFOHEADER`;
//!   chunks padded to an even size). The walk stops at `LIST 'movi'`.
//! - **MXF** (a header partition pack, after a run-in of at most 64 KiB): the picture essence
//!   descriptors of the header metadata (generic picture, CDCI, RGBA, MPEG video, VC-1 video, TIFF;
//!   local sets with 2-byte tags and lengths). The codec is the first `Picture Essence Coding`
//!   (local tag 0x3201), failing that a descriptor's `Essence Container` (0x3004). The first picture
//!   descriptor gives the rate (`Sample Rate` 0x3001) and the size (`Display Width` / `Height`
//!   0x3209 / 0x3208, else `Sampled` 0x3205 / 0x3204, else `Stored` 0x3203 / 0x3202; twice the height
//!   when `Frame Layout` 0x320C is 1, separate fields, whose heights are a field's). The length is the
//!   material package's first picture track (`Package Tracks` 0x4403 → a timeline track's `Edit Rate`
//!   0x4B01 and `Track Segment` 0x4803 → a sequence whose `Data Definition` 0x0201 is the picture
//!   essence track label and whose `Length` 0x0202 counts edit units), else the descriptor's
//!   `Container Duration` (0x3002) at its sample rate. When the header partition's metadata leaves
//!   one of these unsaid, the footer partition's is read. Written from SMPTE ST 377-1 (KLV with BER
//!   lengths, the partition pack, header metadata local sets, strong references by `Instance UID`
//!   0x3C0A, ULs compared without their version byte) and the SMPTE Metadata Registry (Labels: the
//!   picture coding, essence container and data definition labels; Groups: the set keys and their
//!   local tags; Elements and Types: the value types — rationals of two Int32, lengths Int64, sizes
//!   UInt32, the frame layout enumeration).
//!
//! An identifier this module has no name for gives `None` from [`ContainerCodec::name`], and a
//! number the headers do not state is `None`: nothing is guessed. Reads are bounded (at most
//! [`MAX_HEADER_READ`] bytes of any one header), every length is hostile, and a malformed structure
//! ends the walk with `None`.

use crate::container::{FileSource, ReadAt};
use crate::names::codec_name;
use std::collections::HashMap;
use std::path::Path;

/// The most bytes read for one header structure (Matroska `Tracks`, AVI `hdrl`, MXF header metadata).
pub const MAX_HEADER_READ: u64 = 16 << 20;

/// The most elements, chunks or KLV packets one walk visits before it gives up.
const MAX_STEPS: usize = 100_000;

/// The kind of container that named the codec.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContainerKind {
    /// Matroska, including WebM.
    Matroska = 1,
    Avi = 2,
    Mxf = 3,
}

/// What the container calls the codec, as stored.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CodecTag {
    /// A Matroska `CodecID` (`V_VP9`, `V_MPEG4/ISO/AVC`, …) and, for `V_MS/VFW/FOURCC`,
    /// `V_QUICKTIME` and `V_PRORES`, the FourCC its `CodecPrivate` carries.
    Matroska { id: String, fourcc: Option<[u8; 4]> },
    /// An AVI stream's `biCompression` (or `fccHandler`). `[0; 4]` is `BI_RGB`.
    FourCc([u8; 4]),
    /// An MXF picture essence coding label, or an essence container label when the descriptor gives
    /// no coding label.
    Mxf([u8; 16]),
}

/// A file's first video codec as its container's headers state it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ContainerCodec {
    pub container: ContainerKind,
    pub tag: CodecTag,
}

impl ContainerCodec {
    /// The display name (`H.264`, `VP9`, `ProRes 422 HQ`, `DNxHR`, …, the names of
    /// [`crate::names::codec_name`] where a codec has one there); `None` for an identifier without one.
    pub fn name(&self) -> Option<&'static str> {
        match &self.tag {
            CodecTag::Matroska { id, fourcc } => matroska_codec_name(id, *fourcc),
            CodecTag::FourCc(cc) => vfw_codec_name(*cc),
            CodecTag::Mxf(ul) => mxf_codec_name(ul),
        }
    }
}

/// A file's first video track as its container's headers state it (0.17.0). Each number is `None`
/// when the headers do not state it (or state an impossible value: zero, negative, not finite).
#[derive(Clone, Debug, PartialEq)]
pub struct ContainerVideo {
    pub container: ContainerKind,
    /// The codec identifier (`None`: the track states none).
    pub tag: Option<CodecTag>,
    /// The length in seconds: Matroska the Segment's, AVI the video stream's, MXF the material
    /// package's picture track's (else the descriptor's container duration).
    pub duration: Option<f64>,
    /// Frames per second: Matroska 10⁹ ÷ `DefaultDuration`, AVI `dwRate` ÷ `dwScale`, MXF the
    /// descriptor's sample rate (else the picture track's edit rate).
    pub frame_rate: Option<f64>,
    /// The picture's width × height in pixels, as displayed (see the module notes per container).
    pub size: Option<(u32, u32)>,
}

impl ContainerVideo {
    /// The codec, when the track states one.
    pub fn codec(&self) -> Option<ContainerCodec> {
        self.tag.clone().map(|tag| ContainerCodec { container: self.container, tag })
    }

    /// The codec's display name ([`ContainerCodec::name`]).
    pub fn codec_name(&self) -> Option<&'static str> {
        self.codec().and_then(|c| c.name())
    }
}

/// The first video codec of a Matroska / WebM, AVI or MXF file (`None`: not one of these, no video
/// track, unreadable, or no file).
pub fn container_video_codec(path: &Path) -> Option<ContainerCodec> {
    container_video_codec_in(&FileSource::open(path).ok()?)
}

/// [`container_video_codec`] over any byte source.
pub fn container_video_codec_in(source: &dyn ReadAt) -> Option<ContainerCodec> {
    container_video_in(source)?.codec()
}

/// The first video track of a Matroska / WebM, AVI or MXF file: codec, length, rate and size
/// (`None`: not one of these containers, no video track, unreadable, or no file). 0.17.0.
pub fn container_video(path: &Path) -> Option<ContainerVideo> {
    container_video_in(&FileSource::open(path).ok()?)
}

/// [`container_video`] over any byte source.
pub fn container_video_in(source: &dyn ReadAt) -> Option<ContainerVideo> {
    let head = read_vec(source, 0, 12)?;
    if head.get(..4) == Some(&EBML_MAGIC[..]) {
        return matroska(source);
    }
    if head.get(..4) == Some(b"RIFF") && head.get(8..12) == Some(b"AVI ") {
        return avi(source);
    }
    mxf(source)
}

/// A positive, finite number of seconds or frames per second; `None` otherwise.
fn positive(v: f64) -> Option<f64> {
    (v.is_finite() && v > 0.0).then_some(v)
}

/// Both dimensions present and non-zero.
fn dims(w: u64, h: u64) -> Option<(u32, u32)> {
    let (w, h) = (u32::try_from(w).ok()?, u32::try_from(h).ok()?);
    (w > 0 && h > 0).then_some((w, h))
}

// MARK: - Names

/// The name of a Matroska `CodecID` (the RFC 9559 codec mappings); `fourcc` is what the
/// `CodecPrivate` of `V_MS/VFW/FOURCC`, `V_QUICKTIME` and `V_PRORES` carries.
pub fn matroska_codec_name(id: &str, fourcc: Option<[u8; 4]>) -> Option<&'static str> {
    Some(match id {
        "V_MPEG4/ISO/AVC" => "H.264",
        "V_MPEGH/ISO/HEVC" => "HEVC",
        "V_VP8" => "VP8",
        "V_VP9" => "VP9",
        "V_AV1" => "AV1",
        "V_MJPEG" => "Motion JPEG",
        "V_MPEG1" => "MPEG-1",
        "V_MPEG2" => "MPEG-2",
        "V_MPEG4/ISO/SP" | "V_MPEG4/ISO/ASP" | "V_MPEG4/ISO/AP" => "MPEG-4",
        "V_THEORA" => "Theora",
        "V_DIRAC" => "Dirac",
        "V_FFV1" => "FFV1",
        "V_UNCOMPRESSED" => "Uncompressed",
        "V_PRORES" => return Some(fourcc.and_then(|cc| codec_name(&cc)).filter(|n| n.starts_with("ProRes")).unwrap_or("ProRes")),
        "V_MS/VFW/FOURCC" => return fourcc.and_then(vfw_codec_name),
        "V_QUICKTIME" => return fourcc.and_then(vfw_codec_name),
        _ => return None,
    })
}

/// The name of a Video for Windows FourCC (an AVI stream's `biCompression`, a Matroska
/// `V_MS/VFW/FOURCC` track's) or of the QuickTime FourCC a Matroska `V_QUICKTIME` track carries: the names of [`codec_name`] first (HAP, DXV, ProRes, …, matched
/// exactly), then the registered FourCCs of the codecs AVI files carry, matched without case;
/// `BI_RGB` / `BI_BITFIELDS` and the raw YUV layouts are `Uncompressed`.
pub fn vfw_codec_name(fourcc: [u8; 4]) -> Option<&'static str> {
    if let Some(name) = codec_name(&fourcc) {
        return Some(name);
    }
    let upper = fourcc.map(|b| b.to_ascii_uppercase());
    Some(match &upper {
        [0, 0, 0, 0] | [3, 0, 0, 0] | b"DIB " | b"RGB " | b"RAW " | b"UYVY" | b"YUY2" | b"V210" | b"2VUY" | b"YUV2" | b"I420" | b"YV12" => "Uncompressed",
        b"H264" | b"X264" | b"AVC1" | b"DAVC" => "H.264",
        b"HEVC" | b"H265" | b"X265" | b"HVC1" | b"HEV1" => "HEVC",
        b"MJPG" | b"AVRN" | b"AVDJ" | b"DMB1" | b"MJPA" | b"JPEG" => "Motion JPEG",
        b"FMP4" | b"DIVX" | b"DX50" | b"XVID" | b"MP4V" | b"M4S2" => "MPEG-4",
        b"MPG1" => "MPEG-1",
        b"MPG2" => "MPEG-2",
        b"VP80" => "VP8",
        b"VP90" => "VP9",
        b"AV01" => "AV1",
        b"AVDN" => "DNxHD", // Avid's FourCCs: AVdn DNxHD, AVdh DNxHR
        b"AVDH" => "DNxHR",
        b"DVSD" | b"DV25" | b"DV50" | b"DVHD" | b"DVSL" | b"CDVC" => "DV",
        b"CVID" => "Cinepak",
        b"FFV1" => "FFV1",
        b"HFYU" => "HuffYUV",
        b"ULRG" | b"ULRA" | b"ULY0" | b"ULY2" | b"ULY4" | b"ULH0" | b"ULH2" => "Ut Video",
        b"LAGS" => "Lagarith",
        b"MPNG" | b"PNG " => "PNG",
        b"WVC1" => "VC-1",
        b"IV50" => "Indeo 5",
        b"IV41" => "Indeo 4",
        b"IV31" | b"IV32" => "Indeo 3",
        b"MSVC" | b"CRAM" => "Microsoft Video 1",
        _ => return None,
    })
}

/// The name of an MXF picture essence coding label or essence container label (SMPTE Metadata
/// Registry, Labels; the version byte, the eighth, is not compared). VC-3 IDs 1270–1274 are DNxHR,
/// the others DNxHD; an MPEG elementary-stream container names no codec by itself.
pub fn mxf_codec_name(ul: &[u8; 16]) -> Option<&'static str> {
    let (Some([0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01]), Some(item)) = (ul.get(..7), ul.get(8..)) else { return None };
    Some(match item {
        [0x04, 0x01, 0x02, 0x01, ..] => "Uncompressed",
        [0x04, 0x01, 0x02, 0x02, 0x01, mpeg, ..] => match mpeg {
            0x01..=0x09 => "MPEG-2",
            0x10..=0x1F => "MPEG-1",
            0x20..=0x2F => "MPEG-4",
            0x30..=0x3F => "H.264",
            0x40..=0x4F => "HEVC",
            _ => return None,
        },
        [0x04, 0x01, 0x02, 0x02, 0x02, ..] => "DV",
        [0x04, 0x01, 0x02, 0x02, 0x03, 0x01, ..] => "JPEG 2000",
        [0x04, 0x01, 0x02, 0x02, 0x03, 0x03, ..] => "VC-2",
        [0x04, 0x01, 0x02, 0x02, 0x03, 0x05, ..] => "VC-5",
        [0x04, 0x01, 0x02, 0x02, 0x03, 0x06, flavour, ..] => match flavour {
            0x01 => "ProRes 422 Proxy",
            0x02 => "ProRes 422 LT",
            0x03 => "ProRes 422",
            0x04 => "ProRes 422 HQ",
            0x05 => "ProRes 4444",
            0x06 => "ProRes 4444 XQ",
            _ => "ProRes",
        },
        [0x04, 0x01, 0x02, 0x02, 0x03, 0x07, ..] => "DNxUncompressed",
        [0x04, 0x01, 0x02, 0x02, 0x03, 0x08, ..] => "JPEG XS",
        [0x04, 0x01, 0x02, 0x02, 0x03, 0x09, ..] => "FFV1",
        [0x04, 0x01, 0x02, 0x02, 0x70, 0x01, ..] => "D-11",
        [0x04, 0x01, 0x02, 0x02, 0x71, 0x24..=0x28, ..] => "DNxHR",
        [0x04, 0x01, 0x02, 0x02, 0x71, ..] => "DNxHD",
        [0x04, 0x01, 0x02, 0x02, 0x72, ..] => "VC-1",
        [0x0D, 0x01, 0x03, 0x01, 0x02, container, ..] => match container {
            0x01 => "MPEG-2",
            0x02 => "DV",
            0x03 => "D-11",
            0x05 => "Uncompressed",
            0x0C => "JPEG 2000",
            0x0F | 0x10 => "H.264",
            0x11 => "VC-3",
            0x12 => "VC-1",
            0x15 => "VC-2",
            0x1B => "VC-5",
            0x1C => "ProRes",
            0x1F | 0x20 => "HEVC",
            0x21 => "JPEG XS",
            0x23 => "FFV1",
            _ => return None,
        },
        _ => return None,
    })
}

// MARK: - Reads
// MARK: - Reads

/// `len` bytes at `offset`, or `None` (a short read included).
fn read_vec(source: &dyn ReadAt, offset: u64, len: u64) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; usize::try_from(len).ok()?];
    source.read_exact_at(offset, &mut buf).ok()?;
    Some(buf)
}

/// Up to `len` bytes at `offset`, cut at the end of the source and at [`MAX_HEADER_READ`].
fn read_upto(source: &dyn ReadAt, offset: u64, len: u64) -> Option<Vec<u8>> {
    let available = source.size().checked_sub(offset)?;
    read_vec(source, offset, len.min(available).min(MAX_HEADER_READ))
}

// MARK: - Matroska (RFC 8794, RFC 9559)

const EBML_MAGIC: [u8; 4] = [0x1A, 0x45, 0xDF, 0xA3];
const ID_EBML: u32 = 0x1A45_DFA3;
const ID_DOCTYPE: u32 = 0x4282;
const ID_SEGMENT: u32 = 0x1853_8067;
const ID_SEEKHEAD: u32 = 0x114D_9B74;
const ID_SEEK: u32 = 0x4DBB;
const ID_SEEKID: u32 = 0x53AB;
const ID_SEEKPOSITION: u32 = 0x53AC;
const ID_INFO: u32 = 0x1549_A966;
const ID_TIMESTAMPSCALE: u32 = 0x2A_D7B1;
const ID_DURATION: u32 = 0x4489;
const ID_TRACKS: u32 = 0x1654_AE6B;
const ID_TRACKENTRY: u32 = 0xAE;
const ID_TRACKTYPE: u32 = 0x83;
const ID_CODECID: u32 = 0x86;
const ID_CODECPRIVATE: u32 = 0x63A2;
const ID_DEFAULTDURATION: u32 = 0x23_E383;
const ID_VIDEO: u32 = 0xE0;
const ID_PIXELWIDTH: u32 = 0xB0;
const ID_PIXELHEIGHT: u32 = 0xBA;
const ID_PIXELCROPBOTTOM: u32 = 0x54AA;
const ID_PIXELCROPTOP: u32 = 0x54BB;
const ID_PIXELCROPLEFT: u32 = 0x54CC;
const ID_PIXELCROPRIGHT: u32 = 0x54DD;
const ID_PROJECTION: u32 = 0x7670;
const ID_PROJECTIONPOSEROLL: u32 = 0x7675;
const ID_CLUSTER: u32 = 0x1F43_B675;
/// `TimestampScale`'s default: Segment Ticks are milliseconds.
const DEFAULT_TIMESTAMP_SCALE: u64 = 1_000_000;

/// An EBML element header: its ID, where its data starts, and its data size (`None`: unknown).
#[derive(Clone, Copy)]
struct Element {
    id: u32,
    data: u64,
    size: Option<u64>,
}

/// A variable-size integer's length from its first byte (RFC 8794 §4): the leading zero bits + 1.
fn vint_len(first: u8, max: u32) -> Option<u32> {
    let len = first.leading_zeros().checked_add(1)?;
    (len <= max).then_some(len)
}

/// An element ID (marker bits kept, 1–4 bytes) and its data size (marker removed, 1–8 bytes; all
/// value bits set is the unknown size) from bytes, and the header's length.
fn element_header(b: &[u8]) -> Option<(u32, Option<u64>, usize)> {
    let id_len = vint_len(*b.first()?, 4)? as usize;
    let mut id = 0u32;
    for &x in b.get(..id_len)? {
        id = (id << 8) | u32::from(x);
    }
    let size_first = *b.get(id_len)?;
    let size_len = vint_len(size_first, 8)?;
    let mut value = u64::from(size_first) & (0xFF >> size_len);
    let mut all_ones = value == (0xFF >> size_len);
    let end = id_len.checked_add(size_len as usize)?;
    for &x in b.get(id_len.checked_add(1)?..end)? {
        value = (value << 8) | u64::from(x);
        all_ones &= x == 0xFF;
    }
    Some((id, (!all_ones).then_some(value), end))
}

/// The element whose header starts at `at` in the source.
fn element_at(source: &dyn ReadAt, at: u64) -> Option<Element> {
    let head = read_upto(source, at, 12)?;
    let (id, size, len) = element_header(&head)?;
    Some(Element { id, data: at.checked_add(len as u64)?, size })
}

/// The children of an in-memory element body: (ID, data).
fn children(body: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let rest = body.get(at..)?;
        let (id, size, len) = element_header(rest)?;
        let size = usize::try_from(size?).ok()?;
        let end = len.checked_add(size)?;
        let data = rest.get(len..end)?;
        at = at.checked_add(end)?;
        Some((id, data))
    })
    .take(MAX_STEPS)
}

fn ebml_uint(data: &[u8]) -> Option<u64> {
    (data.len() <= 8).then(|| data.iter().fold(0u64, |v, &x| (v << 8) | u64::from(x)))
}

/// An EBML float (RFC 8794 §7.3): 0, 4 or 8 bytes, big-endian IEEE 754.
fn ebml_float(data: &[u8]) -> Option<f64> {
    match data.len() {
        0 => Some(0.0),
        4 => Some(f64::from(f32::from_be_bytes(crate::bytes::arr::<4>(data, 0)?))),
        8 => Some(f64::from_be_bytes(crate::bytes::arr::<8>(data, 0)?)),
        _ => None,
    }
}

fn ebml_string(data: &[u8]) -> String {
    let end = data.iter().position(|&b| b == 0).unwrap_or(data.len());
    String::from_utf8_lossy(data.get(..end).unwrap_or_default()).into_owned()
}

/// The first video track of a Matroska / WebM file, and the Segment's duration.
fn matroska(source: &dyn ReadAt) -> Option<ContainerVideo> {
    let header = element_at(source, 0)?;
    if header.id != ID_EBML {
        return None;
    }
    let header_size = header.size?;
    let body = read_vec(source, header.data, header_size.min(4096))?;
    let doctype = children(&body).find(|(id, _)| *id == ID_DOCTYPE).map(|(_, d)| ebml_string(d))?;
    if doctype != "matroska" && doctype != "webm" {
        return None;
    }
    // The Segment: the first top-level element with its ID (Void and others before it are skipped).
    let mut at = header.data.checked_add(header_size)?;
    let mut segment = None;
    for _ in 0..MAX_STEPS {
        let el = element_at(source, at)?;
        if el.id == ID_SEGMENT {
            segment = Some(el);
            break;
        }
        at = el.data.checked_add(el.size?)?;
    }
    let segment = segment?;
    let seg_end = segment.size.and_then(|s| segment.data.checked_add(s)).unwrap_or(source.size()).min(source.size());
    let (mut tracks, mut info, mut seeks) = (None, None, None);
    let mut at = segment.data;
    for _ in 0..MAX_STEPS {
        if at >= seg_end || (tracks.is_some() && info.is_some()) {
            break;
        }
        let Some(el) = element_at(source, at) else { break };
        match el.id {
            ID_TRACKS if tracks.is_none() => tracks = Some(el),
            ID_INFO if info.is_none() => info = Some(el),
            ID_SEEKHEAD if seeks.is_none() => seeks = seek_positions(source, el, segment.data),
            ID_CLUSTER => break,
            _ => {}
        }
        let Some(next) = el.size.and_then(|s| el.data.checked_add(s)) else { break };
        at = next;
    }
    let (seek_tracks, seek_info) = seeks.unwrap_or_default();
    let by_seek = |at: Option<u64>, id: u32| at.and_then(|at| element_at(source, at)).filter(|el| el.id == id);
    let tracks = tracks.or_else(|| by_seek(seek_tracks, ID_TRACKS))?;
    let info = info.or_else(|| by_seek(seek_info, ID_INFO));
    let mut video = matroska_tracks(source, tracks)?;
    video.duration = info.and_then(|el| matroska_duration(source, el));
    Some(video)
}

/// The `Tracks` and `Info` positions a `SeekHead` names (each relative to the Segment's data).
fn seek_positions(source: &dyn ReadAt, seekhead: Element, segment_data: u64) -> Option<(Option<u64>, Option<u64>)> {
    let body = read_vec(source, seekhead.data, seekhead.size?.min(MAX_HEADER_READ))?;
    let (mut tracks, mut info) = (None, None);
    for (_, seek) in children(&body).filter(|(id, _)| *id == ID_SEEK) {
        let mut target = None;
        let mut position = None;
        for (id, data) in children(seek) {
            match id {
                ID_SEEKID => target = Some(data),
                ID_SEEKPOSITION => position = ebml_uint(data),
                _ => {}
            }
        }
        let at = position.and_then(|p| segment_data.checked_add(p));
        match target {
            Some([0x16, 0x54, 0xAE, 0x6B]) if tracks.is_none() => tracks = at,
            Some([0x15, 0x49, 0xA9, 0x66]) if info.is_none() => info = at,
            _ => {}
        }
    }
    Some((tracks, info))
}

/// The Segment's `Duration` in seconds (`Duration` × `TimestampScale` ns).
fn matroska_duration(source: &dyn ReadAt, info: Element) -> Option<f64> {
    let body = read_vec(source, info.data, info.size?.min(MAX_HEADER_READ))?;
    let mut scale = DEFAULT_TIMESTAMP_SCALE;
    let mut duration = None;
    for (id, data) in children(&body) {
        match id {
            ID_TIMESTAMPSCALE => scale = ebml_uint(data)?,
            ID_DURATION => duration = ebml_float(data),
            _ => {}
        }
    }
    (scale > 0).then_some(())?;
    positive(duration? * scale as f64 / 1e9)
}

/// The first video track with a `CodecID`: the codec, the FourCC its `CodecPrivate` carries, the
/// rate from `DefaultDuration` and the picture size.
fn matroska_tracks(source: &dyn ReadAt, tracks: Element) -> Option<ContainerVideo> {
    let body = read_upto(source, tracks.data, tracks.size.unwrap_or(MAX_HEADER_READ))?;
    children(&body).filter(|(id, _)| *id == ID_TRACKENTRY).find_map(|(_, entry)| {
        let mut kind = None;
        let mut codec = None;
        let mut private: &[u8] = &[];
        let mut default_duration = None;
        let mut video: &[u8] = &[];
        for (id, data) in children(entry) {
            match id {
                ID_TRACKTYPE => kind = ebml_uint(data),
                ID_CODECID => codec = Some(ebml_string(data)),
                ID_CODECPRIVATE => private = data,
                ID_DEFAULTDURATION => default_duration = ebml_uint(data),
                ID_VIDEO => video = data,
                _ => {}
            }
        }
        (kind? == 1).then_some(())?;
        let codec = codec?;
        let fourcc_at = match codec.as_str() {
            "V_MS/VFW/FOURCC" => Some(16),
            "V_QUICKTIME" => Some(4),
            "V_PRORES" => Some(0),
            _ => None,
        };
        let fourcc = fourcc_at.and_then(|at| crate::bytes::arr::<4>(private, at));
        let frame_rate = default_duration.filter(|&ns| ns > 0).and_then(|ns| positive(1e9 / ns as f64));
        Some(ContainerVideo {
            container: ContainerKind::Matroska,
            tag: Some(CodecTag::Matroska { id: codec, fourcc }),
            duration: None,
            frame_rate,
            size: matroska_picture(video),
        })
    })
}

/// `PixelWidth` × `PixelHeight` less the `PixelCrop*` edges, width and height swapped when
/// `ProjectionPoseRoll` turns a quarter (±90°).
fn matroska_picture(video: &[u8]) -> Option<(u32, u32)> {
    let (mut width, mut height) = (None, None);
    let (mut top, mut bottom, mut left, mut right) = (0u64, 0u64, 0u64, 0u64);
    let mut roll = 0.0f64;
    for (id, data) in children(video) {
        match id {
            ID_PIXELWIDTH => width = ebml_uint(data),
            ID_PIXELHEIGHT => height = ebml_uint(data),
            ID_PIXELCROPTOP => top = ebml_uint(data)?,
            ID_PIXELCROPBOTTOM => bottom = ebml_uint(data)?,
            ID_PIXELCROPLEFT => left = ebml_uint(data)?,
            ID_PIXELCROPRIGHT => right = ebml_uint(data)?,
            ID_PROJECTION => {
                if let Some((_, r)) = children(data).find(|(id, _)| *id == ID_PROJECTIONPOSEROLL) {
                    roll = ebml_float(r)?;
                }
            }
            _ => {}
        }
    }
    let (w, h) = dims(width?.checked_sub(left)?.checked_sub(right)?, height?.checked_sub(top)?.checked_sub(bottom)?)?;
    let quarter = (roll.abs() - 90.0).abs() < 0.5;
    Some(if quarter { (h, w) } else { (w, h) })
}

// MARK: - AVI (Microsoft AVI RIFF File Reference)

/// A RIFF chunk's header: FourCC and size.
const AVI_CHUNK_HEADER: u64 = 8;

/// RIFF chunks of an in-memory body: (FourCC, data). Data runs to the declared size, cut at the end
/// of the body; the next chunk starts after the pad byte of an odd size.
fn riff_chunks(body: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let id = crate::bytes::arr::<4>(body, at)?;
        let size = crate::bytes::le32(body, at.checked_add(4)?)? as usize;
        let start = at.checked_add(8)?;
        let end = start.checked_add(size)?;
        let data = body.get(start..end.min(body.len()))?;
        at = end.checked_add(size & 1)?;
        Some((id, data))
    })
    .take(MAX_STEPS)
}

/// The first video stream of an AVI file.
fn avi(source: &dyn ReadAt) -> Option<ContainerVideo> {
    // The top level of the RIFF form: `LIST 'hdrl'` comes first; stop at `LIST 'movi'`.
    let mut at = 12u64;
    for _ in 0..MAX_STEPS {
        let head = read_vec(source, at, 12)?;
        let id = crate::bytes::arr::<4>(&head, 0)?;
        let size = u64::from(crate::bytes::le32(&head, 4)?);
        if &id == b"LIST" {
            match head.get(8..12)? {
                b"hdrl" => return avi_hdrl(&read_upto(source, at.checked_add(12)?, size.checked_sub(4)?)?, source.size()),
                b"movi" => return None,
                _ => {}
            }
        }
        at = at.checked_add(8)?.checked_add(size)?.checked_add(size & 1)?;
    }
    None
}

/// The first `vids` stream: its codec (`strf` `biCompression`, else `strh` `fccHandler`), rate and
/// length (`strh` `dwRate` ÷ `dwScale`, `dwLength`) and size (`strf` `biWidth` × |`biHeight`|, else
/// `avih` `dwWidth` × `dwHeight`). Every frame is a chunk of at least [`AVI_CHUNK_HEADER`] bytes, so a
/// length whose frames cannot fit in the file (a streamed writer's placeholder) is not a length.
fn avi_hdrl(hdrl: &[u8], file_size: u64) -> Option<ContainerVideo> {
    use crate::bytes::{arr, le32};
    let main_size = riff_chunks(hdrl).find(|(id, _)| id == b"avih").and_then(|(_, m)| dims(u64::from(le32(m, 32)?), u64::from(le32(m, 36)?)));
    riff_chunks(hdrl).filter(|(id, data)| id == b"LIST" && data.get(..4) == Some(b"strl")).find_map(|(_, strl)| {
        let mut header = None;
        let mut format = None;
        for (id, data) in riff_chunks(strl.get(4..)?) {
            match &id {
                b"strh" => header = Some(data),
                b"strf" => format = Some(data),
                _ => {}
            }
        }
        let header = header?;
        (header.get(..4)? == b"vids").then_some(())?;
        let tag = format.and_then(|f| arr::<4>(f, 16)).or_else(|| arr::<4>(header, 4)).map(CodecTag::FourCc);
        let (scale, rate, length) = (le32(header, 20).unwrap_or(0), le32(header, 24).unwrap_or(0), le32(header, 32).unwrap_or(0));
        let timed = scale > 0 && rate > 0;
        let frame_rate = timed.then(|| f64::from(rate) / f64::from(scale)).and_then(positive);
        let fits = u64::from(length).checked_mul(AVI_CHUNK_HEADER).is_some_and(|bytes| bytes <= file_size);
        let duration = (timed && length > 0 && fits).then(|| f64::from(length) * f64::from(scale) / f64::from(rate)).and_then(positive);
        let format_size = format.and_then(|f| {
            let w = i32::from_le_bytes(arr::<4>(f, 4)?);
            let h = i32::from_le_bytes(arr::<4>(f, 8)?);
            dims(u64::from(w.unsigned_abs()), u64::from(h.unsigned_abs()))
        });
        Some(ContainerVideo { container: ContainerKind::Avi, tag, duration, frame_rate, size: format_size.or(main_size) })
    })
}

// MARK: - MXF (SMPTE ST 377-1)

/// Every MXF key starts with this (the SMPTE UL designator, ST 336).
const UL_PREFIX: [u8; 4] = [0x06, 0x0E, 0x2B, 0x34];
/// A partition pack key's bytes 4–12 (the version byte, 7, not compared).
const PARTITION_KEY: [u8; 9] = [0x02, 0x05, 0x01, 0x01, 0x0D, 0x01, 0x02, 0x01, 0x01];
/// The largest run-in before the header partition pack.
const MAX_RUN_IN: u64 = 65_536;
/// The positions a header partition pack may start at (run-ins of 0 to [`MAX_RUN_IN`] bytes).
const RUN_IN_STARTS: usize = 65_537;
const TAG_INSTANCE_UID: u16 = 0x3C0A;
const TAG_PICTURE_ESSENCE_CODING: u16 = 0x3201;
const TAG_ESSENCE_CONTAINER: u16 = 0x3004;
const TAG_SAMPLE_RATE: u16 = 0x3001;
const TAG_CONTAINER_DURATION: u16 = 0x3002;
const TAG_STORED_HEIGHT: u16 = 0x3202;
const TAG_STORED_WIDTH: u16 = 0x3203;
const TAG_SAMPLED_HEIGHT: u16 = 0x3204;
const TAG_SAMPLED_WIDTH: u16 = 0x3205;
const TAG_DISPLAY_HEIGHT: u16 = 0x3208;
const TAG_DISPLAY_WIDTH: u16 = 0x3209;
const TAG_FRAME_LAYOUT: u16 = 0x320C;
const TAG_PACKAGE_TRACKS: u16 = 0x4403;
const TAG_TRACK_SEGMENT: u16 = 0x4803;
const TAG_EDIT_RATE: u16 = 0x4B01;
const TAG_DATA_DEFINITION: u16 = 0x0201;
const TAG_LENGTH: u16 = 0x0202;
/// Set kinds (key byte 14): material package, timeline track, sequence, source clip.
const SET_MATERIAL_PACKAGE: u8 = 0x36;
const SET_TIMELINE_TRACK: u8 = 0x3B;
const SET_SEQUENCE: u8 = 0x0F;
const SET_SOURCE_CLIP: u8 = 0x11;
/// `Frame Layout` 1: separate fields; the heights are a field's.
const LAYOUT_SEPARATE_FIELDS: u8 = 1;
/// The most tracks of one package looked at.
const MAX_PACKAGE_TRACKS: u32 = 1024;

fn is_partition_key(key: &[u8]) -> bool {
    key.get(..4) == Some(&UL_PREFIX[..]) && key.get(4..7) == PARTITION_KEY.get(..3) && key.get(8..13) == PARTITION_KEY.get(4..)
}

/// A header metadata set key: a local set with 2-byte tags and lengths (byte 5 `53`),
/// `0D 01 01 01 01 01 nn 00`; the set's kind is nn.
fn set_kind(key: &[u8]) -> Option<u8> {
    (key.get(..6) == Some(&[0x06, 0x0E, 0x2B, 0x34, 0x02, 0x53][..])
        && key.get(8..14) == Some(&[0x0D, 0x01, 0x01, 0x01, 0x01, 0x01][..])
        && key.get(15) == Some(&0x00))
    .then(|| key.get(14).copied())
    .flatten()
}

/// A picture essence descriptor's set: kind 27 generic picture, 28 CDCI, 29 RGBA, 51 MPEG video,
/// 5F VC-1 video, 69 TIFF.
fn is_picture_descriptor(key: &[u8]) -> bool {
    matches!(set_kind(key), Some(0x27 | 0x28 | 0x29 | 0x51 | 0x5F | 0x69))
}

/// The picture essence track data definition (`06 0E 2B 34 04 01 01 vv 01 03 02 02 01 00 00 00`).
fn is_picture_track(ul: &[u8]) -> bool {
    ul.get(..7) == Some(&[0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01][..]) && ul.get(8..16) == Some(&[0x01, 0x03, 0x02, 0x02, 0x01, 0x00, 0x00, 0x00][..])
}

/// A BER length at `at`: (length, bytes used).
fn ber(b: &[u8], at: usize) -> Option<(u64, usize)> {
    let first = *b.get(at)?;
    if first < 0x80 {
        return Some((u64::from(first), 1));
    }
    let n = usize::from(first & 0x7F);
    if n == 0 || n > 8 {
        return None;
    }
    let end = at.checked_add(1)?.checked_add(n)?;
    let value = b.get(at.checked_add(1)?..end)?.iter().fold(0u64, |v, &x| (v << 8) | u64::from(x));
    Some((value, n.checked_add(1)?))
}

/// KLV packets of an in-memory run: (key, value).
fn klvs(b: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let key = b.get(at..at.checked_add(16)?)?;
        let (len, used) = ber(b, at.checked_add(16)?)?;
        let start = at.checked_add(16)?.checked_add(used)?;
        let end = start.checked_add(usize::try_from(len).ok()?)?;
        let value = b.get(start..end)?;
        at = end;
        Some((key, value))
    })
    .take(MAX_STEPS)
}

/// The local tags of a set: (tag, value); the walk ends at a value that runs past the set.
fn local_tags(set: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let tag = u16::try_from(crate::bytes::be16(set, at)?).ok()?;
        let len = crate::bytes::be16(set, at.checked_add(2)?)? as usize;
        let start = at.checked_add(4)?;
        let end = start.checked_add(len)?;
        let value = set.get(start..end)?;
        at = end;
        Some((tag, value))
    })
    .take(MAX_STEPS)
}

fn local(set: &[u8], tag: u16) -> Option<&[u8]> {
    local_tags(set).find(|(t, _)| *t == tag).map(|(_, v)| v)
}

fn ul16(value: &[u8]) -> Option<[u8; 16]> {
    (value.len() == 16).then(|| crate::bytes::arr::<16>(value, 0)).flatten()
}

fn uint32(value: &[u8]) -> Option<u64> {
    (value.len() == 4).then(|| crate::bytes::be32(value, 0).map(u64::from)).flatten()
}

/// A positive `Int64` (a length); 0 and the negative "unknown" are `None`.
fn length64(value: &[u8]) -> Option<u64> {
    let v = i64::from_be_bytes((value.len() == 8).then(|| crate::bytes::arr::<8>(value, 0)).flatten()?);
    u64::try_from(v).ok().filter(|&v| v > 0)
}

/// A positive rational (two `Int32`, numerator then denominator), as a number.
fn rational(value: &[u8]) -> Option<f64> {
    (value.len() == 8).then_some(())?;
    let n = i32::from_be_bytes(crate::bytes::arr::<4>(value, 0)?);
    let d = i32::from_be_bytes(crate::bytes::arr::<4>(value, 4)?);
    (n > 0 && d > 0).then(|| f64::from(n) / f64::from(d))
}

/// A fill item's key: `06 0E 2B 34 01 01 01 vv 03 01 02 10 01 00 00 00` (the version byte, 7, not
/// compared).
fn is_fill_key(key: &[u8]) -> bool {
    key.get(..7) == Some(&[0x06, 0x0E, 0x2B, 0x34, 0x01, 0x01, 0x01][..]) && key.get(8..16) == Some(&[0x03, 0x01, 0x02, 0x10, 0x01, 0x00, 0x00, 0x00][..])
}

/// The partition pack at `at`: (where the header metadata starts, its byte count, the footer
/// partition's offset from the header partition). The metadata starts after the fill items that
/// follow the pack (KAG alignment): writers count `HeaderByteCount` from the primer pack, and a
/// count taken from the end of the pack only reaches further.
fn partition(source: &dyn ReadAt, at: u64) -> Option<(u64, u64, u64)> {
    let head = read_vec(source, at, 25)?;
    if !is_partition_key(&head) {
        return None;
    }
    let (len, used) = ber(&head, 16)?;
    let value_at = at.checked_add(16)?.checked_add(used as u64)?;
    let value = read_vec(source, value_at, len.min(88))?;
    let footer = crate::bytes::be64(&value, 24)?;
    let header_bytes = crate::bytes::be64(&value, 32)?;
    let mut metadata_at = value_at.checked_add(len)?;
    for _ in 0..16 {
        let Some(item) = read_upto(source, metadata_at, 25) else { break };
        if !is_fill_key(&item) {
            break;
        }
        let (fill, used) = ber(&item, 16)?;
        metadata_at = metadata_at.checked_add(16)?.checked_add(used as u64)?.checked_add(fill)?;
    }
    Some((metadata_at, header_bytes, footer))
}

/// What one partition's header metadata says about the picture.
#[derive(Clone, Copy, Default)]
struct MxfFacts {
    /// A picture descriptor was found.
    picture: bool,
    /// The first picture coding label, else the first essence container label.
    label: Option<[u8; 16]>,
    /// The first picture descriptor's sample rate, container duration (seconds) and size.
    rate: Option<f64>,
    container_duration: Option<f64>,
    size: Option<(u32, u32)>,
    /// The material package's first picture track: its length (seconds) and edit rate.
    track_duration: Option<f64>,
    track_rate: Option<f64>,
}

impl MxfFacts {
    fn duration(&self) -> Option<f64> {
        self.track_duration.or(self.container_duration)
    }

    fn frame_rate(&self) -> Option<f64> {
        self.rate.or(self.track_rate)
    }

    fn complete(&self) -> bool {
        self.label.is_some() && self.duration().is_some() && self.frame_rate().is_some() && self.size.is_some()
    }

    /// Each of `self`'s values, else `other`'s.
    fn or(self, other: MxfFacts) -> MxfFacts {
        MxfFacts {
            picture: self.picture || other.picture,
            label: self.label.or(other.label),
            rate: self.rate.or(other.rate),
            container_duration: self.container_duration.or(other.container_duration),
            size: self.size.or(other.size),
            track_duration: self.track_duration.or(other.track_duration),
            track_rate: self.track_rate.or(other.track_rate),
        }
    }
}

/// The rate, container duration and size a picture descriptor states.
fn picture_numbers(set: &[u8], facts: &mut MxfFacts) {
    let (mut stored, mut sampled, mut display) = ((None, None), (None, None), (None, None));
    let (mut length, mut layout) = (None, None);
    for (tag, value) in local_tags(set) {
        match tag {
            TAG_SAMPLE_RATE => facts.rate = rational(value),
            TAG_CONTAINER_DURATION => length = length64(value),
            TAG_STORED_WIDTH => stored.0 = uint32(value),
            TAG_STORED_HEIGHT => stored.1 = uint32(value),
            TAG_SAMPLED_WIDTH => sampled.0 = uint32(value),
            TAG_SAMPLED_HEIGHT => sampled.1 = uint32(value),
            TAG_DISPLAY_WIDTH => display.0 = uint32(value),
            TAG_DISPLAY_HEIGHT => display.1 = uint32(value),
            TAG_FRAME_LAYOUT => layout = (value.len() == 1).then(|| value.first().copied()).flatten(),
            _ => {}
        }
    }
    facts.container_duration = length.zip(facts.rate).and_then(|(n, r)| positive(n as f64 / r));
    let fields = if layout == Some(LAYOUT_SEPARATE_FIELDS) { 2 } else { 1 };
    facts.size = [display, sampled, stored].into_iter().find_map(|(w, h)| dims(w?, h?.checked_mul(fields)?));
}

/// The material package's first picture track: (length in seconds, edit rate).
fn picture_track(sets: &HashMap<[u8; 16], (u8, &[u8])>, package: &[u8]) -> Option<(Option<f64>, Option<f64>)> {
    let batch = local(package, TAG_PACKAGE_TRACKS)?;
    let count = crate::bytes::be32(batch, 0)?.min(MAX_PACKAGE_TRACKS) as usize;
    (crate::bytes::be32(batch, 4)? == 16).then_some(())?;
    (0..count).find_map(|i| {
        let uid = crate::bytes::arr::<16>(batch, i.checked_mul(16)?.checked_add(8)?)?;
        let &(kind, track) = sets.get(&uid)?;
        (kind == SET_TIMELINE_TRACK).then_some(())?;
        let &(seq_kind, segment) = sets.get(&ul16(local(track, TAG_TRACK_SEGMENT)?)?)?;
        matches!(seq_kind, SET_SEQUENCE | SET_SOURCE_CLIP).then_some(())?;
        is_picture_track(local(segment, TAG_DATA_DEFINITION)?).then_some(())?;
        let edit_rate = local(track, TAG_EDIT_RATE).and_then(rational);
        let length = local(segment, TAG_LENGTH).and_then(length64);
        Some((length.zip(edit_rate).and_then(|(n, r)| positive(n as f64 / r)), edit_rate))
    })
}

/// What the header metadata at `at` says about the picture.
fn mxf_metadata(source: &dyn ReadAt, at: u64, count: u64) -> Option<MxfFacts> {
    let metadata = read_upto(source, at, count)?;
    let mut facts = MxfFacts::default();
    let mut container = None;
    let mut sets: HashMap<[u8; 16], (u8, &[u8])> = HashMap::new();
    let mut package = None;
    for (key, set) in klvs(&metadata) {
        if is_picture_descriptor(key) {
            for (tag, value) in local_tags(set) {
                match tag {
                    TAG_PICTURE_ESSENCE_CODING if facts.label.is_none() => facts.label = ul16(value),
                    TAG_ESSENCE_CONTAINER if container.is_none() => container = ul16(value),
                    _ => {}
                }
            }
            if !facts.picture {
                facts.picture = true;
                picture_numbers(set, &mut facts);
            }
        } else if let Some(kind) = set_kind(key) {
            if kind == SET_MATERIAL_PACKAGE && package.is_none() {
                package = Some(set);
            }
            if let Some(uid) = local(set, TAG_INSTANCE_UID).and_then(ul16) {
                sets.entry(uid).or_insert((kind, set));
            }
        }
    }
    facts.label = facts.label.or(container);
    if let Some((duration, rate)) = package.and_then(|p| picture_track(&sets, p)) {
        facts.track_duration = duration;
        facts.track_rate = rate;
    }
    Some(facts)
}

/// The first picture descriptor and picture track of an MXF file (header partition, the footer's
/// for what the header leaves unsaid).
fn mxf(source: &dyn ReadAt) -> Option<ContainerVideo> {
    let probe = read_upto(source, 0, MAX_RUN_IN.saturating_add(16))?;
    let run_in = probe.windows(13).take(RUN_IN_STARTS).position(is_partition_key)? as u64;
    let (metadata_at, header_bytes, footer) = partition(source, run_in)?;
    let mut facts = if header_bytes > 0 { mxf_metadata(source, metadata_at, header_bytes).unwrap_or_default() } else { MxfFacts::default() };
    if !facts.complete()
        && footer > 0
        && let Some((footer_at, footer_bytes, _)) = run_in.checked_add(footer).and_then(|at| partition(source, at))
        && footer_bytes > 0
        && let Some(more) = mxf_metadata(source, footer_at, footer_bytes)
    {
        facts = facts.or(more);
    }
    (facts.picture || facts.label.is_some()).then_some(())?;
    Some(ContainerVideo {
        container: ContainerKind::Mxf,
        tag: facts.label.map(CodecTag::Mxf),
        duration: facts.duration(),
        frame_rate: facts.frame_rate(),
        size: facts.size,
    })
}
