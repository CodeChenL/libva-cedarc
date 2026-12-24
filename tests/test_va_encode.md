# VA encoder front-end test (no hardware)

`test_va_encode.c` uses libva 2.22.0 structures and the real Cedar software
configuration validator. The inputs are source-derived fixtures, not a
libva trace or a board encode. The fixtures use the FFmpeg VAAPI submission
code at `8d24a28d066ddd0f865a76860f19ef71fd0dcc24`:

- `vaapi_encode.c`: buffer submission order, packed-header negotiation,
  `vaapi_encode_init_rate_control` and the IDR-only submission of global misc
  parameters. A 1 Mbit VBV and 1 Mbit/s CBR yield a 1000 ms rate-control window
  and an initial-fullness hint of 750000 bits.
- `vaapi_encode_h264.c` and `vaapi_encode_h265.c`: sequence, picture, slice
  and reference-list layouts. The supported shape is one progressive,
  full-picture slice, no B pictures, and at most the immediately preceding
  reconstruction as the P reference.
- `vaapi_encode_mjpeg.c`: one baseline scan, NV12/4:2:0 component selectors,
  pre-scaled quantization tables and `VAEncPictureParameterBufferJPEG.quality`
  of 50 (identity). The packet fixture has synthetic Huffman tables; it tests
  exact table matching, not JPEG decoding.

The tests also use synthetic Annex-B NALs to exercise the shared parser
(`src/encode_packet.rs`): H.264 High (CABAC, 8x8), Main (CABAC, no 8x8),
Baseline/Constrained Baseline (CAVLC, no 8x8; distinct SPS constraints), and
HEVC Main (Main tier, single temporal layer, 8-bit 4:2:0). Negative cases
include mismatched constraints/entropy/transform, a B slice in a P NAL,
Main10, temporal sublayers, missing parameter sets and multiple slices.
HEVC also checks the 1920×1088 context with 1920×1080 visible-input
projection, the documented stock FFmpeg substitutions
(`strong-intra 0->1`, picture QP `30->26`, CU depth `2->1`), rejection of
an unexpected QP30 PPS, and rejection when the requested
loop-filter-across-slices bit is not emitted.
These fixtures test syntax gates, not the entropy-coded payload or hardware.

`test_cedar_encode.c` exercises the lifetime of input mappings with a mock SDK.
For H.264 High, UHD JPEG and owned 1080p HEVC it checks that a repeated input
keeps one mapping, repeats the DMA-BUF checks and releases the mapping at
surface retirement. A pending writer returns `-EAGAIN` without queueing the
frame. Retrying after completion reuses the mapping. Ephemeral inputs use a
fresh mapping on every submission.

Run with the path containing `va/va.h` from libva 2.22 and the A733 Cedar
headers. The linker discards the vendor runtime calls:

```sh
make rust-check-encode HOST_VA_CFLAGS="-isystem $VA_INCLUDE" \
    CEDAR_INCLUDE_DIR="$CEDAR_INCLUDE"
```

## Driver contract

The [encoding rules](../AGENTS.md#编码与零拷贝) govern packet validation,
publication and optional diagnostic H.264 verification. The fixture's
`cc_va_enc_set_h264_verifier()` hook is a rejecting stub, not a decoder.
Baseline, Constrained Baseline, Main, High, HEVC and JPEG standard paths use
the structural packet checks without requiring this hook. Internal diagnostics
may still register it on a new encoder.

Enable encoding to use the [NV12 derived-image upload](../README.md#软件帧上传后编码可选).
The following H.264 request shape matches the
[720p stock FFmpeg board test](../docs/ENCODE-TARGETS.md#原版-ffmpeg-软件上传avc-high-l4).
Use a 60-frame tight NV12 input so the encoder drains at natural EOF:

```sh
ffmpeg -nostdin -xerror -vaapi_device "$VA_DEVICE" \
    -f rawvideo -pixel_format nv12 -video_size 1280x720 -framerate 30 -i "$INPUT" \
    -map 0:v:0 -fps_mode passthrough \
    -vf 'format=nv12,hwupload' -c:v h264_vaapi -profile:v high -level:v 4 \
    -rc_mode CBR -b:v 1M -maxrate 1M -bufsize 1M \
    -g 30 -bf 0 -refs 1 -slices 1 -sei 0 -f h264 "$OUT"
```

Using upload changes only input storage, not the codec/CBR contract.
This is not zero-copy; 1 Mbps is a request, not a measured rate.
The VA layer never prepends packed headers, and the example uses Annex B
instead of requiring FFmpeg to generate container extradata.
