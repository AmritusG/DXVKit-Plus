//! Display names: what a viewer calls a codec and a container, and the line it shows for a file
//! nothing plays — Swift Glance's, so the Rust family reads the same.
//!
//! - [`codec_name`]: `DXVDetector.displayName` (glance/Sources/GlanceCore/DXVDetector.swift:28-57),
//!   plus `Hap7` "HAP R" and `HapH` "HAP HDR", which only the Rust family plays (the HAP
//!   specification's own names are "Hap R" and "Hap HDR", Vidvox/hap documentation/HapVideoDRAFT.md
//!   "Names and Identifiers"; the family writes "HAP" as Swift Glance does). 0.17.0 names the other
//!   sample-entry FourCCs QuickTime and MP4 files carry, which Swift Glance shows raw (DNxHD / DNxHR,
//!   PNG, CineForm, NotchLC, uncompressed YUV / RGB, DV, MPEG-2 / XDCAM, AVC-Intra, …): each one
//!   checked by remuxing a stream under the FourCC and asking ffprobe which codec it is.
//! - [`vc3_name`] / [`track_codec_label`] (0.17.0): DNxHD or DNxHR by the compression ID a VC-3
//!   frame's header states, for a track whose FourCC (`AVdn`, `AVdh`) a writer may use for either.
//! - [`container_name`]: the file name's extension in upper case, `this container` without one
//!   (`AVPlaybackController.inspect`, glance/Sources/Glance/AVPlaybackController.swift:84-91).
//! - [`unsupported_message`]: `<codec> in <CONTAINER> is not supported`, else `<CONTAINER> files
//!   are not supported`; the codec from [`crate::container::first_video_fourcc`] or a Matroska
//!   `V_...` codec id (`matroskaCodec`, AVPlaybackController.swift:110-123).

use crate::container::first_video_fourcc;
use std::io::Read;
use std::path::Path;

/// The name for a sample-entry FourCC; `None` for a FourCC without one (show the FourCC itself:
/// [`codec_label`]).
pub fn codec_name(fourcc: &[u8]) -> Option<&'static str> {
    Some(match fourcc {
        b"DXD3" | b"DXD4" => "DXV3",
        b"DXDI" => "DXV1",
        b"rle " => "QuickTime Animation",
        b"Hap1" => "HAP",
        b"Hap5" => "HAP Alpha",
        b"HapY" => "HAP Q",
        b"HapM" => "HAP Q Alpha",
        b"HapA" => "HAP Alpha-only",
        b"Hap7" => "HAP R",
        b"HapH" => "HAP HDR",
        b"jpeg" | b"mjpa" | b"mjpb" | b"mjpg" => "Motion JPEG",
        b"apch" => "ProRes 422 HQ",
        b"apcn" => "ProRes 422",
        b"apcs" => "ProRes 422 LT",
        b"apco" => "ProRes 422 Proxy",
        b"ap4h" => "ProRes 4444",
        b"ap4x" => "ProRes 4444 XQ",
        b"avc1" | b"avc3" => "H.264",
        b"hvc1" | b"hev1" => "HEVC",
        b"av01" => "AV1",
        b"vp09" => "VP9",
        b"mp4v" => "MPEG-4",
        // 0.17.0: the other sample entries of QuickTime / MP4 files.
        b"AVdn" => "DNxHD", // Avid's FourCCs: AVdn DNxHD, AVdh DNxHR (the frame's compression ID decides: [`track_codec_label`])
        b"AVdh" => "DNxHR",
        b"png " => "PNG",
        b"CFHD" => "CineForm",
        b"nclc" => "NotchLC",
        b"tiff" => "TIFF",
        b"gif " => "GIF",
        b"mjp2" => "JPEG 2000",
        b"cvid" => "Cinepak",
        b"SVQ1" => "Sorenson Video",
        b"SVQ3" => "Sorenson Video 3",
        b"h263" | b"s263" => "H.263",
        b"vp08" => "VP8",
        b"dvhe" => "HEVC", // Dolby Vision (`dvh1` is also DVCPRO HD: not named)
        b"dva1" | b"dvav" => "H.264",
        b"ai5p" | b"ai5q" | b"ai52" | b"ai53" | b"ai55" | b"ai56" | b"ai1p" | b"ai1q" | b"ai12" | b"ai13" | b"ai15" | b"ai16" | b"AVin" => "H.264", // AVC-Intra
        b"m1v " | b"mp1v" => "MPEG-1",
        b"m2v1" | b"mp2v" | b"mx3n" | b"mx3p" | b"mx4n" | b"mx4p" | b"mx5n" | b"mx5p" | b"xdhd" | b"xdh2" => "MPEG-2",
        [b'x', b'd', b'v', b'1'..=b'9' | b'a'..=b'f'] | [b'x', b'd', b'5', b'1' | b'4' | b'5' | b'9' | b'a'..=b'f'] | [b'h', b'd', b'v', b'1'..=b'9'] => {
            "MPEG-2"
        } // XDCAM HD / HD422, HDV
        b"dvc " | b"dvcp" | b"dvpp" | b"dv5n" | b"dv5p" | b"dvh2" | b"dvh3" | b"dvh5" | b"dvh6" | b"dvhp" | b"dvhq" => "DV",
        b"raw " | b"2vuy" | b"yuv2" | b"v210" | b"v308" | b"v408" | b"v410" | b"r210" | b"R10k" | b"b64a" | b"b48r" => "Uncompressed",
        b"FFV1" => "FFV1",
        b"HFYU" => "HuffYUV",
        b"ULRG" | b"ULRA" | b"ULY0" | b"ULY2" | b"ULY4" | b"ULH0" | b"ULH2" | b"ULH4" => "Ut Video",
        _ => return None,
    })
}

