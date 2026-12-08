//! `container_video` (0.17.0): the length, frame rate and picture size Matroska / WebM, AVI and MXF
//! headers state, and nothing they do not. Files are written by the test (`tests/support/headers.rs`,
//! headers only). Also the DNx names of QuickTime tracks (`names::vc3_name`, `track_codec_label`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, clippy::arithmetic_side_effects, clippy::float_cmp)]

use dxvkit_plus_core::container::{MemSource, Movie};
use dxvkit_plus_core::container_codec::{CodecTag, ContainerKind, ContainerVideo, container_video, container_video_in};
use dxvkit_plus_core::names::{codec_label, codec_name, track_codec_label, vc3_name};
use std::sync::Arc;

#[path = "../../../tests/support/headers.rs"]
mod headers;
#[path = "../../../tests/support/qt_movie.rs"]
mod qt_movie;
use headers::{Layout, Picture, Stream, avi_sized, coding, info, material_package, mkv_raw, mxf, picture_descriptor, video_element, video_entry, vids};

fn facts(bytes: &[u8]) -> Option<ContainerVideo> {
    container_video_in(&MemSource(Arc::from(bytes)))
}

fn close(a: Option<f64>, b: f64) -> bool {
    a.is_some_and(|a| (a - b).abs() < 1e-6)
}

const LAYOUTS: [Layout; 4] = [Layout::TracksFirst, Layout::TracksAfterCluster, Layout::UnknownSegmentSize, Layout::AllAfterCluster];

// MARK: - Matroska / WebM

#[test]
fn matroska_states_length_rate_and_size_in_every_layout() {
    let video = video_element(Some(1920), Some(1080), [0; 4], None);
    // NTSC: DefaultDuration 33,366,667 ns; the Segment's Duration in milliseconds (the default scale).
    for float32 in [false, true] {
        for layout in LAYOUTS {
            let file = mkv_raw("matroska", info(Some(1_000_000), Some(2502.0), float32), video_entry("V_MPEG4/ISO/AVC", Some(33_366_667), &video), layout);
            let v = facts(&file).unwrap_or_else(|| panic!("{float32} {:?}: nothing read", layout as u8));
            assert_eq!(v.container, ContainerKind::Matroska);
            assert_eq!(v.tag, Some(CodecTag::Matroska { id: "V_MPEG4/ISO/AVC".into(), fourcc: None }));
            assert_eq!(v.codec_name(), Some("H.264"));
            assert!(close(v.duration, 2.502), "{:?}", v.duration);
            assert!(close(v.frame_rate, 1e9 / 33_366_667.0), "{:?}", v.frame_rate);
            assert_eq!(v.size, Some((1920, 1080)));
        }
    }
    // Another TimestampScale (µs ticks), and none at all (the default, ms).
    let entry = video_entry("V_VP9", Some(40_000_000), &video);
    assert!(close(facts(&mkv_raw("webm", info(Some(1000), Some(1_700_000.0), false), entry.clone(), Layout::TracksFirst)).unwrap().duration, 1.7));
    assert!(close(facts(&mkv_raw("webm", info(None, Some(1700.0), false), entry, Layout::TracksFirst)).unwrap().duration, 1.7));
}

#[test]
fn matroska_size_is_the_cropped_picture_turned_by_a_quarter_roll() {
    let size = |crop: [u64; 4], roll: Option<f64>| {
        facts(&mkv_raw(
            "matroska",
            info(None, Some(1000.0), false),
            video_entry("V_VP9", None, &video_element(Some(1920), Some(1088), crop, roll)),
            Layout::TracksFirst,
        ))
        .unwrap()
        .size
    };
    assert_eq!(size([0, 8, 0, 0], None), Some((1920, 1080)));
    assert_eq!(size([4, 4, 10, 10], None), Some((1900, 1080)));
    assert_eq!(size([0, 8, 0, 0], Some(90.0)), Some((1080, 1920)));
    assert_eq!(size([0, 8, 0, 0], Some(-90.0)), Some((1080, 1920)));
    assert_eq!(size([0, 8, 0, 0], Some(180.0)), Some((1920, 1080)));
    assert_eq!(size([0, 8, 0, 0], Some(0.0)), Some((1920, 1080)));
}

