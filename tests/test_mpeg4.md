# MPEG-4 Part 2 Simple VLD：独立码流重建

`src/mpeg4.rs` 使用从 libva 头生成的位域访问器并提供
`cc_mpeg4_au(&stream, VAProfileMPEG4Simple, target, pic, &slice, &out, &len)`。
每个流将 `stream` 清零，从 I 图像开始；单次调用只对应一个编码 VOP，
先由调用方应用 slice offset/size。成功返回须 `free()` 的 AU，
失败返回负 errno、清除输出且不推进状态。下游提交失败后重置状态，
重新从 I 开始；调用方负责 surface 生命周期与实际解码器引用。

## 支持范围

- Simple Object Type、矩形逐行 8-bit 4:2:0、I/P、固定尺寸（352×288 以内
  或精确 1920×1080）、5-bit H.263-style 量化（不是 H.263 短头）。
  P 只引用该流上一张 I/P；参数需与 VA 目标和参考 ID 一致。
  VA 驱动仅启用精确 176×144 / 1920×1080；1920×1088 只表示 HD 表面池，不是可见尺寸。
- 单个完整 packet；拒绝 ASP/H.263 短头、B/S、交错、sprite、qpel、
  MPEG 量化矩阵、resync、partition/RVLC、分片和后续起始码。
  矩形、8-bit、非可伸缩和普通 Simple 运动补偿是合规输入前提，
  不是对原 VOL 的鉴定；VA 并不提交足够的源头字节来鉴定伪报 profile
  的码流。模块也不验证所有宏块 VLC、码率或 level conformance。
- **支持 INTER4V（4MV）**：Simple 可包含这种宏块模式，不需要另一套
  VOL/VOP 参数。宏块级运动、系数和量化变化原样保留；无需添加
  “禁 4MV”侧信息。
- 不复原原始 PTS、GOV、SAR、色彩元数据或 `vop_coded=0` 的重复输出。
  这些不是逐次 VA 编码 VOP 提交所表达的事件。本模块不做软件解码
  回退，也不作为 driver 能力广告或板端支持的依据。

## 字节边界和时钟

FFmpeg 7.1.5 的 `h263dec.c` 共用 MPEG-4/H.263 入口，其硬件路径将
slice data 指到首宏块所在的字节。`vaapi_mpeg4.c` 将
`macroblock_offset` 填为该字节内的位偏移，并提供首宏块量化参数；
span **不是**包含 VOP 起始码的原始 AU。测试用例观察到 phase
`0/3/7` 和 `1/5`，并核对从该位到原 packet 尾的码字和 stuffing。

首个 I 写 VOS/VO/VOL；每张图像写 VOP type、rounding、DC VLC
threshold、量化值和 P 的前向 `f_code`。由于是单向、单锚点、无可伸缩
的 I/P，时钟不参与 P 的参考选择、运动向量重建或像素内插。生成固定
25 Hz 的 clock resolution；通过 unary `modulo_time_base` 的长度
匹配原首宏块位相位。若整秒增量为零，小数 tick 递增；回绕时多加
八秒（不改变相位）。因此 synthetic clock 严格递增，但可能不均匀，
不是播放时间轴。只替换首字节内原来属于旧 VOP 头的位，余下 macroblock
和原有尾部 byte-alignment stuffing 不动。无需推导原时钟、解析宏块
码表或猜测原 stuffing 起点。

实际反例：`-ps 350` 生成的 Simple I/P 样片可通过 FFmpeg 的 Simple
VA 配置，且 FFmpeg 仍以单个 `macroblock_number=0` span 提交，但
`resync_marker_disable=0`。仅以“只有一份 VA slice”判断无 resync
会误收该输入。模块据实际 VOL 标志拒绝它；不推测 span 中后续
video packet header 与合成 VOP 时钟是否相容。

## 复测

```sh
make rust-check-mpeg4 HOST_VA_CFLAGS='-isystem .qa/va/usr/include' \
  FFMPEG=/path/to/ffmpeg-7.1.5
```

需要 Linux 上含 MPEG-4 VAAPI hwaccel 的动态链接 FFmpeg、libva 开发头、
C 编译器、Cargo 和 Python 3。不指定 `HOST_VA_CFLAGS` 时使用 `pkg-config`。
测试 sink 经 `LD_PRELOAD` 接收 FFmpeg 的真实 VLD
`vaCreateBuffer`/`vaBeginPicture`/`vaRenderPicture`/`vaEndPicture` 提交；
`/dev/null` 只作初始化占位。sink 不读原文件、不解码、不产出像素，
不是 VA driver 或实际硬件。样片和重建流由测试单独软件解码比较逐帧
hash；独立的 fixture reader 核对首宏块相位、量化、rounding/阈值/fcode、
压缩负载和尾部 stuffing。

FFmpeg **7.1.5**：25 fps 的 `-mv4` I/P 样片 29/29 帧匹配；
30000/1001 的 `+mv4` I/P 样片 13/13 帧匹配（软件解码
`-debug mb_type` 报出 `>+` 的 8×8 运动宏块），其 VOL 时钟从 30000 Hz
变为 25 Hz，宏块及 stuffing 不变。实际 resync 样片被拒绝；
注入错误参考也被拒绝。未连接或验证板端。

## 来源

独立按 [ISO/IEC 14496-2](https://www.iso.org/standard/39259.html)
Visual 的 §6.2 码流语法和 Simple Profile 约束实现。
[libva 2.22 `va.h`](https://github.com/intel/libva/blob/2.22.0/va/va.h)
仅通过系统头使用；FFmpeg n7.1.5 的
[`vaapi_mpeg4.c`](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavcodec/vaapi_mpeg4.c)
和 [`h263dec.c`](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavcodec/h263dec.c)
用于核对提交边界，FFmpeg 程序用作样片生成/验证工具。外部工具和头按
自身许可使用，不复制标准文本、标准表、FFmpeg 或厂商代码，不分发样片。
