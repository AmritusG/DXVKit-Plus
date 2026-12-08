#!/bin/bash
# 0.18.2: more real-muxer files for container_video (rates, sizes, lengths, interlace, rotation, streamed output).
cd "$1" || exit 1   # the folder mkmedia.sh filled
src(){ echo "-f lavfi -i testsrc2=size=$1:rate=$2:duration=$3"; }
mk(){ out=$1; shift; ffmpeg -hide_banner -loglevel error -y "$@" $out 2>&1 | grep -v Svt | tail -1; [ -s $out ] || echo "FAILED $out"; }
mk h264_2997.mkv $(src 1920x1080 30000/1001 2.5) -c:v libx264 -pix_fmt yuv420p
mk vp9_23976.webm $(src 1000x562 24000/1001 1.7) -c:v libvpx-vp9 -deadline realtime
mk hevc_60.mkv $(src 640x360 60 3.05) -c:v libx265 -x265-params log-level=none
mk prores_50.mkv $(src 1280x720 50 1.2) -c:v prores_ks -profile:v 2
mk rot90.mkv -display_rotation 90 $(src 640x360 25 0.8) -c:v libx264
mk mjpeg_60.avi $(src 800x600 60 2.0) -c:v mjpeg -pix_fmt yuvj420p
mk h264_2997.avi $(src 1920x1080 30000/1001 1.5) -c:v libx264
mk xvid_23976.avi $(src 720x480 24000/1001 2.0) -c:v mpeg4 -vtag XVID
mk dnxhr_50.mxf $(src 1920x1080 50 1.0) -c:v dnxhd -profile:v dnxhr_sq -pix_fmt yuv422p
mk h264_2997.mxf $(src 1280x720 30000/1001 1.5) -c:v libx264 -pix_fmt yuv420p
mk mpeg2_i.mxf $(src 1920x1080 25 0.4) -c:v mpeg2video -pix_fmt yuv422p -b:v 50M -flags +ildct+ilme -field_order tt
mk dnxhd_i.mxf $(src 1920x1080 30000/1001 0.5) -c:v dnxhd -b:v 145M -pix_fmt yuv422p -flags +ildct -field_order tt
mk opatom_dnxhd.mxf $(src 1920x1080 25 0.6) -c:v dnxhd -b:v 120M -pix_fmt yuv422p -f mxf_opatom
# Streamed (no seeking back): what the headers cannot state stays unsaid.
ffmpeg -hide_banner -loglevel error $(src 640x360 25 1.0) -c:v libx264 -f matroska - > live.mkv
ffmpeg -hide_banner -loglevel error $(src 640x360 25 1.0) -c:v libvpx -deadline realtime -f webm - > live.webm
ffmpeg -hide_banner -loglevel error $(src 640x360 25 1.0) -c:v mjpeg -f avi - > live.avi
ffmpeg -hide_banner -loglevel error $(src 1280x720 25 1.0) -c:v dnxhd -b:v 90M -pix_fmt yuv422p -f mxf - > live.mxf