#[test]
fn matroska_leaves_unsaid_what_it_does_not_state() {
    let video = video_element(Some(640), Some(360), [0; 4], None);
    let file = |info_el: Vec<u8>, entry: Vec<u8>| facts(&mkv_raw("webm", info_el, entry, Layout::TracksFirst)).unwrap();
    // A live WebM: no Duration, no DefaultDuration. The codec and size are still read.
    let live = file(info(Some(1_000_000), None, false), video_entry("V_VP8", None, &video));
    assert_eq!((live.duration, live.frame_rate, live.size, live.codec_name()), (None, None, Some((640, 360)), Some("VP8")));
    // Impossible values: a zero or negative Duration, a TimestampScale of 0, a DefaultDuration of 0.
    assert_eq!(file(info(Some(1_000_000), Some(0.0), false), video_entry("V_VP8", Some(0), &video)).duration, None);
    assert_eq!(file(info(Some(1_000_000), Some(-5.0), false), video_entry("V_VP8", None, &video)).duration, None);
    assert_eq!(file(info(Some(0), Some(1000.0), false), video_entry("V_VP8", None, &video)).duration, None);
    assert_eq!(file(info(None, None, false), video_entry("V_VP8", Some(0), &video)).frame_rate, None);
    // No PixelHeight; no Video element; crops larger than the picture.
    let entry = |v: Vec<u8>| video_entry("V_VP8", None, &v);
    assert_eq!(file(info(None, None, false), entry(video_element(Some(640), None, [0; 4], None))).size, None);
    assert_eq!(file(info(None, None, false), video_entry("V_VP8", None, &[])).size, None);
    assert_eq!(file(info(None, None, false), entry(video_element(Some(640), Some(360), [200, 200, 0, 0], None))).size, None);
    // No Info at all (and none through the SeekHead).
    let no_info = mkv_raw("webm", Vec::new(), video_entry("V_VP8", Some(40_000_000), &video), Layout::TracksFirst);
    let v = facts(&no_info).unwrap();
    assert_eq!(v.duration, None);
    assert!(close(v.frame_rate, 25.0));
}

// MARK: - AVI

fn video_stream(fourcc: [u8; 4], scale: u32, rate: u32, length: u32, size: Option<(i32, i32)>) -> Stream {
    let mut s = vids(fourcc);
    (s.scale, s.rate, s.length) = (scale, rate, length);
    s.format = size.map(|(w, h)| headers::bitmapinfoheader_sized(fourcc, w, h));
    s
}

#[test]
fn avi_states_length_rate_and_size() {
    // 29.97: 45 frames of 1001 / 30000 s.
    let v = facts(&avi_sized(&[headers::auds(), video_stream(*b"H264", 1001, 30000, 45, Some((1920, 1080)))], true, (1920, 1080))).unwrap();
    assert_eq!(v.container, ContainerKind::Avi);
    assert_eq!(v.codec_name(), Some("H.264"));
    assert!(close(v.duration, 1.5015), "{:?}", v.duration);
    assert!(close(v.frame_rate, 30000.0 / 1001.0));
    assert_eq!(v.size, Some((1920, 1080)));
    // A top-down DIB (negative biHeight); no strf: the main header's size.
    assert_eq!(facts(&avi_sized(&[video_stream(*b"MJPG", 1, 60, 120, Some((800, -600)))], false, (0, 0))).unwrap().size, Some((800, 600)));
    let mut no_format = video_stream(*b"XVID", 1, 25, 10, None);
    no_format.format = None;
    let v = facts(&avi_sized(&[no_format], false, (720, 576))).unwrap();
    assert_eq!((v.size, v.codec_name()), (Some((720, 576)), Some("MPEG-4")));
    assert!(close(v.duration, 0.4));
}

