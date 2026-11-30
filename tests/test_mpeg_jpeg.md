# JPEG / MPEG-2 VLD 重建

`cc_jpeg_au(pic, iq, huff, slices, nslices, &out, &len)`、
`cc_mpeg2_au(profile, temporal_reference, pic, iq, slices, nslices, &out, &len)`
和 Main 专用 `cc_mpeg2_gop_au()` 均只打包码流，不解码。调用方先应用
每个 VA slice 的 offset/size，并管理
有效 table、参考 surface 和流的连续性。成功后调用方 `free(out)`；
负 errno 表示不能提交该 AU，不使用软件解码回退。两个模块独立于当前
driver/Makefile，本文不据此声明任何板端能力。

- JPEG：8-bit Baseline SOF0、灰度或 YCbCr，重建 SOI/DQT/SOF0/DHT/DRI/SOS/EOI；
  保留含字节填充和 RST 的 ECS。可表示不重定义表的完整顺序扫描，合起来
  必须恰好覆盖所有分量；重叠/分片扫描、旋转、裁剪、RGB/BGR 不支持。
  可剥离 FFmpeg 7 随最后一段提交的 EOI/尾部零填充。不保留本来未提交至
  VA 的 APP/COM/JFIF/Adobe/ICC 等元数据。
- MPEG-2：4:2:0 progressive，Simple ≤720×576、Main ≤1920×1152。旧
  `cc_mpeg2_au()` 仍只接 I/P；每个 I 启动合成 sequence/closed GOP，
  随后的 P 依次使用 1..1023 并引用上一锚点。新 `cc_mpeg2_gop_au()`
  接受受限 closed GOP 中的 Main I/P/B（见下节）。两个接口写入 picture
  header/coding extension 和有效 IQ（I 用 sequence header，P/B 用 quant
  matrix extension），原 slice 起始码/头/负载逐字节保留。拒绝 field、
  repeat、分片/无头 slice、缺失有效 IQ 或独立 chroma IQ。由于 VA
  未给 GOP time code、progressive_sequence、aspect/rate/VBV，只提供
  此子集的合成值，不保证复现原定时、显示元数据或 VBV 合规性。

### MPEG-2 Main B 接线

每个流持有一个清零的 `struct cc_mpeg2_gop`。用解码顺序逐帧调用
`cc_mpeg2_gop_au(&gop, target, display_index, pic, iq, slices, nslices, &out, &len)`。
`target` 是 `vaBeginPicture` 的 surface ID。`display_index` 必须是同一
GOP 内连续的**显示序号**，来自可信的源 picture header，或调用方将
可靠的显示位置/PTS 转换而来；不能把 DTS/VA 调用次数当成显示序号。
例如 `I0 P3 B1 B2 P6 B4 B5` 中 P3 参考 I0，B1/B2 的 VA forward
为 I0、backward 为 P3。模块核对锚点 ID、显示间隙与 B 顺序，用该序号
写 `temporal_reference`；两方向的 B `f_code` 来自 VA，不从序号推导。
不接受外部参考、跨 GOP 的前导/尾随 B、跳帧缺口或序号回绕。EOS 调用
`cc_mpeg2_gop_finish()` 检查 P 预留的显示位已填满；下游提交失败后须
重置并从独立 I 开始，不使用失败 AU 之后的引用链。调用方仍管理实际
解码器参考和输出重排。

实际 FFmpeg 7 VA 提交提供目标、过去/未来 surface ID、四个 `f_code`
及 picture coding extension，但不含 `temporal_reference`、PTS 或
GOP 边界。两个同锚点的 B 共享相同参考对，看到未来锚点提交时还不知道
两锚点之间有多少 B；仅基于当次 VA 提交无法恢复它的显示位置。没有
可靠带外显示位置时不要直接接新接口。另一可行设计是先聚集到下一锚点
或 GOP 结束，并明确保证受限的完整闭合 GOP 和 B 提交顺序，但此接口
不做延后聚集。

## 复测

