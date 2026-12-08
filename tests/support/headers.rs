//! Writers for the headers `container_codec` reads: Matroska / WebM (EBML), AVI (RIFF) and MXF (KLV),
//! from the same specifications (RFC 8794 / RFC 9559, Microsoft's AVI RIFF reference, SMPTE ST 377-1
//! and the SMPTE registry). Headers only: no frame data, so every file is a few hundred bytes (an
//! AVI's frames are empty chunks). 0.17.0 adds the length, rate and size fields. CC0.
#![allow(dead_code, clippy::unwrap_used, clippy::indexing_slicing, clippy::arithmetic_side_effects)]

// MARK: - Matroska

/// An EBML element: the ID's own bytes, an 8-byte data size, the body.
pub fn el(id: u32, body: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = id.to_be_bytes().iter().copied().skip_while(|&b| b == 0).collect();
    out.push(0x01);
    out.extend_from_slice(&(body.len() as u64).to_be_bytes()[1..]);
    out.extend_from_slice(body);
    out
}

/// An EBML element whose data size is unknown (all value bits set).
pub fn el_unknown(id: u32, body: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = id.to_be_bytes().iter().copied().skip_while(|&b| b == 0).collect();
    out.push(0xFF);
    out.extend_from_slice(body);
    out
}

pub fn uint(id: u32, v: u64) -> Vec<u8> {
    el(id, &v.to_be_bytes())
}

/// A track for [`mkv`]: TrackType (1 video, 2 audio), CodecID, CodecPrivate.
pub struct Track<'a> {
    pub kind: u64,
    pub codec: &'a str,
    pub private: &'a [u8],
}

pub fn video(codec: &str) -> Track<'_> {
    Track { kind: 1, codec, private: &[] }
}

pub fn track_entry(number: u64, t: &Track<'_>) -> Vec<u8> {
    let mut body = uint(0xD7, number); // TrackNumber
    body.extend(uint(0x83, t.kind));
    body.extend(el(0x86, t.codec.as_bytes()));
    if !t.private.is_empty() {
        body.extend(el(0x63A2, t.private));
    }
    el(0xAE, &body)
}

pub fn tracks(list: &[Track<'_>]) -> Vec<u8> {
    let body: Vec<u8> = list.iter().enumerate().flat_map(|(i, t)| track_entry(i as u64 + 1, t)).collect();
    el(0x1654_AE6B, &body)
}

pub fn ebml_header(doctype: &str) -> Vec<u8> {
    let mut body = uint(0x4286, 1); // EBMLVersion
    body.extend(uint(0x42F7, 1)); // EBMLReadVersion
    body.extend(el(0x4282, doctype.as_bytes()));
    body.extend(uint(0x4287, 4)); // DocTypeVersion
    el(0x1A45_DFA3, &body)
}

/// Where `Tracks` goes in [`mkv`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Info, Tracks, Cluster: the usual muxer order.
    TracksFirst,
    /// SeekHead, Info, Cluster, Tracks: found only through the SeekHead.
    TracksAfterCluster,
    /// Info, Tracks, Cluster inside a Segment of unknown size (a live WebM).
    UnknownSegmentSize,
    /// SeekHead, Cluster, Info, Tracks: both found only through the SeekHead (0.17.0).
    AllAfterCluster,
}

/// An `Info` element: `TimestampScale` (`None`: left out, the default applies) and `Duration` as an
/// 8-byte or, with `float32`, a 4-byte float.
pub fn info(scale: Option<u64>, duration: Option<f64>, float32: bool) -> Vec<u8> {
    let mut body = scale.map(|s| uint(0x2AD7B1, s)).unwrap_or_default();
    if let Some(d) = duration {
        body.extend(if float32 { el(0x4489, &(d as f32).to_be_bytes()) } else { el(0x4489, &d.to_be_bytes()) });
    }
    el(0x1549_A966, &body)
}

/// A `Video` element: `PixelWidth` / `PixelHeight`, the crops (top, bottom, left, right; 0 left
/// out) and a `Projection` with `ProjectionPoseRoll` (`None`: no Projection).
pub fn video_element(width: Option<u64>, height: Option<u64>, crop: [u64; 4], roll: Option<f64>) -> Vec<u8> {
    let mut body = Vec::new();
    if let Some(w) = width {
        body.extend(uint(0xB0, w));
    }
    if let Some(h) = height {
        body.extend(uint(0xBA, h));
    }
    for (id, v) in [0x54BB, 0x54AA, 0x54CC, 0x54DD].into_iter().zip(crop) {
        if v > 0 {
            body.extend(uint(id, v));
        }
    }
    if let Some(r) = roll {
        body.extend(el(0x7670, &[uint(0x7671, 0), el(0x7675, &r.to_be_bytes())].concat()));
    }
    el(0xE0, &body)
}