#[test]
fn avi_leaves_unsaid_what_it_does_not_state() {
    let v = |s: Stream, main: (u32, u32)| facts(&avi_sized(&[s], false, main)).unwrap();
    // No scale or rate: neither rate nor length; no length: no length; no size anywhere.
    let none = v(video_stream(*b"MJPG", 0, 0, 25, None), (0, 0));
    assert_eq!((none.duration, none.frame_rate, none.size), (None, None, None));
    let unlength = v(video_stream(*b"MJPG", 1, 25, 0, Some((64, 36))), (0, 0));
    assert_eq!(unlength.duration, None);
    assert!(close(unlength.frame_rate, 25.0));
    // A length whose frames (each a chunk of at least 8 bytes) cannot fit in the file: a streamed
    // writer's placeholder. The same stream with that many frames present is read.
    let mut file = avi_sized(&[video_stream(*b"MJPG", 1, 25, 10, Some((64, 36)))], false, (0, 0));
    assert!(close(facts(&file).unwrap().duration, 0.4));
    let at = file.windows(4).position(|w| w == b"strh").unwrap() + 8 + 32;
    file[at..at + 4].copy_from_slice(&0x4000_0000u32.to_le_bytes());
    assert_eq!(facts(&file).unwrap().duration, None);
}

// MARK: - MXF

const DNXHD_1237: [u8; 4] = [0x71, 0x03, 0x00, 0x00];

fn mxf_file(run_in: usize, sets: &[Vec<u8>], in_footer: bool) -> ContainerVideo {
    facts(&mxf(run_in, sets, in_footer)).unwrap()
}

#[test]
fn mxf_states_length_rate_and_size_from_the_descriptor_and_the_picture_track() {
    let picture = Picture { rate: Some((30000, 1001)), stored: Some((1920, 1080)), display: Some((1920, 1080)), layout: Some(0), ..Picture::default() };
    // A sound track first: the length is the picture track's (45 edit units at 29.97).
    let package = material_package(&[(headers::SOUND_TRACK, (48000, 1), 72072), (headers::PICTURE_TRACK, (30000, 1001), 45)]);
    for (run_in, in_footer) in [(0, false), (1000, false), (0, true)] {
        let sets = [vec![picture_descriptor(0x28, coding(0x0A, DNXHD_1237), &picture)], package.clone()].concat();
        let v = mxf_file(run_in, &sets, in_footer);
        assert_eq!(v.container, ContainerKind::Mxf);
        assert_eq!(v.codec_name(), Some("DNxHD"));
        assert!(close(v.duration, 1.5015), "{run_in} {in_footer}: {:?}", v.duration);
        assert!(close(v.frame_rate, 30000.0 / 1001.0));
        assert_eq!(v.size, Some((1920, 1080)));
    }
    // Without a package: the descriptor's container duration at its sample rate.
    let only_descriptor = Picture { container_duration: Some(50), rate: Some((25, 1)), ..picture };
    assert!(close(mxf_file(0, &[picture_descriptor(0x28, coding(0x0A, DNXHD_1237), &only_descriptor)], false).duration, 2.0));
    // Both: the package's picture track (the playable length) wins.
    let both =
        [vec![picture_descriptor(0x28, coding(0x0A, DNXHD_1237), &only_descriptor)], material_package(&[(headers::PICTURE_TRACK, (25, 1), 75)])].concat();
    assert!(close(mxf_file(0, &both, false).duration, 3.0));
    // No sample rate on the descriptor: the picture track's edit rate.
    let no_rate = Picture { rate: None, ..picture };
    let sets = [vec![picture_descriptor(0x28, coding(0x0A, DNXHD_1237), &no_rate)], material_package(&[(headers::PICTURE_TRACK, (50, 1), 100)])].concat();
    let v = mxf_file(0, &sets, false);
    assert!(close(v.frame_rate, 50.0));
    assert!(close(v.duration, 2.0));
}