需要本机 libva 开发头、支持 JPEG/MPEG-2 VLD 的主机 render 节点、FFmpeg
和 Python 3。无需 CedarC、板端或运行本项目 driver。

```sh
make rust-test-binaries HOST_VA_CFLAGS='-isystem .qa/va/usr/include'
CC_TEST_VA_CAPTURE="$PWD/build/rust-check/test_mpeg_va_capture.so" \
FFMPEG=/path/to/ffmpeg-7.1.5 \
  sh tests/test_mpeg_jpeg.sh /dev/dri/renderD128
```

不传 `HOST_VA_CFLAGS` 时使用 `pkg-config --cflags libva`。脚本用 FFmpeg
生成自带非默认 DHT 的 JPEG、带 DRI/RST 的 JPEG、Simple 多 GOP I/P、
Main 多 GOP I/P（800×592，自定义 intra IQ）、Main 多个 closed GOP
且含连续 B 的样片。测试 shim 透传到**主机**
已有 VA driver，仅从实际 FFmpeg 7 VA 提交提取重建所需输入；像素比较是
测试阶段用 FFmpeg 分别解码原文件和重建文件的逐帧 hash，另独立比较 ECS
或完整 slice。B 用例的测试调用侧仅从自生成样片提取显示序号并校验
picture type，作为 sidecar；VA 捕获不读取原码流，也不接收原头或
`f_code`。还注入错误 MCU 数、错误 macroblock offset、旧接口收到 B、
新接口收到错误 B 参考/显示位/后一方向 `f_code` 并检查拒绝且无输出。
FFmpeg 7.1.5 实测 JPEG 分别 4657、5313 个原 ECS 字节不变、各 1 帧
像素一致；MPEG-2 Simple/Main I/P 分别 84/444 个原 slice 不变、各
12 帧像素一致；Main I/P/B 的 25/25 个显示帧像素一致（14 个 B），
400 个 slice、GOP 顺序和 temporal_reference、B `f_code` 均不变。
此测试不覆盖所有扫描/编码工具组合，也不是板端解码、surface
lifecycle 或吞吐验证。

### 无设备验证 ES 末尾 sequence end

```sh
make rust-check-mpeg-jpeg HOST_VA_CFLAGS='-isystem .qa/va/usr/include' \
  FFMPEG=/path/to/ffmpeg-7.1.5
```

这个目标自建一帧 320×256 Simple I。要复测自己的样片，设置
`CC_TEST_VA_CAPTURE` 和 `CC_TEST_VA_SINK`（指向
`build/rust-check/test_mpeg2_va_sink.so`），调用 `sh tests/test_mpeg_jpeg.sh --sink file.m2v`。
`--sink`
只截取 FFmpeg 的真实 VA 提交；使用 `/dev/null` 占位，不访问 GPU/VE，
也不返回解码像素。像素比对由单独的软件解码完成。

FFmpeg 7.1.5 对现有同源 fixture `i.m2v`（无 end）及
`end.m2v`（只追加 `00 00 01 b7`）均提交 16 个 slice；最后一段分别为
315 字节和 319 字节，后一段确实包含 end start code。修复前 packer
对后者返回 `-EINVAL`。修复后两者的重建 AU 完全相同，保留 16 个
slice 的原始字节，并各解出一帧像素一致的图像。裸流末尾的填充不一定
由 FFmpeg demux/parser 传到 VA，因此直接重放真实 VA span 来验证
end 后全零的情况；另验证 end 后非零、后续 picture、任意其它 start
code、非末 slice 中的 end 和错误宏块 offset 仍然被拒绝。不验证板端。

## MPEG-4 Part 2 / H.263：不启用

