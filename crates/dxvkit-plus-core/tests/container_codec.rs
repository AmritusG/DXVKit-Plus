//! `container_codec`: the video codec of Matroska / WebM, AVI and MXF files from their headers.
//! Files are written by the test (`tests/support/headers.rs`, headers only). Each container is
//! tried with the codecs VJ libraries carry in it, its layout variants, and the cases that must
//! name nothing: an identifier without a name, no video track, a damaged or foreign file.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, clippy::arithmetic_side_effects)]

use dxvkit_plus_core::container::MemSource;
use dxvkit_plus_core::container_codec::{
    CodecTag, ContainerCodec, ContainerKind, container_video_codec, container_video_codec_in, matroska_codec_name, mxf_codec_name, vfw_codec_name,
};
use std::sync::Arc;

#[path = "../../../tests/support/headers.rs"]
mod headers;
#[path = "../../../tests/support/qt_movie.rs"]
mod qt_movie;
use headers::{Layout, Track, auds, avi, coding, container, descriptor, mkv, mxf, video, vids};

fn probe(bytes: &[u8]) -> Option<ContainerCodec> {
    container_video_codec_in(&MemSource(Arc::from(bytes)))
}

fn name(bytes: &[u8]) -> Option<&'static str> {
    probe(bytes).and_then(|c| c.name())
}

// MARK: - Matroska / WebM

#[test]
fn matroska_names_every_codec_id_vjs_meet() {
    let bih = |cc: &[u8; 4]| headers::bitmapinfoheader(*cc);
    let (hap1, hapy, hapm, mjpg, dxd3, avdh, h264) = (bih(b"Hap1"), bih(b"HapY"), bih(b"HapM"), bih(b"MJPG"), bih(b"DXD3"), bih(b"AVdh"), bih(b"H264"));
    let qt_apcn = [&36u32.to_be_bytes()[..], b"apcn", &[0u8; 28]].concat();
    let cases: Vec<(&str, Track<'_>, &str)> = vec![
        ("matroska", video("V_MPEG4/ISO/AVC"), "H.264"),
        ("matroska", video("V_MPEGH/ISO/HEVC"), "HEVC"),
        ("webm", video("V_VP8"), "VP8"),
        ("webm", video("V_VP9"), "VP9"),
        ("webm", video("V_AV1"), "AV1"),
        ("matroska", video("V_MJPEG"), "Motion JPEG"),
        ("matroska", video("V_MPEG2"), "MPEG-2"),
        ("matroska", video("V_MPEG4/ISO/ASP"), "MPEG-4"),
        ("matroska", video("V_FFV1"), "FFV1"),
        ("matroska", Track { kind: 1, codec: "V_PRORES", private: b"apch" }, "ProRes 422 HQ"),
        ("matroska", Track { kind: 1, codec: "V_PRORES", private: b"ap4x" }, "ProRes 4444 XQ"),
        ("matroska", video("V_PRORES"), "ProRes"),
        ("matroska", Track { kind: 1, codec: "V_QUICKTIME", private: &qt_apcn }, "ProRes 422"),
        ("matroska", Track { kind: 1, codec: "V_MS/VFW/FOURCC", private: &hap1 }, "HAP"),
        ("matroska", Track { kind: 1, codec: "V_MS/VFW/FOURCC", private: &hapy }, "HAP Q"),
        ("matroska", Track { kind: 1, codec: "V_MS/VFW/FOURCC", private: &hapm }, "HAP Q Alpha"),
        ("matroska", Track { kind: 1, codec: "V_MS/VFW/FOURCC", private: &mjpg }, "Motion JPEG"),
        ("matroska", Track { kind: 1, codec: "V_MS/VFW/FOURCC", private: &dxd3 }, "DXV3"),
        ("matroska", Track { kind: 1, codec: "V_MS/VFW/FOURCC", private: &avdh }, "DNxHR"),
        ("matroska", Track { kind: 1, codec: "V_MS/VFW/FOURCC", private: &h264 }, "H.264"),
    ];
    for (doctype, track, want) in cases {
        let codec = track.codec.to_string();
        for layout in [Layout::TracksFirst, Layout::TracksAfterCluster, Layout::UnknownSegmentSize] {
            let file = mkv(doctype, &[Track { kind: track.kind, codec: track.codec, private: track.private }], layout);
            let got = probe(&file).unwrap_or_else(|| panic!("{codec}: nothing read"));
            assert_eq!(got.container, ContainerKind::Matroska);
            assert_eq!(got.name(), Some(want), "{codec} ({doctype})");
        }
    }
}