#[test]
fn mxf_size_is_the_displayed_picture_and_separate_fields_count_twice() {
    let size = |p: Picture| mxf_file(0, &[picture_descriptor(0x51, coding(0x01, [0x01, 0x04, 0x03, 0x00]), &p)], false).size;
    // MPEG-2 1080i (FFmpeg's): stored 1920 × 544, displayed 1920 × 540 per field.
    assert_eq!(
        size(Picture { stored: Some((1920, 544)), sampled: Some((1920, 540)), display: Some((1920, 540)), layout: Some(1), ..Picture::default() }),
        Some((1920, 1080))
    );
    assert_eq!(size(Picture { stored: Some((1920, 1088)), display: Some((1920, 1080)), layout: Some(0), ..Picture::default() }), Some((1920, 1080)));
    // Display, else sampled, else stored.
    assert_eq!(size(Picture { stored: Some((1920, 1088)), sampled: Some((1920, 1080)), ..Picture::default() }), Some((1920, 1080)));
    assert_eq!(size(Picture { stored: Some((720, 576)), ..Picture::default() }), Some((720, 576)));
    // Mixed fields and a single field: the heights are the frame's.
    assert_eq!(size(Picture { stored: Some((720, 576)), layout: Some(3), ..Picture::default() }), Some((720, 576)));
    assert_eq!(size(Picture { stored: Some((720, 288)), layout: Some(2), ..Picture::default() }), Some((720, 288)));
}

#[test]
fn mxf_leaves_unsaid_what_it_does_not_state() {
    // No numbers at all: the codec alone.
    let bare = mxf_file(0, &[picture_descriptor(0x28, coding(0x0A, DNXHD_1237), &Picture::default())], false);
    assert_eq!((bare.duration, bare.frame_rate, bare.size, bare.codec_name()), (None, None, None, Some("DNxHD")));
    // An unknown length (-1), a zero rate, a zero width.
    let p = Picture { rate: Some((0, 1)), container_duration: Some(-1), stored: Some((0, 1080)), ..Picture::default() };
    let sets = [vec![picture_descriptor(0x28, coding(0x0A, DNXHD_1237), &p)], material_package(&[(headers::PICTURE_TRACK, (25, 1), -1)])].concat();
    let v = mxf_file(0, &sets, false);
    assert_eq!((v.duration, v.frame_rate, v.size), (None, Some(25.0), None));
    // Only a sound track in the package: no length from it.
    let sound_only =
        [vec![picture_descriptor(0x28, coding(0x0A, DNXHD_1237), &Picture::default())], material_package(&[(headers::SOUND_TRACK, (48000, 1), 48000)])]
            .concat();
    assert_eq!(mxf_file(0, &sound_only, false).duration, None);
    // No picture descriptor: not a video file.
    assert_eq!(facts(&mxf(0, &material_package(&[(headers::PICTURE_TRACK, (25, 1), 10)]), false)), None);
}

// MARK: - The codec API is unchanged

