# H.263 / MPEG-4 short-video-header 的受限 VLD 重建

`cc_h263_au()` 只重建 QCIF（176×144）及 CIF（352×288）的普通短头、逐行
8-bit 4:2:0 I/P 图像，不解码。调用方须提供**同一原始图像 PSC 起始的
前 7 字节**作为约束证明，并按 VA byte offset/size 切出一个完整 span。
普通 50-bit 头的首宏块位于 span 第一字节的 bit offset 2；重建前后相位
一致，所以不扫描或改写宏块、GOB 及已有对齐填充。GOB 几何不等于实际
GOB start code 数。拒绝扩展 PTYPE、UMV、SAC、Advanced Prediction/OBMC、
PB（含扩展 PB）、CPM、PEI、分片及普通 MPEG-4 VOL/VOP。此模块也不通过
软件解码器校验宏块内容；调用者需提供完整、合法的单图像 span。

TR 由调用方提供，时基 `30000/1001 Hz`、模 256；应保留原 TR 或只平移
时钟原点，不能设置任意帧率。不保证原容器时间戳或 level 合规。调用方
负责维持流几何、I/P 连续性和上一解码参考 surface；P 的 VA forward
ref 必须等于该 surface，失败后不能继续提交依赖该图像的 P。

## 为什么不开放普通 VA profile

libva 2.22 的 H.263 复用 `VAPictureParameterBufferMPEG4` 和
`VASliceParameterBufferMPEG4`，不传原始 PTYPE 或 Annex D 的 UMV 位。
FFmpeg n7.1.5 的 H.263 硬解分支仅将首宏块所在字节到 packet 尾部
交给 `decode_slice`，`macroblock_offset` 是字节内偏移，
`macroblock_number=0`。`start_frame` 虽然在 FFmpeg 内部收到完整 packet，
并不把头交给 VA；`obmc_disable=1` 也是写死值。其 H.263 路径将
`short_video_header` 置 1，并非所有 MPEG-4 输入都走 short-header 路径。
另一个上游源码风险：n7.1.5 的 H.263 decoder 声明私有区为
`MpegEncContext`，但共用的 VA `start_frame` 读取 `Mpeg4DecContext` 的
MPEG-4 专用字段。未做目标发行版 VA 运行验证，不假定这些字段可靠。

二义性测试使用同一 QCIF I 参考图像，以及仅改变 PTYPE UMV 位的两张
合成 P 图像。宽高、类型、量化、GOB 几何、TR、宏块偏移和完整提交
span 都相同。第二个宏块的水平预测值为 +31，差分 +1；普通模式折返
成 −32，Annex D 解为 +32（半像素单位，两者都在参考图像内）。
严格软件解码证实 I 哈希相同、P 哈希不同；缺少原头时重建拒绝，而不是
猜测 UMV=0。由于普通 VA 提交没有这份侧信息，本模块仅接入主机测试，
不声明 `VAProfileH263Baseline` 或板端能力。

## 复测

```sh
make rust-check-h263 HOST_VA_CFLAGS='-isystem .qa/va/usr/include' \
  FFMPEG=/path/to/ffmpeg-7.1.5
```

测试按已核对的 FFmpeg 提交格式从合法合成样片提取参数和 span，而非捕获
运行中的 VA 调用。FFmpeg 作为外部测试 oracle：QCIF 无 GOB、CIF 有 GOB，
各 8 帧 I/P。保留 TR 时 AU 字节全相同，改变 TR 原点并跨回绕后原宏块
及 GOB 字节不变，严格解码的显示顺序帧哈希相同。另测坏偏移、分片、
参考不符、扩展/可选工具等拒绝路径。无硬件、速率或实时性结论。

## 参考与许可

独立按 [ITU-T H.263](https://www.itu.int/rec/T-REC-H.263) 图像/GOB/
宏块语法及 Annex D、[libva 2.22 公共头](https://github.com/intel/libva/blob/2.22.0/va/va.h)
编写；系统 libva 头遵循原 MIT 许可。FFmpeg n7.1.5
[`vaapi_mpeg4.c`](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavcodec/vaapi_mpeg4.c)、
[`h263dec.c`](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavcodec/h263dec.c) 和
[`mpeg4videodec.h`](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavcodec/mpeg4videodec.h)
（LGPL-2.1-or-later）仅用于对照提交路径。未引入第三方实现、标准表、
标准正文或外部样片，无新增许可声明。FFmpeg 测试工具遵循其构建许可。
