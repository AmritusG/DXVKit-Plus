//! Writers for the headers `container_codec` reads: Matroska / WebM (EBML), AVI (RIFF) and MXF (KLV),
//! from the same specifications (RFC 8794 / RFC 9559, Microsoft's AVI RIFF reference, SMPTE ST 377-1
//! and the SMPTE registry). Headers only: no frame data, so every file is a few hundred bytes. CC0.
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
}

/// A Matroska file: EBML header, Void, then a Segment laid out as `layout` says.
pub fn mkv(doctype: &str, list: &[Track<'_>], layout: Layout) -> Vec<u8> {
    let info = el(0x1549_A966, &uint(0x2AD7B1, 1_000_000)); // TimestampScale
    let cluster = el(0x1F43_B675, &uint(0xE7, 0)); // Timestamp
    let tracks = tracks(list);
    let segment_body = match layout {
        Layout::TracksFirst | Layout::UnknownSegmentSize => [info, tracks, cluster].concat(),
        Layout::TracksAfterCluster => {
            // SeekHead with one Seek (SeekID = Tracks, SeekPosition as 8 bytes); its size is fixed.
            let seek_len = el(0x114D_9B74, &el(0x4DBB, &[el(0x53AB, &[0x16, 0x54, 0xAE, 0x6B]), uint(0x53AC, 0)].concat())).len();
            let position = (seek_len + info.len() + cluster.len()) as u64;
            let seekhead = el(0x114D_9B74, &el(0x4DBB, &[el(0x53AB, &[0x16, 0x54, 0xAE, 0x6B]), uint(0x53AC, position)].concat()));
            [seekhead, info, cluster, tracks].concat()
        }
    };
    let segment = if layout == Layout::UnknownSegmentSize { el_unknown(0x1853_8067, &segment_body) } else { el(0x1853_8067, &segment_body) };
    [ebml_header(doctype), el(0xEC, &[0; 3]), segment].concat()
}

/// A `BITMAPINFOHEADER` (40 bytes) with `biCompression` = `fourcc`.
pub fn bitmapinfoheader(fourcc: [u8; 4]) -> Vec<u8> {
    let mut b = Vec::with_capacity(40);
    b.extend(40u32.to_le_bytes());
    b.extend(64i32.to_le_bytes());
    b.extend(36i32.to_le_bytes());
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
}

pub fn vids(fourcc: [u8; 4]) -> Stream {
    Stream { kind: *b"vids", handler: fourcc, format: Some(bitmapinfoheader(fourcc)) }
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
    Stream { kind: *b"auds", handler: [0; 4], format: Some(wf) }
}

/// An AVI file: optional odd-sized JUNK before `hdrl`, `avih`, one `strl` per stream, an empty `movi`.
pub fn avi(streams: &[Stream], junk_first: bool) -> Vec<u8> {
    let mut hdrl = chunk(b"avih", &[0u8; 56]);
    for s in streams {
        let mut strh = s.kind.to_vec();
        strh.extend(s.handler);
        strh.extend([0u8; 48]);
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
    body.extend(list(b"movi", &[]));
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
