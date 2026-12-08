//! The video codec of a Matroska / WebM, AVI or MXF file, from its headers alone (0.16.0): no frame
//! is decoded and no index, cluster or essence is read. The QuickTime / MP4 counterpart is
//! [`crate::container::first_video_fourcc`]; together they name the codec of every container a VJ
//! library holds.
//!
//! The container is recognised by its content, never by the file name:
//!
//! - **Matroska / WebM** (EBML header `1A 45 DF A3`, DocType `matroska` or `webm`): the first
//!   `TrackEntry` whose `TrackType` is 1 (video), its `CodecID` and, for the identifiers that carry
//!   their codec there, its `CodecPrivate`. The `Tracks` element is found by walking the `Segment`'s
//!   top-level elements, or through the `SeekHead` when `Tracks` comes after the first `Cluster`.
//!   Written from RFC 8794 (EBML: variable-size element IDs and data sizes, the unknown size) and
//!   RFC 9559 (Matroska: the element IDs `Segment` 0x18538067, `SeekHead` 0x114D9B74, `Seek` 0x4DBB,
//!   `SeekID` 0x53AB, `SeekPosition` 0x53AC, `Tracks` 0x1654AE6B, `TrackEntry` 0xAE, `TrackType`
//!   0x83, `CodecID` 0x86, `CodecPrivate` 0x63A2, `Cluster` 0x1F43B675) with the Matroska codec
//!   mappings (`V_MS/VFW/FOURCC`: `CodecPrivate` is a `BITMAPINFOHEADER`; `V_QUICKTIME`: the sample
//!   description from its size and FourCC on; `V_PRORES`: the FourCC of the MP4 sample entry).
//! - **AVI** (`RIFF` form `AVI `): the first stream list (`LIST 'strl'` inside `LIST 'hdrl'`) whose
//!   stream header (`strh`) has type `vids`; its format chunk (`strf`, a `BITMAPINFOHEADER`) names the
//!   codec in `biCompression` (offset 16), else the stream header's `fccHandler`. Written from
//!   Microsoft's "AVI RIFF File Reference" (`AVISTREAMHEADER`, `BITMAPINFOHEADER`; chunks padded to
//!   an even size). The walk stops at `LIST 'movi'`.
//! - **MXF** (a header partition pack, after a run-in of at most 64 KiB): the picture essence
//!   descriptors of the header metadata (generic picture, CDCI, RGBA, MPEG video, VC-1 video, TIFF;
//!   local sets with 2-byte tags and lengths), their `Picture Essence Coding` (local tag 0x3201), or
//!   failing that the descriptor's `Essence Container` (0x3004). When the header partition carries no
//!   metadata, the footer partition's is read. Written from SMPTE ST 377-1 (KLV with BER lengths,
//!   the partition pack, header metadata local sets, ULs compared without their version byte) and the
//!   SMPTE Metadata Registry (Labels: the picture coding and essence container labels; Groups: the
//!   descriptor keys and their local tags).
//!
//! An identifier this module has no name for gives `None` from [`ContainerCodec::name`]: nothing is
//! guessed. Reads are bounded (at most [`MAX_HEADER_READ`] bytes of any one header), every length is
//! hostile, and a malformed structure ends the walk with `None`.

use crate::container::{FileSource, ReadAt};
use crate::names::codec_name;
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

/// The first video codec of a Matroska / WebM, AVI or MXF file (`None`: not one of these, no video
/// track, unreadable, or no file).
pub fn container_video_codec(path: &Path) -> Option<ContainerCodec> {
    container_video_codec_in(&FileSource::open(path).ok()?)
}