#[test]
fn matroska_takes_the_first_video_track_after_audio_and_subtitles() {
    let file = mkv(
        "matroska",
        &[Track { kind: 2, codec: "A_OPUS", private: &[] }, Track { kind: 17, codec: "S_TEXT/UTF8", private: &[] }, video("V_VP9"), video("V_MPEG4/ISO/AVC")],
        Layout::TracksFirst,
    );
    assert_eq!(probe(&file), Some(ContainerCodec { container: ContainerKind::Matroska, tag: CodecTag::Matroska { id: "V_VP9".into(), fourcc: None } }));
}

#[test]
fn matroska_names_nothing_it_does_not_know() {
    // An unknown CodecID: the tag is read, no name is guessed.
    let file = mkv("matroska", &[video("V_SOMETHING/NEW")], Layout::TracksFirst);
    let got = probe(&file).unwrap();
    assert_eq!(got.tag, CodecTag::Matroska { id: "V_SOMETHING/NEW".into(), fourcc: None });
    assert_eq!(got.name(), None);
    // A VfW FourCC without a name, a QuickTime FourCC without one, a VfW track without its header.
    let zz = headers::bitmapinfoheader(*b"ZZZZ");
    assert_eq!(name(&mkv("matroska", &[Track { kind: 1, codec: "V_MS/VFW/FOURCC", private: &zz }], Layout::TracksFirst)), None);
    assert_eq!(name(&mkv("matroska", &[Track { kind: 1, codec: "V_MS/VFW/FOURCC", private: &[] }], Layout::TracksFirst)), None);
    let qt = [&36u32.to_be_bytes()[..], b"zzzz"].concat();
    assert_eq!(name(&mkv("matroska", &[Track { kind: 1, codec: "V_QUICKTIME", private: &qt }], Layout::TracksFirst)), None);
    // No video track; a DocType that is not Matroska's; a file cut inside Tracks.
    assert_eq!(probe(&mkv("webm", &[Track { kind: 2, codec: "A_VORBIS", private: &[] }], Layout::TracksFirst)), None);
    assert_eq!(probe(&mkv("notmatroska", &[video("V_VP9")], Layout::TracksFirst)), None);
    let whole = mkv("webm", &[video("V_VP9")], Layout::TracksFirst);
    let tracks_at = whole.windows(4).position(|w| w == [0x16, 0x54, 0xAE, 0x6B]).unwrap();
    assert_eq!(probe(&whole[..tracks_at + 12]), None);
}

// MARK: - AVI

#[test]
fn avi_names_every_fourcc_vjs_meet() {
    let cases: [(&[u8; 4], &str); 18] = [
        (b"H264", "H.264"),
        (b"avc1", "H.264"),
        (b"x264", "H.264"),
        (b"HEVC", "HEVC"),
        (b"MJPG", "Motion JPEG"),
        (b"XVID", "MPEG-4"),
        (b"DIVX", "MPEG-4"),
        (b"VP80", "VP8"),
        (b"VP90", "VP9"),
        (b"AV01", "AV1"),
        (b"Hap1", "HAP"),
        (b"Hap5", "HAP Alpha"),
        (b"HapY", "HAP Q"),
        (b"DXD3", "DXV3"),
        (b"AVdn", "DNxHD"),
        (b"apch", "ProRes 422 HQ"),
        (b"dvsd", "DV"),
        (b"cvid", "Cinepak"),
    ];
    for (cc, want) in cases {
        for junk in [false, true] {
            let file = avi(&[vids(*cc)], junk);
            let got = probe(&file).unwrap_or_else(|| panic!("{}: nothing read", String::from_utf8_lossy(cc)));
            assert_eq!(got, ContainerCodec { container: ContainerKind::Avi, tag: CodecTag::FourCc(*cc) });
            assert_eq!(got.name(), Some(want), "{}", String::from_utf8_lossy(cc));
        }
    }
    // BI_RGB: uncompressed.
    assert_eq!(name(&avi(&[vids([0; 4])], false)), Some("Uncompressed"));
}