#[test]
fn container_video_codec_is_container_video_s_codec() {
    let video = video_element(Some(64), Some(36), [0; 4], None);
    let file = mkv_raw("webm", info(None, Some(1000.0), false), video_entry("V_VP9", None, &video), Layout::TracksFirst);
    let v = facts(&file).unwrap();
    let codec = dxvkit_plus_core::container_codec::container_video_codec_in(&MemSource(Arc::from(file.as_slice()))).unwrap();
    assert_eq!(Some(codec), v.codec());
    let dir = std::env::temp_dir().join(format!("dxvkit-plus-container-video-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("clip.webm");
    std::fs::write(&path, &file).unwrap();
    assert_eq!(container_video(&path), Some(v));
    std::fs::remove_dir_all(&dir).unwrap();
}

// MARK: - DNxHD / DNxHR in QuickTime

#[test]
fn vc3_frames_name_dnxhd_or_dnxhr_by_their_compression_id() {
    for cid in [1235, 1237, 1238, 1241, 1242, 1243, 1244, 1250, 1251, 1252, 1253, 1256, 1258, 1259, 1260] {
        assert_eq!(vc3_name(&headers::vc3_frame(0x01, cid)), Some("DNxHD"), "{cid}");
    }
    for cid in 1270..=1274 {
        assert_eq!(vc3_name(&headers::vc3_frame(0x03, cid)), Some("DNxHR"), "{cid}");
    }
    // An ID outside the registry, a frame without the prefix, a cut header.
    assert_eq!(vc3_name(&headers::vc3_frame(0x01, 1300)), None);
    let mut no_prefix = headers::vc3_frame(0x01, 1237);
    no_prefix[3] = 0x81;
    assert_eq!(vc3_name(&no_prefix), None);
    assert_eq!(vc3_name(&headers::vc3_frame(0x01, 1237)[..0x2A]), None);
}

#[test]
fn dnx_tracks_are_named_by_their_first_frame_else_their_fourcc() {
    let label = |fourcc: &[u8; 4], frame: Vec<u8>| {
        let file = qt_movie::video_movie(fourcc, 1920, 1080, &[frame]);
        let movie = Movie::from_source(Arc::new(MemSource(Arc::from(file.as_slice())))).unwrap();
        track_codec_label(&movie, &movie.tracks[0])
    };
    // A writer that files DNxHR under AVdn, and the other way round: the frame decides.
    assert_eq!(label(b"AVdn", headers::vc3_frame(0x03, 1272)), "DNxHR");
    assert_eq!(label(b"AVdh", headers::vc3_frame(0x01, 1237)), "DNxHD");
    assert_eq!(label(b"AVdn", headers::vc3_frame(0x01, 1237)), "DNxHD");
    // A frame too short to state an ID, or not VC-3: the FourCC's name.
    assert_eq!(label(b"AVdn", vec![0; 16]), "DNxHD");
    assert_eq!(label(b"AVdh", vec![0xFF; 64]), "DNxHR");
    // Other FourCCs are not read further.
    assert_eq!(label(b"avc1", headers::vc3_frame(0x03, 1272)), "H.264");
    assert_eq!(label(b"zzzz", vec![0; 64]), "zzzz");
}

#[test]
fn quicktime_fourccs_users_meet_have_names() {
    // Each checked against ffprobe on a stream filed under the FourCC (docs/data, 0.17.0).
    let cases: [(&[u8; 4], &str); 22] = [
        (b"AVdn", "DNxHD"),
        (b"AVdh", "DNxHR"),
        (b"png ", "PNG"),
        (b"CFHD", "CineForm"),
        (b"nclc", "NotchLC"),
        (b"2vuy", "Uncompressed"),
        (b"v210", "Uncompressed"),
        (b"r210", "Uncompressed"),
        (b"raw ", "Uncompressed"),
        (b"dvcp", "DV"),
        (b"dvh6", "DV"),
        (b"xd5e", "MPEG-2"),
        (b"xdv7", "MPEG-2"),
        (b"hdv3", "MPEG-2"),
        (b"m2v1", "MPEG-2"),
        (b"ai5p", "H.264"),
        (b"mjp2", "JPEG 2000"),
        (b"tiff", "TIFF"),
        (b"cvid", "Cinepak"),
        (b"SVQ3", "Sorenson Video 3"),
        (b"ULY2", "Ut Video"),
        (b"dvhe", "HEVC"),
    ];
    for (cc, want) in cases {
        assert_eq!(codec_name(cc), Some(want), "{}", String::from_utf8_lossy(cc));
    }
    // Ambiguous or unknown to every reader checked: shown as stored.
    for cc in [b"dvh1", b"xd52", b"v216", b"UQY2"] {
        assert_eq!(codec_name(cc), None, "{}", String::from_utf8_lossy(cc));
        assert_eq!(codec_label(cc), String::from_utf8_lossy(cc));
    }
}