/// A video `TrackEntry` with a `DefaultDuration` (ns, `None`: left out) and a `Video` element.
pub fn video_entry(codec: &str, default_duration: Option<u64>, video: &[u8]) -> Vec<u8> {
    let mut body = uint(0xD7, 1);
    body.extend(uint(0x83, 1));
    body.extend(el(0x86, codec.as_bytes()));
    if let Some(d) = default_duration {
        body.extend(uint(0x23E383, d));
    }
    body.extend_from_slice(video);
    el(0x1654_AE6B, &el(0xAE, &body))
}

/// A Matroska file: EBML header, Void, then a Segment laid out as `layout` says.
pub fn mkv(doctype: &str, list: &[Track<'_>], layout: Layout) -> Vec<u8> {
    mkv_raw(doctype, el(0x1549_A966, &uint(0x2AD7B1, 1_000_000)), tracks(list), layout)
}

/// A Matroska file from a ready `Info` and `Tracks` element.
pub fn mkv_raw(doctype: &str, info: Vec<u8>, tracks: Vec<u8>, layout: Layout) -> Vec<u8> {
    let cluster = el(0x1F43_B675, &uint(0xE7, 0)); // Timestamp
    let segment_body = match layout {
        Layout::TracksFirst | Layout::UnknownSegmentSize => [info, tracks, cluster].concat(),
        Layout::TracksAfterCluster => {
            // SeekHead with one Seek (SeekID = Tracks, SeekPosition as 8 bytes); its size is fixed.
            let seek_len = el(0x114D_9B74, &el(0x4DBB, &[el(0x53AB, &[0x16, 0x54, 0xAE, 0x6B]), uint(0x53AC, 0)].concat())).len();
            let position = (seek_len + info.len() + cluster.len()) as u64;
            let seekhead = el(0x114D_9B74, &el(0x4DBB, &[el(0x53AB, &[0x16, 0x54, 0xAE, 0x6B]), uint(0x53AC, position)].concat()));
            [seekhead, info, cluster, tracks].concat()
        }
        Layout::AllAfterCluster => {
            let seek = |id: [u8; 4], at: u64| el(0x4DBB, &[el(0x53AB, &id), uint(0x53AC, at)].concat());
            let seek_len = el(0x114D_9B74, &[seek([0; 4], 0), seek([0; 4], 0)].concat()).len();
            let info_at = (seek_len + cluster.len()) as u64;
            let tracks_at = info_at + info.len() as u64;
            let seekhead = el(0x114D_9B74, &[seek([0x15, 0x49, 0xA9, 0x66], info_at), seek([0x16, 0x54, 0xAE, 0x6B], tracks_at)].concat());
            [seekhead, cluster, info, tracks].concat()
        }
    };
    let segment = if layout == Layout::UnknownSegmentSize { el_unknown(0x1853_8067, &segment_body) } else { el(0x1853_8067, &segment_body) };
    [ebml_header(doctype), el(0xEC, &[0; 3]), segment].concat()
}

/// A `BITMAPINFOHEADER` (40 bytes) with `biCompression` = `fourcc`.
pub fn bitmapinfoheader(fourcc: [u8; 4]) -> Vec<u8> {
    bitmapinfoheader_sized(fourcc, 64, 36)
}

/// A `BITMAPINFOHEADER` of `width` × `height` (a negative height: top-down rows).
pub fn bitmapinfoheader_sized(fourcc: [u8; 4], width: i32, height: i32) -> Vec<u8> {
    let mut b = Vec::with_capacity(40);
    b.extend(40u32.to_le_bytes());
    b.extend(width.to_le_bytes());
    b.extend(height.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(24u16.to_le_bytes());
    b.extend(fourcc);
    b.extend([0u8; 20]);
    b
}

// MARK: - AVI

pub fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend((body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
    out
}

pub fn list(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    chunk(b"LIST", &[kind.as_slice(), body].concat())
}

/// A stream for [`avi`]: `strh` type and handler, and the `strf` body (`None`: no `strf`).
pub struct Stream {
    pub kind: [u8; 4],
    pub handler: [u8; 4],
    pub format: Option<Vec<u8>>,
    /// `strh` `dwScale`, `dwRate`, `dwLength` (0.17.0; the length is also how many empty frame
    /// chunks `movi` holds for a video stream).
    pub scale: u32,
    pub rate: u32,
    pub length: u32,
}

pub fn vids(fourcc: [u8; 4]) -> Stream {
    Stream { kind: *b"vids", handler: fourcc, format: Some(bitmapinfoheader(fourcc)), scale: 0, rate: 0, length: 0 }
}

pub fn auds() -> Stream {
    // A WAVEFORMATEX for 16-bit stereo PCM.
    let mut wf = Vec::new();
    wf.extend(1u16.to_le_bytes());
    wf.extend(2u16.to_le_bytes());
    wf.extend(48_000u32.to_le_bytes());
    wf.extend(192_000u32.to_le_bytes());
    wf.extend(4u16.to_le_bytes());
    wf.extend(16u16.to_le_bytes());
    Stream { kind: *b"auds", handler: [0; 4], format: Some(wf), scale: 4, rate: 192_000, length: 0 }
}

/// An AVI file: optional odd-sized JUNK before `hdrl`, `avih`, one `strl` per stream, an empty `movi`.
pub fn avi(streams: &[Stream], junk_first: bool) -> Vec<u8> {
    avi_sized(streams, junk_first, (0, 0))
}

/// [`avi`] with the main header's `dwWidth` × `dwHeight`; `movi` holds `length` empty frame chunks of
/// the first video stream.
pub fn avi_sized(streams: &[Stream], junk_first: bool, main_size: (u32, u32)) -> Vec<u8> {
    let mut avih = [0u8; 56];
    avih[32..36].copy_from_slice(&main_size.0.to_le_bytes());
    avih[36..40].copy_from_slice(&main_size.1.to_le_bytes());
    let mut hdrl = chunk(b"avih", &avih);
    for s in streams {
        let mut strh = s.kind.to_vec();
        strh.extend(s.handler);
        strh.extend([0u8; 12]); // dwFlags, wPriority, wLanguage, dwInitialFrames
        strh.extend(s.scale.to_le_bytes());
        strh.extend(s.rate.to_le_bytes());
        strh.extend(0u32.to_le_bytes()); // dwStart
        strh.extend(s.length.to_le_bytes());
        strh.extend([0u8; 20]); // buffer size, quality, sample size, rcFrame
        let mut strl = chunk(b"strh", &strh);
        if let Some(f) = &s.format {
            strl.extend(chunk(b"strf", f));
        }
        hdrl.extend(list(b"strl", &strl));
    }
    let mut body = b"AVI ".to_vec();
    if junk_first {
        body.extend(chunk(b"JUNK", &[0u8; 7]));
    }
    body.extend(list(b"hdrl", &hdrl));
    let frames = streams.iter().find(|s| &s.kind == b"vids").map_or(0, |s| s.length);
    let movi: Vec<u8> = (0..frames).flat_map(|_| chunk(b"00dc", &[])).collect();
    body.extend(list(b"movi", &movi));
    chunk(b"RIFF", &body)
}

// MARK: - MXF

/// A KLV packet with a 4-byte BER length (`83 xx xx xx`, the usual MXF form).
pub fn klv(key: &[u8; 16], value: &[u8]) -> Vec<u8> {
    let mut out = key.to_vec();
    let n = value.len() as u32;
    out.extend([0x83, (n >> 16) as u8, (n >> 8) as u8, n as u8]);
    out.extend_from_slice(value);
    out
}

pub fn local(tag: u16, value: &[u8]) -> Vec<u8> {
    let mut out = tag.to_be_bytes().to_vec();
    out.extend((value.len() as u16).to_be_bytes());
    out.extend_from_slice(value);
    out
}

/// A picture coding label from the registry: `06 0E 2B 34 04 01 01 <version> 04 01 02 02 <item…>`.
pub fn coding(version: u8, item: [u8; 4]) -> [u8; 16] {
    [0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, version, 0x04, 0x01, 0x02, 0x02, item[0], item[1], item[2], item[3]]
}

/// An essence container label: `06 0E 2B 34 04 01 01 <version> 0D 01 03 01 02 <mapping> <variant> 00`.
pub fn container(version: u8, mapping: u8, variant: u8) -> [u8; 16] {
    [0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, version, 0x0D, 0x01, 0x03, 0x01, 0x02, mapping, variant, 0x00]
}

/// A descriptor set key: `06 0E 2B 34 02 53 01 01 0D 01 01 01 01 01 <kind> 00` (28 CDCI, 29 RGBA,
/// 27 generic picture, 51 MPEG video, 42 generic sound, 44 multiple).
pub fn set_key(kind: u8) -> [u8; 16] {
    [0x06, 0x0E, 0x2B, 0x34, 0x02, 0x53, 0x01, 0x01, 0x0D, 0x01, 0x01, 0x01, 0x01, 0x01, kind, 0x00]
}

/// A descriptor set: InstanceUID, then the essence container (0x3004) and picture coding (0x3201)
/// tags when given.
pub fn descriptor(kind: u8, essence_container: Option<[u8; 16]>, picture_coding: Option<[u8; 16]>) -> Vec<u8> {
    let mut v = local(0x3C0A, &[kind; 16]);
    v.extend(local(0x3006, &2u32.to_be_bytes())); // LinkedTrackID
    if let Some(ec) = essence_container {
        v.extend(local(0x3004, &ec));
    }
    v.extend(local(0x3203, &1920u32.to_be_bytes())); // StoredWidth
    if let Some(pc) = picture_coding {
        v.extend(local(0x3201, &pc));
    }
    klv(&set_key(kind), &v)
}

fn partition_pack(status: u8, kind: u8, this: u64, footer: u64, header_bytes: u64) -> Vec<u8> {
    let key = [0x06, 0x0E, 0x2B, 0x34, 0x02, 0x05, 0x01, 0x01, 0x0D, 0x01, 0x02, 0x01, 0x01, kind, status, 0x00];
    let mut v = Vec::new();
    v.extend(1u16.to_be_bytes());
    v.extend(3u16.to_be_bytes());
    v.extend(1u32.to_be_bytes()); // KAGSize
    v.extend(this.to_be_bytes());
    v.extend(0u64.to_be_bytes()); // PreviousPartition
    v.extend(footer.to_be_bytes());
    v.extend(header_bytes.to_be_bytes());
    v.extend(0u64.to_be_bytes()); // IndexByteCount
    v.extend(0u32.to_be_bytes()); // IndexSID
    v.extend(0u64.to_be_bytes()); // BodyOffset
    v.extend(1u32.to_be_bytes()); // BodySID
    v.extend([0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, 0x01, 0x0D, 0x01, 0x02, 0x01, 0x01, 0x01, 0x09, 0x00]); // OP1a
    v.extend(0u32.to_be_bytes()); // batch: no essence containers
    v.extend(16u32.to_be_bytes());
    klv(&key, &v)
}

fn primer() -> Vec<u8> {
    let key = [0x06, 0x0E, 0x2B, 0x34, 0x02, 0x05, 0x01, 0x01, 0x0D, 0x01, 0x02, 0x01, 0x01, 0x05, 0x01, 0x00];
    klv(&key, &[0, 0, 0, 0, 0, 0, 0, 18])
}

/// A fill item (KAG alignment) of `n` bytes.
fn fill(n: usize) -> Vec<u8> {
    klv(&[0x06, 0x0E, 0x2B, 0x34, 0x01, 0x01, 0x01, 0x02, 0x03, 0x01, 0x02, 0x10, 0x01, 0x00, 0x00, 0x00], &vec![0u8; n])
}

/// An MXF file: `run_in` bytes, the header partition with `sets` as header metadata (after a primer
/// pack), or, with `in_footer`, an empty header partition and the metadata in a footer partition.
/// Each partition pack is followed by a fill item, and `HeaderByteCount` counts from the primer pack
/// (the layout writers use: the fill aligns the metadata to the KAG and is not counted).
pub fn mxf(run_in: usize, sets: &[Vec<u8>], in_footer: bool) -> Vec<u8> {
    let metadata: Vec<u8> = [primer(), sets.concat()].concat();
    let body = klv(&[0x06, 0x0E, 0x2B, 0x34, 0x01, 0x02, 0x01, 0x01, 0x0D, 0x01, 0x03, 0x01, 0x15, 0x01, 0x05, 0x01], &[0u8; 32]);
    let mut out = vec![0u8; run_in];
    if in_footer {
        let header_len = partition_pack(4, 2, 0, 0, 0).len() + fill(100).len();
        let footer_at = (header_len + body.len()) as u64;
        out.extend(partition_pack(4, 2, 0, footer_at, 0));
        out.extend(fill(100));
        out.extend(body);
        out.extend(partition_pack(4, 4, footer_at, footer_at, metadata.len() as u64));
        out.extend(fill(100));
        out.extend(metadata);
    } else {
        out.extend(partition_pack(4, 2, 0, 0, metadata.len() as u64));
        out.extend(fill(100));
        out.extend(metadata);
        out.extend(body);
    }
    out
}

/// The numbers of a picture descriptor ([`picture_descriptor`]); `None` leaves the tag out.
#[derive(Clone, Copy, Default)]
pub struct Picture {
    pub rate: Option<(i32, i32)>,
    pub container_duration: Option<i64>,
    pub stored: Option<(u32, u32)>,
    pub sampled: Option<(u32, u32)>,
    pub display: Option<(u32, u32)>,
    pub layout: Option<u8>,
}

/// A picture descriptor set (kind `kind`) with a coding label and the numbers of `p` (0.17.0).
pub fn picture_descriptor(kind: u8, picture_coding: [u8; 16], p: &Picture) -> Vec<u8> {
    let mut v = local(0x3C0A, &[kind; 16]);
    if let Some((n, d)) = p.rate {
        v.extend(local(0x3001, &[n.to_be_bytes(), d.to_be_bytes()].concat()));
    }
    if let Some(len) = p.container_duration {
        v.extend(local(0x3002, &len.to_be_bytes()));
    }
    for (pair, (tw, th)) in [(p.stored, (0x3203, 0x3202)), (p.sampled, (0x3205, 0x3204)), (p.display, (0x3209, 0x3208))] {
        if let Some((w, h)) = pair {
            v.extend(local(tw, &w.to_be_bytes()));
            v.extend(local(th, &h.to_be_bytes()));
        }
    }
    if let Some(l) = p.layout {
        v.extend(local(0x320C, &[l]));
    }
    v.extend(local(0x3201, &picture_coding));
    klv(&set_key(kind), &v)
}

/// The picture and sound essence track data definitions.
pub const PICTURE_TRACK: [u8; 16] = [0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, 0x01, 0x01, 0x03, 0x02, 0x02, 0x01, 0x00, 0x00, 0x00];
pub const SOUND_TRACK: [u8; 16] = [0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, 0x01, 0x01, 0x03, 0x02, 0x02, 0x02, 0x00, 0x00, 0x00];

/// A material package and its timeline tracks and sequences (0.17.0): one (data definition, edit
/// rate, length) per track, in order. Instance UIDs are `[0xA0 + n; 16]` (package), `[0xB0 + i; 16]`
/// (tracks), `[0xC0 + i; 16]` (sequences); the sets come sequences first, the package last, so every
/// reference points at a set written before or after it alike.
pub fn material_package(tracks: &[([u8; 16], (i32, i32), i64)]) -> Vec<Vec<u8>> {
    let mut sets = Vec::new();
    let mut batch = (tracks.len() as u32).to_be_bytes().to_vec();
    batch.extend(16u32.to_be_bytes());
    for (i, (def, (n, d), len)) in tracks.iter().enumerate() {
        let (track_uid, seq_uid) = ([0xB0 + i as u8; 16], [0xC0 + i as u8; 16]);
        let mut seq = local(0x3C0A, &seq_uid);
        seq.extend(local(0x0201, def));
        seq.extend(local(0x0202, &len.to_be_bytes()));
        sets.push(klv(&set_key(0x0F), &seq));
        let mut track = local(0x3C0A, &track_uid);
        track.extend(local(0x4801, &(i as u32 + 1).to_be_bytes()));
        track.extend(local(0x4B01, &[n.to_be_bytes(), d.to_be_bytes()].concat()));
        track.extend(local(0x4803, &seq_uid));
        sets.push(klv(&set_key(0x3B), &track));
        batch.extend(track_uid);
    }
    let mut package = local(0x3C0A, &[0xA0; 16]);
    package.extend(local(0x4403, &batch));
    sets.push(klv(&set_key(0x36), &package));
    sets
}

/// The start of a VC-3 coded frame: the header prefix, then the compression ID at 0x28 (0.17.0).
pub fn vc3_frame(prefix5: u8, cid: u32) -> Vec<u8> {
    let mut f = vec![0x00, 0x00, 0x02, 0x80, prefix5];
    f.resize(0x28, 0);
    f.extend(cid.to_be_bytes());
    f.resize(0x80, 0);
    f
}