#[test]
fn avi_takes_the_video_stream_and_its_format_chunk() {
    // Audio first; the video stream's strf names the codec, not the strh handler.
    let mut v = vids(*b"MJPG");
    v.handler = *b"mjpg";
    v.format = Some(headers::bitmapinfoheader(*b"H264"));
    assert_eq!(probe(&avi(&[auds(), v], false)).unwrap().tag, CodecTag::FourCc(*b"H264"));
    // No strf: the handler.
    let mut v = vids(*b"XVID");
    v.format = None;
    assert_eq!(name(&avi(&[v], false)), Some("MPEG-4"));
}

#[test]
fn avi_names_nothing_it_does_not_know() {
    let got = probe(&avi(&[vids(*b"ZZZZ")], false)).unwrap();
    assert_eq!(got.tag, CodecTag::FourCc(*b"ZZZZ"));
    assert_eq!(got.name(), None);
    assert_eq!(probe(&avi(&[auds()], false)), None);
    let whole = avi(&[vids(*b"H264")], false);
    assert_eq!(probe(&whole[..40]), None);
}

// MARK: - MXF

#[test]
fn mxf_names_every_picture_coding_vjs_meet() {
    let cases: [([u8; 16], &str); 14] = [
        (coding(0x0A, [0x01, 0x32, 0x21, 0x01]), "H.264"),  // AVC High 10 Intra RP2027 Class 50
        (coding(0x0D, [0x01, 0x31, 0x40, 0x01]), "H.264"),  // AVC High Profile
        (coding(0x0D, [0x01, 0x41, 0x10, 0x00]), "HEVC"),   // HEVC Main
        (coding(0x03, [0x01, 0x04, 0x03, 0x00]), "MPEG-2"), // MPEG-2 422P-HL Long GOP
        (coding(0x01, [0x01, 0x02, 0x01, 0x01]), "MPEG-2"), // D-10 50 Mbps
        (coding(0x0D, [0x03, 0x06, 0x01, 0x00]), "ProRes 422 Proxy"),
        (coding(0x0D, [0x03, 0x06, 0x04, 0x00]), "ProRes 422 HQ"),
        (coding(0x0D, [0x03, 0x06, 0x06, 0x00]), "ProRes 4444 XQ"),
        (coding(0x0A, [0x71, 0x01, 0x00, 0x00]), "DNxHD"), // VC-3 ID 1235
        (coding(0x0D, [0x71, 0x24, 0x00, 0x00]), "DNxHR"), // VC-3 ID 1270
        (coding(0x0D, [0x71, 0x28, 0x00, 0x00]), "DNxHR"), // VC-3 ID 1274
        (coding(0x07, [0x03, 0x01, 0x01, 0x03]), "JPEG 2000"),
        (coding(0x01, [0x02, 0x02, 0x02, 0x00]), "DV"),
        ([0x06, 0x0E, 0x2B, 0x34, 0x04, 0x01, 0x01, 0x0A, 0x04, 0x01, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01], "Uncompressed"),
    ];
    for (ul, want) in cases {
        for kind in [0x28, 0x29, 0x51] {
            for (run_in, footer) in [(0, false), (1000, false), (0, true)] {
                let sound = descriptor(0x42, Some(container(0x01, 0x06, 0x01)), None);
                let file = mxf(run_in, &[sound, descriptor(kind, Some(container(0x0A, 0x11, 0x01)), Some(ul))], footer);
                let got = probe(&file).unwrap_or_else(|| panic!("{want}: nothing read"));
                assert_eq!(got, ContainerCodec { container: ContainerKind::Mxf, tag: CodecTag::Mxf(ul) });
                assert_eq!(got.name(), Some(want), "{ul:02x?}");
            }
        }
    }
}

