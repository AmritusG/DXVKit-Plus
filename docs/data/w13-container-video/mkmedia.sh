#!/bin/bash
cd "$1"   # an empty scratch folder
mk(){ out=$1; shift; ffmpeg -hide_banner -loglevel error -y -f lavfi -i testsrc2=size=1280x720:rate=25:duration=0.4 -f lavfi -i sine=duration=0.4:sample_rate=48000 "$@" -shortest $out 2>&1 | tail -1; [ -s $out ] || echo "FAILED $out"; }
mk h264.mkv -c:v libx264 -pix_fmt yuv420p -c:a aac
mk hevc.mkv -c:v libx265 -pix_fmt yuv420p -x265-params log-level=none -c:a aac
mk prores_hq.mkv -c:v prores_ks -profile:v 3 -c:a pcm_s16le
mk ffv1.mkv -c:v ffv1 -c:a flac
mk mjpeg.mkv -c:v mjpeg -pix_fmt yuvj420p -c:a aac
mk dnxhr.mkv -c:v dnxhd -profile:v dnxhr_hq -pix_fmt yuv422p -c:a pcm_s16le
mk utvideo.mkv -c:v utvideo -c:a pcm_s16le
mk vp8.webm -c:v libvpx -c:a libopus
mk vp9.webm -c:v libvpx-vp9 -c:a libopus
mk av1.webm -c:v libsvtav1 -c:a libopus
mk av1.mkv -c:v libsvtav1 -an
mk h264.avi -c:v libx264 -pix_fmt yuv420p -c:a pcm_s16le
mk mjpeg.avi -c:v mjpeg -pix_fmt yuvj420p -c:a pcm_s16le
mk xvid.avi -c:v mpeg4 -vtag XVID -c:a pcm_s16le
mk dnxhd.avi -c:v dnxhd -b:v 90M -pix_fmt yuv422p -s 1920x1080 -c:a pcm_s16le
mk ffv1.avi -c:v ffv1 -an
mk raw.avi -c:v rawvideo -pix_fmt bgr24 -an
mk cinepak.avi -c:v cinepak -s 320x240 -an
mk huffyuv.avi -c:v huffyuv -pix_fmt yuv422p -an
mk dv.avi -c:v dvvideo -s 720x576 -pix_fmt yuv420p -r 25 -an
mk vp8.avi -c:v libvpx -an
mk dnxhd.mxf -c:v dnxhd -b:v 120M -s 1920x1080 -pix_fmt yuv422p -c:a pcm_s16le
mk dnxhr_lb.mxf -c:v dnxhd -profile:v dnxhr_lb -pix_fmt yuv422p -c:a pcm_s16le
mk mpeg2.mxf -c:v mpeg2video -pix_fmt yuv422p -b:v 50M -c:a pcm_s16le
mk prores_4444.mxf -c:v prores_ks -profile:v 4 -pix_fmt yuva444p10le -an
mk h264.mxf -c:v libx264 -pix_fmt yuv420p -an
mk jpeg2000.mxf -c:v jpeg2000 -an
mk dv.mxf -c:v dvvideo -s 720x576 -pix_fmt yuv420p -r 25 -c:a pcm_s16le
ffmpeg -hide_banner -loglevel error -y -f lavfi -i testsrc2=size=1920x1080:rate=25:duration=0.4 -c:v mpeg2video -pix_fmt yuv422p -b:v 50M -f mxf_opatom opatom.mxf 2>&1|tail -1