/// [`container_video_codec`] over any byte source.
pub fn container_video_codec_in(source: &dyn ReadAt) -> Option<ContainerCodec> {
    let head = read_vec(source, 0, 12)?;
    if head.get(..4) == Some(&EBML_MAGIC[..]) {
        return matroska(source).map(|(id, fourcc)| ContainerCodec { container: ContainerKind::Matroska, tag: CodecTag::Matroska { id, fourcc } });
    }
    if head.get(..4) == Some(b"RIFF") && head.get(8..12) == Some(b"AVI ") {
        return avi(source).map(|cc| ContainerCodec { container: ContainerKind::Avi, tag: CodecTag::FourCc(cc) });
    }
    mxf(source).map(|ul| ContainerCodec { container: ContainerKind::Mxf, tag: CodecTag::Mxf(ul) })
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
const ID_TRACKS: u32 = 0x1654_AE6B;
const ID_TRACKENTRY: u32 = 0xAE;
const ID_TRACKTYPE: u32 = 0x83;
const ID_CODECID: u32 = 0x86;
const ID_CODECPRIVATE: u32 = 0x63A2;
const ID_CLUSTER: u32 = 0x1F43_B675;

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

fn ebml_string(data: &[u8]) -> String {
    let end = data.iter().position(|&b| b == 0).unwrap_or(data.len());
    String::from_utf8_lossy(data.get(..end).unwrap_or_default()).into_owned()
}

/// The `CodecID` of the first video track and the FourCC its `CodecPrivate` carries.
fn matroska(source: &dyn ReadAt) -> Option<(String, Option<[u8; 4]>)> {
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
    let mut tracks_at = None;
    let mut at = segment.data;
    for _ in 0..MAX_STEPS {
        if at >= seg_end {
            break;
        }
        let Some(el) = element_at(source, at) else { break };
        match el.id {
            ID_TRACKS => return matroska_tracks(source, el),
            ID_SEEKHEAD if tracks_at.is_none() => tracks_at = seek_tracks(source, el, segment.data),
            ID_CLUSTER => break,
            _ => {}
        }
        let Some(next) = el.size.and_then(|s| el.data.checked_add(s)) else { break };
        at = next;
    }
    let el = element_at(source, tracks_at?)?;
    (el.id == ID_TRACKS).then_some(())?;
    matroska_tracks(source, el)
}

/// The `Tracks` position a `SeekHead` names (relative to the Segment's data).
fn seek_tracks(source: &dyn ReadAt, seekhead: Element, segment_data: u64) -> Option<u64> {
    let body = read_vec(source, seekhead.data, seekhead.size?.min(MAX_HEADER_READ))?;
    children(&body).filter(|(id, _)| *id == ID_SEEK).find_map(|(_, seek)| {
        let mut target = None;
        let mut position = None;
        for (id, data) in children(seek) {
            match id {
                ID_SEEKID => target = Some(data),
                ID_SEEKPOSITION => position = ebml_uint(data),
                _ => {}
            }
        }
        (target? == [0x16, 0x54, 0xAE, 0x6B]).then_some(())?;
        segment_data.checked_add(position?)
    })
}

fn matroska_tracks(source: &dyn ReadAt, tracks: Element) -> Option<(String, Option<[u8; 4]>)> {
    let body = read_upto(source, tracks.data, tracks.size.unwrap_or(MAX_HEADER_READ))?;
    children(&body).filter(|(id, _)| *id == ID_TRACKENTRY).find_map(|(_, entry)| {
        let mut kind = None;
        let mut codec = None;
        let mut private: &[u8] = &[];
        for (id, data) in children(entry) {
            match id {
                ID_TRACKTYPE => kind = ebml_uint(data),
                ID_CODECID => codec = Some(ebml_string(data)),
                ID_CODECPRIVATE => private = data,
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
        Some((codec, fourcc))
    })
}

// MARK: - AVI (Microsoft AVI RIFF File Reference)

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

/// The first video stream's `biCompression` (else its `fccHandler`).
fn avi(source: &dyn ReadAt) -> Option<[u8; 4]> {
    // The top level of the RIFF form: `LIST 'hdrl'` comes first; stop at `LIST 'movi'`.
    let mut at = 12u64;
    for _ in 0..MAX_STEPS {
        let head = read_vec(source, at, 12)?;
        let id = crate::bytes::arr::<4>(&head, 0)?;
        let size = u64::from(crate::bytes::le32(&head, 4)?);
        if &id == b"LIST" {
            match head.get(8..12)? {
                b"hdrl" => return avi_hdrl(&read_upto(source, at.checked_add(12)?, size.checked_sub(4)?)?),
                b"movi" => return None,
                _ => {}
            }
        }
        at = at.checked_add(8)?.checked_add(size)?.checked_add(size & 1)?;
    }
    None
}

fn avi_hdrl(hdrl: &[u8]) -> Option<[u8; 4]> {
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
        format.and_then(|f| crate::bytes::arr::<4>(f, 16)).or_else(|| crate::bytes::arr::<4>(header, 4))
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
const TAG_PICTURE_ESSENCE_CODING: u16 = 0x3201;
const TAG_ESSENCE_CONTAINER: u16 = 0x3004;

fn is_partition_key(key: &[u8]) -> bool {
    key.get(..4) == Some(&UL_PREFIX[..]) && key.get(4..7) == PARTITION_KEY.get(..3) && key.get(8..13) == PARTITION_KEY.get(4..)
}

/// A picture essence descriptor's set key: a local set with 2-byte tags and lengths (byte 5 `53`),
/// `0D 01 01 01 01 01 nn 00` with nn = 27 generic picture, 28 CDCI, 29 RGBA, 51 MPEG video,
/// 5F VC-1 video, 69 TIFF.
fn is_picture_descriptor(key: &[u8]) -> bool {
    key.get(..6) == Some(&[0x06, 0x0E, 0x2B, 0x34, 0x02, 0x53][..])
        && key.get(8..13) == Some(&[0x0D, 0x01, 0x01, 0x01, 0x01][..])
        && key.get(13) == Some(&0x01)
        && matches!(key.get(14), Some(0x27 | 0x28 | 0x29 | 0x51 | 0x5F | 0x69))
        && key.get(15) == Some(&0x00)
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

/// The picture coding label of the header metadata at `at` (else its essence container label).
fn mxf_metadata(source: &dyn ReadAt, at: u64, count: u64) -> Option<[u8; 16]> {
    let metadata = read_upto(source, at, count)?;
    let mut container = None;
    for (_, set) in klvs(&metadata).filter(|(key, _)| is_picture_descriptor(key)) {
        let mut tags = 0usize;
        while let (Some(tag), Some(len)) = (crate::bytes::be16(set, tags), crate::bytes::be16(set, tags.saturating_add(2))) {
            let start = tags.saturating_add(4);
            let end = start.saturating_add(len as usize);
            let value = crate::bytes::arr::<16>(set, start).filter(|_| len == 16);
            match u16::try_from(tag).ok() {
                Some(TAG_PICTURE_ESSENCE_CODING) if value.is_some() => return value,
                Some(TAG_ESSENCE_CONTAINER) if container.is_none() => container = value,
                _ => {}
            }
            tags = end;
        }
    }
    container
}

/// The picture coding label of the first picture descriptor (header partition, else footer).
fn mxf(source: &dyn ReadAt) -> Option<[u8; 16]> {
    let probe = read_upto(source, 0, MAX_RUN_IN.saturating_add(16))?;
    let run_in = probe.windows(13).take(RUN_IN_STARTS).position(is_partition_key)? as u64;
    let (metadata_at, header_bytes, footer) = partition(source, run_in)?;
    if header_bytes > 0
        && let Some(ul) = mxf_metadata(source, metadata_at, header_bytes)
    {
        return Some(ul);
    }
    (footer > 0).then_some(())?;
    let (metadata_at, footer_bytes, _) = partition(source, run_in.checked_add(footer)?)?;
    (footer_bytes > 0).then_some(())?;
    mxf_metadata(source, metadata_at, footer_bytes)
}