/// DNxHD or DNxHR from the start of a VC-3 coded frame: the header prefix `00 00 02 80`, then the
/// compression ID, a big-endian 32-bit number at byte 0x28. The IDs are the SMPTE registry's
/// (Labels, `SMPTE VC-3 ID nnnn`): 1235–1260 DNxHD, 1270–1274 DNxHR (the resolution-independent
/// family). An ID outside the registry, or a frame without the prefix, names nothing. The ID's
/// position was confirmed on frames whose MXF picture coding label states the ID (FFmpeg's DNxHD
/// and DNxHR, all six profiles).
pub fn vc3_name(frame: &[u8]) -> Option<&'static str> {
    (frame.get(..4)? == [0x00, 0x00, 0x02, 0x80]).then_some(())?;
    match crate::bytes::be32(frame, 0x28)? {
        1235 | 1237 | 1238 | 1241 | 1242 | 1243 | 1244 | 1250 | 1251 | 1252 | 1253 | 1256 | 1258 | 1259 | 1260 => Some("DNxHD"),
        1270..=1274 => Some("DNxHR"),
        _ => None,
    }
}

/// The bytes of a VC-3 frame [`vc3_name`] reads.
pub const VC3_HEADER_BYTES: usize = 0x2C;

/// A video track's codec label: [`codec_label`] of its FourCC, except that a DNx track (`AVdn`,
/// `AVdh`) is named by its first frame's compression ID when the frame states one ([`vc3_name`]).
pub fn track_codec_label(movie: &crate::container::Movie, track: &crate::container::VideoTrack) -> String {
    if matches!(&track.fourcc, b"AVdn" | b"AVdh") {
        let mut head = [0u8; VC3_HEADER_BYTES];
        if movie.read_sample_head(track, 0, &mut head).is_ok()
            && let Some(name) = vc3_name(&head)
        {
            return name.to_string();
        }
    }
    codec_label(&track.fourcc)
}

/// [`codec_name`], or the FourCC itself with spaces and tabs trimmed (Swift Glance's fallback).
pub fn codec_label(fourcc: &[u8]) -> String {
    codec_name(fourcc).map_or_else(|| String::from_utf8_lossy(fourcc).trim_matches([' ', '\t']).to_string(), str::to_string)
}

/// The container's name: the extension in upper case, `this container` without one.
pub fn container_name(path: &Path) -> String {
    match path.extension().map(|e| e.to_string_lossy()) {
        Some(e) if !e.is_empty() => e.to_uppercase(),
        _ => "this container".into(),
    }
}

/// The line a viewer shows for a file nothing plays (Swift Glance's words).
pub fn unsupported_message(path: &Path) -> String {
    let container = container_name(path);
    match first_video_fourcc(path).map(|cc| codec_label(&cc)).or_else(|| matroska_codec(path)) {
        Some(codec) => format!("{codec} in {container} is not supported"),
        None => format!("{container} files are not supported"),
    }
}

/// The video codec of a Matroska / WebM file (by extension, as Swift Glance decides), from the first
/// `V_...` codec id in its first MiB.
fn matroska_codec(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    if !["mkv", "webm", "mk3d"].contains(&ext.as_str()) {
        return None;
    }
    let mut head = Vec::new();
    std::fs::File::open(path).ok()?.take(1 << 20).read_to_end(&mut head).ok()?;
    let at = head.windows(2).position(|w| w == b"V_")?;
    let id: String = head
        .get(at..)?
        .iter()
        .take(32)
        .take_while(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || **b == b'_' || **b == b'/')
        .map(|&b| char::from(b))
        .collect();
    let name = match id.as_str() {
        "V_VP8" => "VP8",
        "V_VP9" => "VP9",
        "V_AV1" => "AV1",
        "V_MPEGH/ISO/HEVC" => "HEVC",
        "V_MPEG4/ISO/AVC" => "H.264",
        "V_PRORES" => "ProRes",
        "V_THEORA" => "Theora",
        "V_MPEG2" => "MPEG-2",
        "V_MS/VFW/FOURCC" => "VfW",
        other => return other.get(2..).filter(|rest| !rest.is_empty()).map(str::to_string),
    };
    Some(name.to_string())
}

/// An audio track's display name (0.11.0): `PCM 16-bit integer LE`, `PCM 32-bit float BE`, `AAC`,
/// a few well-known compressed formats by FourCC / object type, else the FourCC.
pub fn audio_codec_label(track: &crate::container::AudioTrack) -> String {
    if let Some(f) = track.pcm {
        let kind = if f.float {
            "float"
        } else if f.signed {
            "integer"
        } else {
            "unsigned integer"
        };
        let order = if f.bytes > 1 { if f.big_endian { " BE" } else { " LE" } } else { "" };
        return format!("PCM {}-bit {kind}{order}", f.bits);
    }
    let named = match (&track.fourcc, track.object_type) {
        (b"mp4a", 0x40 | 0x66 | 0x67 | 0x68) => "AAC",
        (b"mp4a", 0x69 | 0x6B) | (b".mp3", _) => "MP3",
        (b"fLaC", _) => "FLAC",
        (b"alac", _) => "Apple Lossless",
        (b"ac-3", _) => "AC-3",
        (b"ec-3", _) => "E-AC-3",
        (b"Opus", _) => "Opus",
        (b"lpcm", _) => "PCM",
        _ => return codec_label(&track.fourcc),
    };
    named.to_string()
}