ABI 证据：[libva 2.22 `va.h`](https://github.com/intel/libva/blob/2.22.0/va/va.h)
的 `VAPictureParameterBufferMPEG4`、`VAIQMatrixBufferMPEG4`、
`VASliceParameterBufferMPEG4`；FFmpeg 7.1.5 的
[`vaapi_mpeg4.c`](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavcodec/vaapi_mpeg4.c)
及 [`h263dec.c`](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavcodec/h263dec.c)
的 `decode_slice` 调用。两个 codec 共用 VA MPEG4 结构。FFmpeg VLD
提交从宏块数据起始位所在字节延续到 packet 尾部的 span：
`macroblock_offset` 是字节内偏移，`macroblock_number` 为 0，
`quant_scale` 为当前量化参数。不要把第一字节的残余头位当成完整
VOP/short-header/PTYPE，也不要把该 span 当成完整可直通 AU。

| 路径 | VA 已提供 | 缺项 / 需要额外保证 |
|---|---|---|
| MPEG-4 Part 2 | 宽高、部分 VOL coding flags、VOP 类型/rounding/阈值/field flags/fcodes、IQ、resync/data partition/RVLC flags 和首宏块量化参数；B 的 `TRB/TRD` 只是参考距离 | 没有原 VOL/VOP、object-layer version/shape、完整 coding-tool 配置（如 newpred、reduced-resolution VOP、scalability），也没有 VOP 的 `modulo_time_base`、`vop_time_increment`、fixed rate/increment、原 VOP ref time/GOV。`vop_time_increment_resolution` 单独不能复原时钟或 B 直接模式时间线。span 内如果还有 resync packet，不能随意移动首宏块的 bit phase 或假定后续 packet headers 与新 VOL/VOP 相容。 |
| H.263 / short header | `short_video_header`、宽高、I/P 类型、GOB 几何、首宏块量化参数；首宏块之后提交的 GOB 内容仍在 span 中 | 没有 PSC 后的 temporal reference、完整 PTYPE/PLUSPTYPE、模式/annex 配置。尤其 baseline PTYPE 的 unrestricted motion vector (Annex D) 可改变同一运动矢量码的解释，但 VA 没有该开关；PLUSPTYPE 的 UMV+/advanced intra coding/loop filter/modified quantization 等不能从宽高、I/P 或 GOB 几何恢复。FFmpeg 7 提交方对 `obmc_disable` 填常量，不是源流高级预测模式证明。 |

独立模块在**上游可验证子集并显式传入约束**后可实现：MPEG-4 可从
矩形、progressive 4:2:0、单 packet、关闭 resync/partition/sprite/newpred/
scalability、只有 I/P 的流起步，用连续参考与合成时钟，保留首宏块 bit
phase 和尾部 stuffing；H.263 可从标准 source-format 尺寸的 baseline
short-header I/P、所有可选 coding annex 关闭起步，合成 TR/PTYPE、保留
宏块/GOB bit alignment。这些保证并不能仅从当前 FFmpeg 7 VA 缓冲区
全部验证，不应把推测出的默认值用于普通 VA 调用。若客户端能明确提交
原始完整 AU，则可有单独的直通契约，但那不是从当前 VA 参数重建。在
此 lane 不新增 MPEG-4/H.263 模块，也不开放相关 profile。

## 来源和许可边界

独立按 [ITU-T T.81](https://www.itu.int/rec/T-REC-T.81) Annex B、
[ITU-T H.262](https://www.itu.int/rec/T-REC-H.262) §6 和 libva API
编写语法打包。矩阵和 Huffman 码值全部来自 VA 提交，不内置标准表。
libva 头由系统包提供，按原头许可；FFmpeg n7.1.5 的
[`vaapi_mjpeg.c`](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavcodec/vaapi_mjpeg.c)、
[`mjpegdec.c`](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavcodec/mjpegdec.c)、
[`vaapi_mpeg2.c`](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavcodec/vaapi_mpeg2.c)、
[`mpeg12dec.c`](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavcodec/mpeg12dec.c)、
[`mpeg4videodec.c`](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavcodec/mpeg4videodec.c)
及 [`ituh263dec.c`](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavcodec/ituh263dec.c)
只作为接口/语义对照。FFmpeg 仅在测试时作为外部工具运行，以对应版本
与构建许可为准。不复制 FFmpeg、标准表或厂商代码，不分发外部软件、
标准文档或样片；本记录不授予本项目额外许可。