#[test]
fn mxf_without_a_coding_label_names_its_essence_container() {
    let h264 = descriptor(0x28, Some(container(0x0A, 0x10, 0x60)), None);
    assert_eq!(name(&mxf(0, &[h264], false)), Some("H.264"));
    let prores = descriptor(0x28, Some(container(0x0D, 0x1C, 0x01)), None);
    assert_eq!(name(&mxf(0, &[prores], false)), Some("ProRes"));
    // An MPEG elementary stream names no codec by itself.
    let es = descriptor(0x51, Some(container(0x02, 0x04, 0x60)), None);
    let got = probe(&mxf(0, &[es], false)).unwrap();
    assert_eq!(got.name(), None);
}

#[test]
fn mxf_names_nothing_it_does_not_know() {
    let unknown = coding(0x0D, [0x7E, 0x01, 0x00, 0x00]);
    let got = probe(&mxf(0, &[descriptor(0x28, None, Some(unknown))], false)).unwrap();
    assert_eq!(got.tag, CodecTag::Mxf(unknown));
    assert_eq!(got.name(), None);
    // Sound only; no descriptors; a run-in past 64 KiB; the file cut inside the metadata.
    assert_eq!(probe(&mxf(0, &[descriptor(0x42, Some(container(0x01, 0x06, 0x01)), None)], false)), None);
    assert_eq!(probe(&mxf(0, &[], false)), None);
    let ul = coding(0x0D, [0x01, 0x41, 0x10, 0x00]);
    assert_eq!(probe(&mxf(70_000, &[descriptor(0x28, None, Some(ul))], false)), None);
    let whole = mxf(0, &[descriptor(0x28, None, Some(ul))], false);
    assert_eq!(probe(&whole[..whole.len() - 60]), None);
}

// MARK: - Names and the rest

#[test]
fn names_match_the_mp4_names_where_one_exists() {
    assert_eq!(matroska_codec_name("V_MPEG4/ISO/AVC", None), dxvkit_plus_core::names::codec_name(b"avc1"));
    assert_eq!(matroska_codec_name("V_MPEGH/ISO/HEVC", None), dxvkit_plus_core::names::codec_name(b"hvc1"));
    assert_eq!(matroska_codec_name("V_AV1", None), dxvkit_plus_core::names::codec_name(b"av01"));
    assert_eq!(matroska_codec_name("V_VP9", None), dxvkit_plus_core::names::codec_name(b"vp09"));
    assert_eq!(vfw_codec_name(*b"Hap1"), dxvkit_plus_core::names::codec_name(b"Hap1"));
    assert_eq!(mxf_codec_name(&coding(0x0D, [0x03, 0x06, 0x05, 0x00])), dxvkit_plus_core::names::codec_name(b"ap4h"));
    // Not a SMPTE label at all.
    assert_eq!(mxf_codec_name(&[0; 16]), None);
}

#[test]
fn other_files_are_not_these_containers() {
    let mov = qt_movie::video_movie(b"avc1", 16, 16, &[vec![0u8; 8]]);
    assert_eq!(probe(&mov), None);
    assert_eq!(probe(&[]), None);
    assert_eq!(probe(b"RIFF\x04\x00\x00\x00WAVE"), None);
    assert_eq!(probe(&[0x1A, 0x45, 0xDF, 0xA3]), None);
    assert_eq!(container_video_codec(std::path::Path::new("/nonexistent/a.mkv")), None);
}

#[test]
fn a_file_on_disk_reads_like_memory() {
    let dir = std::env::temp_dir().join(format!("dxvkit-plus-container-codec-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("clip.bin"); // the content decides, not the name
    std::fs::write(&path, mkv("webm", &[video("V_AV1")], Layout::TracksAfterCluster)).unwrap();
    assert_eq!(container_video_codec(&path).and_then(|c| c.name()), Some("AV1"));
    std::fs::remove_dir_all(&dir).unwrap();
}
