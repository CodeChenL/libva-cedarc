# A733 解码历史记录

本页保留早期独立 OMX、FFmpeg、原生 CedarC 和专项探针的记录。当前同源、同 sink 的结果集中在
[OMX 与 GStreamer VA-API 对比表](OMX-DECODE-TARGETS.md)。

现行 HIL 规则只持控制机 `/tmp/opencode/remote-<IP>` 锁。下文历史记录中的“双锁”保留为当时证据。

基准来自用户提供的「Video Decode（视频解码）— 各平台硬件规格」截图。**只比较解码。**
表中的 *Max Frame Rate* 与 *Max Bit Rate* 分栏给出，不包含各轮原始耗时、码流、整机配置或 sink；
下列数值作为对标目标，不当作我们在本板复现的 OMX 跑分。

| 解码 | 官方图片：分辨率 @ fps | 原装 OMX：实际输出 @ fps | 原生 CedarC：实际输出 @ fps | Rust VA：实际输出 @ fps |
|---|---|---|---|---|
| HEVC Main10 | 4K @ 60 | Tina 1.5.5 系统 SDK，I/P **3840×2160、120/120**，逐帧高 8 位像素和 PTS 通过。`fakesink` 三轮中位／最慢 **35.602／35.597 fps**，低于 60 | 3840×2160、120/120；原片 B 流水单轮 **59.386 fps**（含 EOS）；I/P 单 AU **50.836 fps**（不含空尾） | **3840×2160**、120/120；`0.1.0-13` I/P 配 Tina 1.5.5 系统 SDK，无读回三轮中位／最慢 **47.600／47.582 fps**，未达 60；B 帧仍为实验 |
| AVC 10-bit | 4K @ 30 | 3840×2176 YV12，CropMeta 声明 3840×2160，**59/60**；同对象像素抽样失败，不报 fps | YV12／NV12 各实回裁剪 3840×2160、**59/60**；两路像素抽样均失败，不报 fps | High 10 VLD 未开放；离线转译通过，尚无 VA 出图 |
| VP9 P2 10-bit | 4K @ 60 | 默认可见 1920×1080，存储 1920×1088。`AW_AFBC_MODE=1` 可见 **3840×2160，120/120**，10-bit AFBC，`fakesink` 中位／最慢 **53.290／51.917 fps** | **3840×2160，120/120**，单主图高 8 位线性 NV12。主图直接取还，中位／最慢 **76.749／76.633 fps** | **3840×2160，120/120**，原版 FFmpeg 单输入线程高 8 位线性 NV12。与原生配对的 `-f null` 中位／最慢 **63.830／63.245 fps**（`0.1.0-11`） |
| VP8 v0 | 1920×1080 @ 60 | **1920×1080 @ 131.38** | 未测 | **1920×1080 @ 125.90** |
| AVS/AVS+ | 1920×1080 @ 60 | JiZhun 无合规目标；另列 AVS+ 6.0.3 缺样片，均未测 | 目标未测 | 无标准 VA profile |
| MPEG‑1 | 1920×1080 @ 60 | 1920×1088 缓冲区 @ 105.58（压力流） | 未测 | 无独立 VA profile |
| MPEG‑2 Main | 1920×1080 @ 60 | 1920×1088 缓冲区 @ 103.11（压力流） | 未测 | 主线未实现 Main；私有候选在 p30 首图失败，无输出 |
| MPEG‑4 Simple | 1920×1080 @ 60 | **1920×1080 @ 99.07 fps**（同压力流，三轮 PRIME 中位，最慢 77.41） | 1920×1080、300/300（压力流，与原装 OMX 和 VA 像素一致）；未测速 | 优化后 **1920×1080 @ 100.15 fps**（同口径三轮，最慢 96.38），300/300 像素一致 |
| XVID | 1920×1080 @ 60 | 专用元素缺失；通用 OMX 另测 **1920×1080、300/300，99.177 fps**（ASP 压力流，最慢 98.521） | 该 ASP 工况未测 | 私有真 ASP VLD **1920×1080、300/300，88.380 fps**（最慢 86.497）；像素与通用 OMX 一致，吞吐未追平 |
| H.263 Baseline | 1920×1080 @ 60 | 目标未测；另测 352×288 @ 548.56 | 目标未测 | 未实现 H.263 VLD |
| MJPEG | 1920×1080 @ 60 | **1920×1080 @ 103.40** | 未测 | **1920×1080 @ 88.85** |
| WMV9/VC‑1 | 图片标为不支持 | 未测 | 未测 | 未实现 |
| VP6 | 图片标为不支持 | 未测 | 未测 | 未实现 |
| Sorenson Spark | 图片标为不支持 | 未测 | 未测 | 未实现 |
| AVS2 | 图片标为不支持 | 未测 | 未测 | 未实现 |

上方 HEVC Main10 行保留 `0.1.0-13` 的进程墙钟记录。上一正式包的
Main10 I/P 尾速为 **64.348／63.374 fps**，当前正式包的 A1 重排尾速为
**53.050／52.839 fps**，见本文“HEVC Main10 I/P 11槽映射默认”、
“HEVC Main10 A1 重排11槽默认”和
[同期 VA 与 OMX 尾速对照](CAPABILITIES.md#va-与-omx-尾速对照2026-12-09)。

H.264 exact UHD 的最终同客户端尾速为 3840 CB VA
`52.411／51.141 fps` 对 OMX `43.724／43.419 fps`，4096 High I/P
VA `48.326／46.758 fps` 对 OMX `39.439／39.101 fps`。默认路径固定
4 个已归还空闲映射，详见本文末尾的
“H.264 exact UHD 的已归还 IOVA 映射复用”。

VP8、MJPEG 与 MPEG‑4 Simple 两侧均按可见尺寸及三轮独立 DRM 导入中位数填写。
`fakesink` 工况的轮次与计时边界见各项记录。标为“缓冲区”时只取得缓冲区尺寸。4K 使用 3840×2160 输入。
原生列只列独立客户的同目标记录或明确标注的探针；不同流、消费路径或计时边界不算倍速。

## 首次同批 OMX 与 VA-API 全矩阵

2026-12-01，163 板同一 boot 使用 Tina 1.5.5 系统 SDK、`libva-cedarc 0.1.0-13` 和 GStreamer 1.26.2。
原装 gst-omx 为 `1.18.3-1.1`。VA 侧用进程级 `GST_VA_ALL_DRIVERS=1` 和 `GST_VAAPI_ALL_DRIVERS=1`
枚举 CedarC 元素。两端均显式选择解码器，接
`fpsdisplaysink video-sink="filesink location=/dev/null" text-overlay=0 sync=0`。
复测覆盖原 24 行、XVID 576p 通用解码对照、H.263 4CIF／16CIF 和 7 个旧版 VA 元素复核，共
61 个路径条目、18 份按 SHA 固定的原样片。41 项实际进入管线，20 项在片源或入口检查处结案。

功能轮检查自然 EOS、输出尺寸、帧数、源 PTS、实载库、VE IRQ、逐帧 READ 映射和 `filesink` 的 EOS
字节位置。两端同片均具备完整收帧条件时按 OMX／VA、VA／OMX、OMX／VA 交错计时。全程 fps 从进程启动
计至退出，`avgfps` 取各轮最后一个 500 ms 采样信号。

| 工况 | 片长（s），净荷平均／1 秒峰值（Mbps） | 原装 OMX 实测 | GStreamer VA 实测 |
|---|---|---|---|
| HEVC Main10 B，UHD60 | 2，98.401／99.159 | 3840×2160，120/120，**34.058／34.055 fps** | `vah265dec` 申请 `YUV420_10` 被拒，0/120 |
| AVC High 10，UHD30 | 2，54.592／59.232 | 3840×2160，自然 EOS 时 **59/60** | `vah264dec` 输入 caps 不匹配，0/60 |
| VP9 P2，UHD60 | 2，45.136／47.950 | `AW_AFBC_MODE=1`，3840×2160 10-bit AFBC，120/120，**60.890／60.887 fps** | `vp9parse` 对齐后 `YUV420_10` 被拒，0/120 |
| VP8 v0，1080p60 | 10，38.426／39.873 | 1920×1080，600/600，**134.162／134.149 fps** | `vavp8dec` 600 次 `vaEndPicture` 参数错误，0/600 |
| AVS/AVS+，1080p60 目标 | — | 缺合规 AVS+ 片源 | VA 元素缺失，目标片源缺失 |
| MPEG‑1，1080p60 压力流 | 5，92.716／100.225 | 1920×1080，300/300，**88.943／88.920 fps** | MPEG 视频 VA 元素注册检查阻断 |
| MPEG‑2 Main，1080p60 压力流 | 5，95.705／101.525 | 1920×1080，300/300，**88.960／88.860 fps** | MPEG‑2 VA 元素未注册 |
| MPEG‑4 Simple，1080p60 压力流 | 5，96.104／99.953 | 1920×1080，300/300，**119.114／119.092 fps** | `vaapimpeg4dec` 到 EOS 仍为 0/300 |
| XVID，1080p60 压力流 | 5，95.799／97.825 | 专用 `omxxvidvideodec` 未注册 | `vaapimpeg4dec` 同片实测见通用 ASP 对照 |
| H.263 Baseline，1080p60 目标 | — | 短头标准尺寸表不含 1920×1080 | CIF、4CIF、16CIF 结果见下表 |
| MJPEG Baseline，1080p60 | 5，58.429／59.586 | 1920×1080，300/300，**99.204／99.186 fps** | `vajpegdec` 300 次 VE0 IRQ，300 个计数缓冲，映射及写入均为 0 |
| WMV9/VC‑1 | — | 无已注册元素 | 无已注册元素 |
| VP6 | — | 无已注册元素 | 无已注册元素 |
| Sorenson Spark | — | 无已注册元素 | 无已注册元素 |
| AVS2 | — | 无已注册元素 | 无已注册元素 |

| 对照工况 | 片长（s），净荷平均／1 秒峰值（Mbps） | 原装 OMX 实测 | GStreamer VA 实测 |
|---|---|---|---|
| HEVC Main10 I/P，UHD60 | 2，95.448／98.815 | 3840×2160，120/120，**35.549／35.040 fps** | `vah265dec` 的 `YUV420_10` 被拒，0/120 |
| VP9 P2 默认输出 | 2，45.136／47.950 | 1920×1080 YV12，120/120，**52.830／52.820 fps** | `vavp9dec` 同源 10-bit 协商失败 |
| AVC High，1080p60 | 2.5，7.221／7.519 | 1920×1080，150/150，**102.205／98.874 fps** | `vah264dec` 150 次 VE0 IRQ，150 个计数缓冲，映射及写入均为 0 |
| MPEG‑2 Main，1080p30 | 6，72.629／77.170 | 1920×1080，180/180，**72.880／71.481 fps** | MPEG‑2 VA 元素未注册 |
| MPEG‑4 Simple，576p25 | 6，4.610／5.890 | 720×576，150/150，**243.540／243.474 fps** | `vaapimpeg4dec` 0/150 |
| XVID 576p25，专用 | 6，4.292／4.711 | `omxxvidvideodec` 未注册 | `vaapimpeg4dec` 同片实测见下行 |
| XVID 576p25 B 帧，通用 ASP | 6，4.292／4.711 | 720×576，实际交付 **150/149**，源有一个时间空槽 | `vaapimpeg4dec` 0/149 |
| XVID 1080p60，通用 ASP | 5，95.799／97.825 | 1920×1080，300/300，**112.284／110.188 fps** | `vaapimpeg4dec` 0/300 |
| H.263 Baseline，CIF | 6.006，1.333／1.913 | 352×288，180/180，**349.048／348.838 fps** | `vaapih263dec` 协商失败，0/180 |
| H.263 Baseline，4CIF60 | 2，4.391／5.113 | 704×576，120/120，**211.992／194.718 fps** | `vaapih263dec` 协商失败，0/120 |
| H.263 Baseline，16CIF30 | 1，8.795／8.795 | 1408×1152，30/30，**52.973／48.676 fps** | `vaapih263dec` 协商失败，0/30 |
| AVS1 JiZhun，1080p30 | 6，7.443／8.392 | 原始 180 个分包按边界送入，1920×1080，自然 EOS 时 **179/180** | VA 元素未注册 |

表中 FPS 为全程中位／最慢。两个 VA 计数诊断与同源 OMX 交错执行，均到达自然 EOS。`vajpegdec`
和 `vah264dec` 的 450 个缓冲使用 `VAMemory`，逐帧 `map(READ)` 均失败，`filesink` 的 EOS BYTES
位置均为 **0**。libva 记录了 `vaDeriveImage` 的内存类型拒绝和 `vaCreateImage` 的未实现状态。
OMX 的 16 个全帧工况在功能轮逐帧映射量均与实际 `filesink` 写入量一致。多个 YV12 工况的输出缺少
`GstVideoMeta`，该轮可以核对写入字节和裁剪，像素 SHA 需有实际平面布局。

独立像素轮在同一 `filesink` 请求 `GstVideoMeta`。MJPEG、VP8、AVC High、MPEG‑4 SP、通用 ASP 和
HEVC Main10 B 分别匹配参考 **300／600／150／300／300／120 帧**，共 **1770/1770 帧**。
HEVC 比较可见高 8 位，其余比较原可见 8 位像素。六项的 caps、首帧内存描述及 EOS 写入字节与主批相同。
像素结果和实际平面步长见 `.qa/omx-va-full/run-d8cz3vrq/report.tar.gz`。

旧版 VA 元素实测覆盖 HEVC Main10 I/P 与 B、VP9 P2、VP8、MJPEG、AVC High 1080p60 和 AVC High 10。
七项均送达 **0 帧**。旧版 JPEG 和 AVC High 分别完成 1 次和 3 次 `vaEndPicture`，随后映射所需的
`vaCreateImage` 返回 `UNIMPLEMENTED`。旧版 VP8 和新版一样在 600 次 `vaEndPicture` 返回 `INVALID_PARAMETER`。
三项 `vaapih263dec` 探针均在协商终止，VE0 IRQ 未增加。

<details><summary>全部 54 轮的进程帧率和末次采样</summary>

| 工况与路径 | EOS 帧数 | 全程 fps（三轮） | 末次 `avgfps @累计帧数`（三轮） |
|---|---:|---|---|
| HEVC I/P OMX | 120 | 35.040／35.549／35.574 | 68.460 @103／68.735 @105／70.656 @107 |
| HEVC B OMX | 120 | 34.058／34.062／34.055 | 64.367 @98／64.021 @97／64.516 @98 |
| VP9 P2 AFBC OMX | 120 | 60.887／60.907／60.890 | 85.102 @86／84.442 @85／84.133 @85 |
| VP9 P2 默认缩放 OMX | 120 | 52.820／52.832／52.830 | 67.224 @103／66.587 @101／66.608 @101 |
| VP8 OMX | 600 | 134.162／135.692／134.149 | 148.873 @525／149.429 @526／148.792 @525 |
| AVC High OMX | 150 | 102.268／102.205／98.874 | 153.914 @78／149.794 @75／150.458 @76 |
| AVC High VA，0 写入字节的计数诊断 | 150 | 80.303／80.310／80.159 | 101.188 @103／101.953 @103／101.297 @103 |
| MJPEG OMX | 300 | 99.186／99.204／99.211 | 116.387 @295／116.524 @293／118.587 @299 |
| MJPEG VA，0 写入字节的计数诊断 | 300 | 90.172／90.259／88.856 | 101.675 @256／101.437 @256／101.304 @256 |
| MPEG‑1 OMX | 300 | 88.943／88.920／90.265 | 101.816 @260／102.419 @257／103.059 @260 |
| MPEG‑2 Main 1080p60 OMX | 300 | 88.960／88.971／88.860 | 101.148 @255／101.532 @256／101.655 @256 |
| MPEG‑2 Main 1080p30 OMX | 180 | 71.481／72.880／72.899 | 86.255 @175／87.575 @177／86.793 @175 |
| MPEG‑4 Simple 1080p60 OMX | 300 | 119.122／119.092／119.114 | 145.653 @292／145.679 @293／145.416 @292 |
| MPEG‑4 Simple 576p25 OMX | 150 | 243.474／243.540／243.547 | — |
| XVID 1080p60 通用 ASP OMX | 300 | 112.284／114.443／110.188 | 133.771 @270／136.962 @276／134.024 @269 |
| H.263 CIF OMX | 180 | 349.048／348.838／386.434 | — |
| H.263 4CIF OMX | 120 | 211.992／212.040／194.718 | — |
| H.263 16CIF OMX | 30 | 48.676／52.999／52.973 | — |

`—` 表示该工况的三轮均在首个采样点前完成。帧布局、SHA 清单、逐轮计时、实际 `filesink` 字节位置、VA
文本 trace、注册表和板端清理记录见 `.qa/omx-va-full/run-c_n_6tn5/report.tar.gz` 与同目录 `board.log`。

</details>

## 原装 OMX 的 `fpsdisplaysink` 矩阵

163 板使用 Tina 1.5.5 CedarC 系统库、GStreamer `1.26.2-2` 和 Allwinner gst-omx `1.18.3-1.1`。
管线沿用各行的原装 OMX 元素和固定片源，输出接到
`fpsdisplaysink video-sink="filesink location=/dev/null" text-overlay=0 sync=0`。
先单跑核对送达帧数、时间戳和可见裁剪，再测三个独立进程。启用 `fps-measurements`，使用默认
500 ms 更新间隔。下表中的 `avgfps @帧数` 取各轮末次信号。全程 fps 用自然 EOS 时
`filesink` 的接收帧数除以进程从启动到退出的墙钟时间，包含启动和收尾。

| 主矩阵工况 | 时长（秒）及净荷平均／1 秒峰值（Mbps） | 可见输出 | EOS 帧数 | 末次 `avgfps @帧数`（三轮） | 全程 fps（三轮） | 全程中位／最慢 |
|---|---|---|---:|---|---|---|
| HEVC Main10 B | 2，98.401／99.159 | 3840×2160，YV12 `10bit=1` | 120/120 | 64.088 @98／63.805 @96／64.260 @98 | 34.082／34.570／34.547 | **34.547／34.082** |
| AVC High 10 | 2，54.592／59.232 | 3840×2160，YV12 | 59/60 | — | — | — |
| VP9 P2，`AW_AFBC_MODE=1` | 2，45.136／47.950 | 3840×2160，10-bit AFBC | 120/120 | 84.491 @85／84.595 @86／86.178 @87 | 60.989／60.981／60.978 | **60.981／60.978** |
| VP8 v0 | 10，38.426／39.873 | 1920×1080，YV12 | 600/600 | 148.926 @600／150.013 @529／150.346 @529 | 135.619／135.574／137.105 | **135.619／135.574** |
| MJPEG Baseline | 5，58.429／59.586 | 1920×1080，YV12 | 300/300 | 116.172 @293／115.819 @292／116.354 @294 | 99.250／99.242／99.234 | **99.242／99.234** |
| MPEG‑1 压力流 | 5，92.716／100.225 | 1920×1080，YV12 | 300/300 | 102.252 @257／102.889 @260／103.149 @262 | 90.361／90.273／90.275 | **90.275／90.273** |
| MPEG‑2 Main 压力流 | 5，95.705／101.525 | 1920×1080，YV12 | 300/300 | 100.804 @255／102.098 @258／101.447 @257 | 88.944／90.315／89.010 | **89.010／88.944** |
| MPEG‑4 Simple 压力流 | 5，96.104／99.953 | 1920×1080，YV12 | 300/300 | 145.307 @292／147.513 @298／147.162 @297 | 119.106／121.513／121.511 | **121.511／119.106** |

| 对照工况 | 时长（秒）及净荷平均／1 秒峰值（Mbps） | 可见输出 | EOS 帧数 | 末次 `avgfps @帧数`（三轮） | 全程 fps（三轮） | 全程中位／最慢 |
|---|---|---|---:|---|---|---|
| HEVC Main10 I/P | 2，95.448／98.815 | 3840×2160，YV12 `10bit=1` | 120/120 | 68.279 @104／69.020 @105／68.585 @103 | 22.519／35.583／35.038 | **35.038／22.519** |
| VP9 P2 默认输出 | 2，45.136／47.950 | 1920×1080，8-bit YV12 | 120/120 | 65.603 @100／66.399 @101／66.811 @101 | 52.899／52.884／52.892 | **52.892／52.884** |
| AVC High 1080p60 | 2.5，7.221／7.519 | 1920×1080，YV12 | 150/150 | 149.128 @150／147.926 @149／153.813 @77 | 102.154／102.132／102.139 | **102.139／102.132** |
| MPEG‑2 Main 1080p30 | 6，72.629／77.170 | 1920×1080，YV12 | 180/180 | 89.483 @180／87.448 @177／86.451 @175 | 74.422／72.924／72.917 | **72.924／72.917** |
| MPEG‑4 Simple 576p25 | 6，4.610／5.890 | 720×576，YV12 | 150/150 | — | 243.783／243.778／243.864 | **243.783／243.778** |
| H.263 Baseline CIF | 6.006，1.333／1.913 | 352×288，YV12 | 180/180 | — | 349.287／349.284／386.559 | **349.287／349.284** |
| XVID 压力流，通用 `omxmpeg4videodec` | 5，95.799／97.825 | 1920×1080，YV12 | 300/300 | 133.137 @269／133.710 @270／134.218 @270 | 112.401／110.325／112.391 | **112.391／110.325** |

14 个工况各完成三轮。每轮均自然 EOS、VE0 IRQ 增加、VE2 IRQ 不变，`filesink` 的丢弃计数为 0。
功能轮逐帧取得可见裁剪，首帧均为 DMA-BUF。该轮核对帧数、缓冲区和时间轴，Main10 I/P 的同库逐帧像素
结果见下文。MJPEG、MPEG‑1、XVID 和 H.263 片源含缺失的 PTS，MPEG‑1 的 sink 日志还有重复 PTS。
576p25 和 CIF 工况在到达 EOS 前均有 0 次 fps 信号，表中保留全程值。

HEVC I/P 第一轮墙钟为 5.329 秒，另两轮为 3.372／3.425 秒，三轮的末次 `avgfps` 都在
68.279–69.020。HEVC B 的末次信号最多覆盖 98 帧。VP9 P2 的全尺寸 AFBC 工况三轮全程均超过 60 fps。
AVC High 10 的功能轮缺最后一个显示 PTS（1.966667 秒），停在功能轮。

主清单其余七行保持原工况边界。AVS/AVS+ 和 H.263 1080p60 缺合规样片，专用
`omxxvidvideodec` 未注册，截图将 WMV9/VC‑1、VP6、Sorenson Spark 和 AVS2 列为无正向目标。
原始清单、帧计数、每轮信号、进程墙钟和实载库见 `.qa/omx-fpsdisplay/run-q941asn4/report.tar.gz`。

## GStreamer VA-API 的 `fpsdisplaysink` 复测

2026-12-01，163 板使用已安装的 `libva-cedarc 0.1.0-13` 和 Tina 1.5.5 SDK。10 个工况使用上表同 SHA 的输入。
默认扫描时 `va` 和 `vaapi` 均注册 0 个元素。测试进程指定 `LIBVA_DRIVER_NAME=cedarc_rs`，
设置 `GST_VA_ALL_DRIVERS=1` 和 `GST_VAAPI_ALL_DRIVERS=1`，并使用私有 GStreamer registry。
各管线的末端均为 `fpsdisplaysink video-sink="filesink location=/dev/null" text-overlay=0 sync=0`。

H.264 High 和 MJPEG 各轮都达到自然 EOS，`filesink` 分别计数 150 和 300 帧，VE0 IRQ 增量为 `+150` 和 `+300`。
两路协商的是普通 `video/x-raw` NV12，实际分配器为 `VAMemory`。独立探针逐帧尝试 `GstBuffer.map(READ)`，
150 张 H.264 帧和 300 张 MJPEG 帧均无法映射。libva 记录了 `vaDeriveImage` 返回 `UNSUPPORTED_MEMORY_TYPE`
以及 `vaCreateImage` 返回 `UNIMPLEMENTED`。下列三轮数据仅保留为帧计数诊断，本批可读像素验收通过数为 0。

| 工况 | VA 元素 | EOS 帧数 | 可读像素帧 | 末次 `avgfps @帧数`（三轮） | 全程 fps（三轮） | 全程中位／最慢 |
|---|---|---:|---:|---|---|---|
| H.264 High 1080p60 | `vah264dec` | 150/150 | 0/150 | 101.710 @103／102.388 @103／101.916 @103 | 82.537／80.327／82.527 | 82.527／80.327 |
| MJPEG Baseline 1080p60 | `vajpegdec` | 300/300 | 0/300 | 110.353 @277／102.248 @258／101.692 @256 | 77.375／91.540／91.536 | 91.536／77.375 |

| 其余工况 | 实测阻断 |
|---|---|
| HEVC Main10 I/P 和 B | `vah265dec` 请求 `VA_RT_FORMAT_YUV420_10`，`vaCreateConfig` 返回 `UNSUPPORTED_RT_FORMAT`。I/P 改用 `vaapih265dec` 也交付 0 帧。 |
| VP9 P2 | 增加 `vp9parse` 后确认帧对齐、Profile 2 和真实 10-bit。`vavp9dec` 请求同一 10-bit RT format 并被拒绝。 |
| VP8 v0 | `vavp8dec` 和 `vaapivp8dec` 的 600 次 `vaEndPicture` 各自均返回 `INVALID_PARAMETER`。VE0 IRQ 不增。 |
| AVC High 10 | `vah264dec` 的输入能力未覆盖该 UHD High 10 流，管线未连通。 |
| MPEG‑4 Simple 1080p、576p 和 ASP | `vaapimpeg4dec` 到达 EOS 时均为 0 帧，未进入 `vaBeginPicture`。Simple 1080p 诊断记录了码流解析错误。 |

逐轮计数、实载库、libva 调用和读回结果见 `.qa/va-fpsdisplay/{run-6sdkv70d,run-4hmf3xf3}/report.tar.gz`。

## 纯 Rust 快速 HIL：原版 FFmpeg，无读回

A733/Cubie A7A 同一 boot，板上 `/usr/bin/ffmpeg` 7.1.5。每行以同一输入 SHA 跑三轮
`wrapped_avframe -f null`，从进程启动计至退出；不下载像素、不逐帧独立 DRM 导入。
正确性另验全尺寸线性 NV12 和 PTS `i/60`；10-bit 行核对高 8 位。各轮均收齐帧、自然 EOF。

| 工况 | 可见尺寸 | 净荷均值 / 1 秒峰值 Mbps | 功能 | FPS 中位 / 最慢 | 60 fps |
|---|---|---:|---|---:|---|
| HEVC Main10 I/P | 3840×2160 | 95.448 / 98.815 | 120/120，软件参考逐帧 SHA 一致 | **45.677 / 45.661** | 未达 |
| VP9 P2 10-bit | 3840×2160 | 45.136 / 47.950 | 120/120，软件参考逐帧 SHA 一致 | **46.577 / 45.681** | 未达 |
| VP8 v0，8-bit | 1920×1080 | 38.426 / 39.873 | 600/600，软件参考逐帧 SHA 一致 | **115.714 / 113.518** | 达到 |
| MJPEG Baseline，8-bit | 1920×1080 | 58.429 / 59.586 | 300/300，与全范围软解相比 Y/U/V 最大绝对差各 1 | **81.524 / 80.457** | 达到 |
| MPEG‑4 Simple，8-bit | 1920×1080 | 96.104 / 99.953 | 300/300，同流原装 OMX 逐帧 SHA 一致 | **97.479 / 97.452** | 越级压力流，不计规格 |

HEVC 用可选唤醒构建，复用同驱动、同 anchor 和同 boot 的独立读回记录；其余用默认构建。
本表不覆盖历史 OMX/独立 DRM 导入结果，不据此计算原厂差速或认定 Datasheet 达标。
输入 SHA、逐轮命令、日志和校验见 `.qa/pure-rust-ffmpeg-matrix-hil.z2KAnPTJ/verified.txt`。

### HEVC Debian 源产物回归：普通匹配 anchor

`0.1.0-3` 提取的普通驱动同匹配九库临时板验。Main8 3840×2160、25 fps、40 帧短片
同步解码并读回 **40/40** 可见 NV12 SHA、PTS 与软件参考一致，自然 EOF；净荷均值/峰值
**11.154/11.725 Mbps**，三轮 `-f null` 中位/最慢 **24.659/23.926 fps**，不是近规格 4K60 验收。
同历史 Main10 近百兆流独立回归 **120/120** 高 8 位 NV12 SHA、PTS、EOF，普通构建
中位/最慢 **38.357/37.745 fps**，三轮 IOVA GET/FREE/hit 都是 **80/80/40**，与上表
唤醒构建（11 槽）分列。见 `.qa/hevc-main8-main10-hil.QDyLR4dL/verified.txt`。

**`0.1.0-13` 整包安装 + 原系统 SDK：Main10 I/P 功能失败，未测速。** 163 板上安装的
arm64 主包 SHA-256 为 `40787f077f67a0ccf378d91f1944c274888bc38dee0e9fa52f2bf0d9a9c7c664`。
同一 3840×2160p60 样片（`d5f9d80d…`，120 包 / 2 秒，净荷平均／1 秒峰值
95.448／98.815 Mbps）用板上 `/usr/bin/ffmpeg` 7.1.5 做像素验收。加载日志确认使用安装目录的
驱动、普通 HEVC anchor 及九条包内链接指向的 SDK，未指定私有 SDK。FFmpeg 选中 VAAPI/NV12，
创建了解码 context，最后一条日志为首个 IDR 的 `Decode to surface 0x2`，随后进程收到
`SIGSEGV`。framehash 为 0 字节，VE0/VE2 IRQ 均未增加，不计 EOF、像素或性能通过。
本轮系统 `libfbm.so` 为 `4e62691f…`，与历史成功组合的 `711db0ea…` 不同。上文 `0.1.0-3` 的
120/120 来自纯 Rust 驱动 `c6a4c911…` 和私有 SDK anchor `ccb251f1…`，不是 `0.1.0-13` 包内
anchor `aca766a0…` 的成功记录；本机 `build/rust` 留存的 `90610f21…` 也指向旧私有路径。
这两轮不是只替换 FBM 的单变量对照。退出后模块引用为 0、无 VE 持有者，
VE0 `active`、VE2 `suspended`，暂存目录已清理。证据：`.qa/hil-stock-deb13.8N658aLB/resumed-laa_mg8d/{board.log,report.tar.gz}`。

同 boot 只读复查：12:22:12 UTC 的 audit 记录确认 `/usr/bin/ffmpeg` 的 `av:hevc:df0` 线程
收到信号 11。未找到该进程的 core 或故障 PC；板上没有 `systemd-coredump`，`core_pattern=core`，
当前 SSH 会话的 core 软限额为 0。FFmpeg 7.1.5 的 `ff_vaapi_decode_issue()` **先打印**
`Decode to surface` **再调用** `vaBeginPicture`、两次 `vaRenderPicture` 和 `vaEndPicture`；
日志只能定位到首图的提交区间，不能证明已进入 `vaEndPicture` 或某个 FBM 回调。
与 `0.1.0-3` 成功轮相比，九份 SDK 中八份 SHA 相同。两份 `libfbm.so` 自带的 DWARF 均给出
`sizeof(VideoPicture)=0x140`，49 个成员的位置一致，`FbmCreateInfo`、`VideoFbmInfo` 的大小也相同；
没有发现“把 `0x140` 当 `0x150` 读取”的证据，亦不据此认定两库行为相同。当前加载日志末尾的
两次 `libVE.so` 查找 `utils.so` 也见于同片 120/120 成功的历史私有客户端
（`.qa/hevc-ip-length4-mainline-hil.3dUDoX6X/loader.406184`）；这个现象本身无法区分成败。本次未再提交硬件。
详见同目录 `postmortem.wVQKWvn3/{kernel-window.log,fbm-dwarf.txt,fbm-create-contract.txt}`。

**一次 GDB 取栈（不计分）：故障点在厂商 HEVC 插件的 `HevcSetNewRef+0x398`。**
同 boot、同已安装主包、系统九库及原片，保持原版 FFmpeg 的像素验收参数。GDB 在
`av:hevc:df0` 线程收到 `SIGSEGV` 时停住；PC 所属文件为 `libawh265.so`（`6adc1bba…`），
文件内偏移 `0x9748`。栈从调用方到故障处为：驱动 `stream_submit` → `stream_submit_spans`
→ `DecodeVideoStream` → `VideoEngineDecode` → `H265DecoderDecode` → `HevcDecDecodeOneFrame`
→ `HevcSetNewRef`。这次证实首图已进入 CedarC 的解码调用；栈顶不在 Rust 或 FBM 库，
但不能仅凭栈顶认定是哪一方提供了错误的参考图或状态。

仅运行一次，framehash 仍为 0 字节，VE0/VE2 IRQ 均未增加。诊断器取栈后尝试传递原信号，
未记录到 FFmpeg 的终止事件，GDB 自身返回 1，不作为 FFmpeg 退出码；随后持双锁只读确认
PID 29893、TID 29895 均已消失，模块引用 0、无 VE 持有者，VE0 `active`、VE2 `suspended`，
暂存已清。本轮是故障定位，不是功能通过或测速。证据：`.qa/hevc-gdb-single-current/run-6gwv7icr/`
的 `stack.json`、`symbols.json`、`gdb.log`、`board.log` 和 `pid-after.log`。

#### HEVC Main10 元数据 ABI

同一 `libawh265.so`（`6adc1bba…`）以主 FBM 返回的 `VideoPicture` 建立当前参考图。
离线对照该 ELF 与 GDB 记录：故障指令正在重新读取这个图对象的 `pMetaData` 字段，
位于元数据清零之后、复制之前。它不是在读取 NV12 的 Y/UV 平面或 split‑10 低位尾区。

| 同一条元数据路径 | 已核对的长度 |
|---|---:|
| 原系统 `libfbm.so`（`4e62691f…`）为 `pMetaData` 申请 | 64 B |
| 历史成功的 `libfbm.so`（`711db0ea…`）为同字段申请 | 24,856 B |
| 此版 HEVC 插件使用 | 24,856 B |

两版的 `sizeof(VideoPicture)` 都是 320 B，指针位置也相同；**不同的是指针所指对象的大小**。
Tina FBM 源码按 `sizeof(struct sunxi_metadata)` 分配，AArch64 编译器对本地旧版头（未开启可选扩展）
和新版头分别得到 64 B、24,856 B，与两个已加载版本的分配请求吻合。项目的 FBM hook
返回厂商原图，只替换图像平面、物理地址和 fd，不分配或改写 `pMetaData`。

原系统组合的分配合同不足以满足插件，本次调用栈与此一致。取栈没有记录实际指针值或各次写入，
不能进一步断言具体哪一个对象被损坏。现有公开 SDK 头只给出 `void *pMetaData`，未找到容量查询。
在取得兼容库组或可靠的元数据 ABI 合同之前，不应再用这个组合提交 HEVC Main10 或测速；
这不是对所有 Main10 实现的判定。依据为上述 `run-6gwv7icr/contract.LvEzGFOk/` 的同版 ELF 离线核对及
`header-sizes.txt`；本轮未重跑板端。

**整包来源（离线核对，不是新板测）：** Tina Debian 的 A733 清单选用
`packages/arm64/libcedarc/libcedarc-dev_2.0.0_arm64.deb`。对两个发布版本直接读取 `.deb` 数据归档，
按包内路径逐文件核对 SHA-256；参照是上文 `0.1.0-3` 的 `SDK.SHA256SUMS` 和本次 163 板已核实的九库清单。

| Tina Debian 发布（提交） | 整包 SHA-256 | 与 `0.1.0-3` 成功九库相同 | 与 163 原系统九库相同 |
|---|---|---:|---:|
| 1.5.0（`57fd234`） | `229b69699184bbf7b0bade1540cc06cda50e20ccb5cd6da9f8c365d1bc1023d0` | 9/9 | 8/9，仅 FBM 不同 |
| 1.5.5（`bfb6926`） | `8e078315e61fb261237f08c32506f88f26fb7f5730afef0aad1d10d92757d698` | 9/9 | 8/9，仅 FBM 不同 |

两份包的 Debian 包名、版本、架构都是 `libcedarc-dev-2.0.0-arm64`、`1.0.7`、`arm64`。
本地 Cubie A7A `rootfs_def` 的 `first-boot/2` 暂存包与 1.5.0 整包相同；这不说明 163 安装了它。
两份包的 HEVC 九库相同，不能把下面的通过归因于 1.5.0 → 1.5.5 的版本升级。

**`0.1.0-13` + Tina 1.5.5 九库：同片 Main10 I/P 功能通过，未测速。** 163 板同一 boot、
同一已安装驱动（`4b6983aa…`）和普通 anchor（`aca766a0…`），保留原版 FFmpeg 7.1.5、片源和
`/etc/cedarc.conf`。仅在测试进程的独立挂载命名空间内只读使用从 1.5.5 整包解出的九库；
外侧同时核实系统 FBM 仍为 `4e62691f…`，内侧为 `711db0ea…`。FFmpeg 的加载日志与 SHA
确认使用包内驱动、anchor 和候选九库。与系统 SDK 失败轮相比，九库中仅 FBM 的文件内容不同。

原片 120 包全部解出，零解码错误，自然 EOF，FFmpeg 退出 0。3840×2160 的 NV12
每帧均为 12,441,600 B，120/120 个逐帧 SHA-256 与 `>>2` 高 8 位参考一致；输出 PTS/DTS
与源逐帧相符（`0/60` 至 `119/60`）。VE0/VE2 IRQ 增量 `+120/+0`，IOVA GET/FREE/hit
为 `92/92/28`，释放错误 0。退出后无 VE 持有者、模块引用 0，系统九库及配置不变、暂存已清；
未安装 SDK、未改设备 ACL。此结果不覆盖板上默认 SDK、B 帧或 UHD60 吞吐。
证据：`.qa/hevc-sdk155-isolated/run-rdsfazuw/` 的 `board.log`、`ssh.rc`、`report.tar.gz`
（逐帧 SHA、原始时间戳、加载日志及 `metrics.json`）。

**Tina 1.5.5 整包重装为系统 SDK 后复测：功能通过，未达 UHD60。** 同一 boot 仅用 `dpkg -i` 重装上述
arm64 SDK，除保留的 `/etc/cedarc.conf` 外，其余 44 个文件逐项匹配整包；Mesa 包版本和配置文件均未改变。
FFmpeg 在系统挂载命名空间实载 `0.1.0-13` 驱动、普通 anchor 和九库。独立像素轮确认同片
120/120 帧全尺寸 NV12 SHA、原始 PTS/DTS 和自然 EOF。无读回 `wrapped_avframe -f null` 从启动到退出三轮
**47.600／47.582／48.536 fps**，中位 **47.600**、最慢 **47.582 fps**；四轮均 rc0，每轮 VE0/VE2 IRQ `+120/+0`。
退出后无 VE 持有者、模块引用为 0，暂存已清。证据：`.qa/hevc-dpkg155-system/run-nohlb150/{board.log,report.tar.gz,ssh.rc}`。

### Tina 1.5.5 系统 SDK 的原装 OMX Main10 I/P

163 板用同一 Main10 I/P 样片（`d5f9d80d…`、120 帧／2 秒、95.448／98.815 Mbps）测试系统 GStreamer
`1.26.2-2` 和 Allwinner gst-omx `1.18.3-1.1`。用进程私有的 `GST_OMX_CONFIG_DIR` 读取板上
`gstomx-allwinner.conf`，显式选择 `qtdemux → h265parse → omxhevcvideodec`。
`fakesink` 和独立 `appsink` 读回各交付 **120/120** 帧，PTS 对应 `i/60`、自然 EOS，每轮 VE0/VE2
IRQ `+120/+0`。缓冲是单对象 3840×2176 的 YV12 DMA-BUF，标有 `10bit=1`，实际裁剪为
`(0, 0, 3840, 2160)`。按实际平面步长和偏移读出的可见高 8 位像素 **120/120** 帧与软件参考一致。
证据见 `.qa/hevc-omx-stock-current/{run-8zy77z7u,run-u09tg__e}/report.tar.gz`。

同一 boot、同一片源和库组下，原装 OMX 输出到 `fakesink sync=false`。每轮从 Python/GStreamer
进程启动计至退出，包含自然 EOS 和管线切换到 NULL。每轮交付 120 帧，丢弃计数为 0，
VE0/VE2 IRQ 增量为 `+120/+0`，进程退出码为 0。

| 轮次 | 进程墙钟（秒） | fps |
|---|---:|---:|
| 1 | 3.370560 | 35.602 |
| 2 | 3.322616 | 36.116 |
| 3 | 3.371036 | 35.597 |

中位 **35.602 fps**、最慢 **35.597 fps**，低于 UHD60 目标。
实载库、计数和墙钟见 `.qa/hevc-omx-stock-current/run-l7np68jb/report.tar.gz`。

### 0.1.0-4：近百兆 Main8 与标准 ASP

同一 boot、同一原版 FFmpeg 7.1.5，先独立读回全尺寸 NV12，再各跑三轮
`wrapped_avframe -f null`，从启动计到退出。两工况均为 8-bit 4:2:0、I/P、标称 60 fps，
全轮收齐帧并自然 EOF。

| 工况 | 可见尺寸 / 帧数 / 时长 | 净荷均值 / 1 秒峰值 Mbps | 独立读回 | fps 中位 / 最慢 |
|---|---|---:|---|---:|
| HEVC Main 8-bit、High tier L5.2 | 3840×2160，120/120，2 s | 95.634 / 99.146 | NV12 SHA 同软件，PTS `i/60` | **32.596 / 32.147**，未达 60 |
| MPEG‑4 真 ASP 越级压力片 | 1920×1080，300/300，5 s | 95.799 / 97.825 | NV12 SHA 同流通用原装 OMX，原包 PTS 全缺 | **86.240 / 84.991**，不计 L5 合规 |

ASP 实际输出 `1…300 @ 1/60` 不当作源 PTS。旧原装 OMX 中位 99.177 fps 用的是独立
PRIME 消费，不与本表换算差速。Main8 也不代替截图的 10-bit HEVC 行。源 SHA、三轮
原始数据和清理尾账见 `.qa/main8-asp-stock-ffmpeg-hil.qpO4bdY2/verified.txt`。

### 0.1.0-6：Main8 等待分段与轮询对照

同一近百兆源，原版 FFmpeg 单轮分段、不计分。锁内 End 2721.947 ms，SDK `DecodeVideoStream`
1629.130 ms、299 次空等待 619.905 ms、IOVA map/reap 392.198 ms、显示取还 1.564 ms。
SDK 墙钟含其内部 FBM 操作，不等于 VE 忙时；本驱动归还钩子是嵌套子段，不重复相加。

据此试验 Main8 首个空等待内提前探测一次，未完成保留原 2 ms 期限和 64 次常规机会。
两版独立读回各 **120/120**、全尺寸 NV12 SHA 和 PTS `i/60`，自然 EOF；同库、
同源的三对无探针 `-f null` 中位／最慢从 **34.490/31.755** 到 **34.008/33.056 fps**。
候选三对中两对更慢，不合入；两版未达 60。见 `.qa/hevc-main8-end-phases.MZSkJ0VZ/verified.txt`
与同目录 `poll-pair/verified.txt`。

### Main8：4 槽映射复用 A/B 与 0.1.0-7

同一近百兆 Main8 I/P 源（3840×2160p60、120 帧/2 秒、95.634288／99.145784 Mbps）。
逐 AU 取证确认 11 个 DMA-BUF、109 次 SDK 和显示双归还且 FREE 后同 backing 再 GET；
尾部 reset 后的 3 次 FREE 不计重复。两版独立读回各 **120/120** 全尺寸 NV12 SHA 与软解一致，
原包及输出 PTS `i/60`、自然 EOF。

| 配置 | 交错三对 `-f null` fps | 中位／最慢 fps |
|---|---:|---:|
| A 正式 `0.1.0-6` | 33.061／29.761／34.009 | **33.061／29.761** |
| B 隔离 4 槽候选 | 36.048／35.513／34.987 | **35.513／34.987** |

三对均从启动计至退出、无读回或探针输出，B 三对均快，中位 **+7.42%**，未达 UHD60。
独立非计分 GET/FREE/hit 为 **120/120/0 → 80/80/40**，释放零错。结论仅适用于
本片，不算原厂差速。已原样纳入 `0.1.0-7`；提取的包内驱动与实板 B 逐字节一致，未重跑
硬解或在板上安装整包。详见 `.qa/hevc-main8-ownership.Amj1bJG2/release-0.1.0-7.txt`。

四槽版另在当前 boot 做**一次不计分**的 End 分段，同片原版 FFmpeg 120/120、PTS `i/60`、
自然 EOF，无像素读回。锁内累计 **2625.285 ms**：SDK **1634.864 ms**，303 次
`NO_BITSTREAM` 后的显式等待 **627.968 ms**（两项共 **86.19%**），map/reap **273.494 ms**。
GET/FREE/hit **80/80/40**、零释放错；VE 映射调用与本驱动 FBM 钩子为嵌套耗时，不另加总。
不把 SDK 墙钟当 VE 忙时，也未证明可删等待；未改生产或跨 boot 比速。
见 `.qa/hevc-main8-reuse-end-phases.V7LZbrSc/verified.txt`。

同 SHA CedarC 离线定位：Main8 的帧式 SBM 请求返回 NULL 时，匹配 HEVC 的 `New` 请求
路径回 `NO_BITSTREAM`；正常持锁的空队列谓词是帧 unread 为 0，不是压缩块未提交或 VE
等待。当前 Annex B 尾 AUD 有同 AU 封帧路径（不靠后继 AU／EOS），但公开帧数把压缩块
与已发布帧相加，不能获知当前 AU 可取。无该片有效帧发布与等待的对齐记录，未改策略、
未建候选或重跑。见 `.qa/hevc-main8-no-bitstream-offline.W23S4In3/readiness.md`。

随后保持策略不变，仅用原版 FFmpeg 同片做一次发布区间取证：120/120、PTS `i/60`、
自然 EOF；按实际 VCL 环范围核对 **120/120** 有效发布，含 11 个 VCL 跨环。268 次
rc5 后休眠 **558.352 ms**，其中发布后仍在休眠的区间为 **141.671–141.864 ms**；
未见发布结束后才发起的 rc5。只证本轮时序，不是可安全删除的成本或吞吐，不建优化
候选。见 `.qa/hevc-main8-publication.WBjrotxQY/verified.txt`。

同账本离线复算，**79/118 个 P** 在第二次或更晚的休眠窗发布。现有 Main10 的首窗
逻辑覆盖不了这些事件。匹配 SDK 在解码前消费帧队列项，`NO_FRAME_BUFFER (4)` 在 FBM
取面失败时返回，早于本 AU 的 VE 提交，且可留在持帧状态。部分 `OK (0)` 路径会 flush
条目或清参考。提前调用后保留原 AU 与常规机会
的契约未证，Main8 未通过唤醒候选准入。见 `.qa/hevc-main8-notification-offline.vzQ7dnYj/audit.md`。

### Main8 四字节 NAL 长度前缀

同片做分帧单变量 A/B。A 用 Annex B 加尾 AUD，B 用四字节长度 AU，两臂均使用四槽及原重试策略。
板上原版 FFmpeg 两组各 **120/120** 全尺寸 NV12 与软解逐帧一致，PTS `i/60`、自然 EOF。
三对 `-f null` 启动至退出，中位／最慢由 **33.522／33.075** 到 **41.722／41.711 fps**，
中位 **+24.46%**，最慢未达 60。结果覆盖同一隔离驱动和这一 Main8 工况。
见 `.qa/hevc-main8-length4-offline.l2c9olfL/verified.md`。

本地 `0.1.0-8` 随包提供该显式实验开关。Trixie arm64 完整构建与 `rust-check` 通过，
包内驱动的装载内容等同板验驱动。见 `.qa/hevc-main8-length4-offline.l2c9olfL/release-0.1.0-8.md`。

同版隔离探针在同一 boot 交错测了两对，两种分帧各轮均交付 120/120，原 PTS、DTS 和自然 EOF 通过。
length4 将 `NO_BITSTREAM` 从 282／314 次降为 119／125 次，显式等待减少 **337.460／393.775 ms**，
占同对 `vaEndPicture` 差值 **89.56%／91.02%**。SDK 调用累计约 1.62 秒，四轮均为
80 GET／80 FREE／40 hit。诊断结果含探针和日志开销。见
`.qa/hevc-main8-length4-offline.l2c9olfL/phases/verified.md`。

### 0.1.0-4：Main10 普通／唤醒同片 A/B

同一板、boot、九库、原版 FFmpeg 7.1.5，同一真 Main10 10-bit 4:2:0 I/P：
3840×2160p60、120 帧、2 秒，净荷均值／1 秒峰值 **95.448／98.815 Mbps**。
两版各自独立读回 **120/120** 全尺寸 NV12，SHA 与同源软件高 8 位（`>>2`）一致，
原包及输出 PTS 均为 `i/60`，自然 EOF。

| 配置 | 三对 `-f null` fps（AB／BA／AB） | 中位／最慢 fps | 三轮各自 IOVA GET／FREE／hit |
|---|---|---|---|
| A 普通，最多 4 个已归还空闲映射 | 37.157／38.983／38.978 | **38.978／37.157** | 80／80／40 |
| B 可选唤醒，合格上下文最多 11 个已归还空闲映射 | 47.498／47.512／45.697 | **47.498／45.697** | 11／11／109 |

六轮均启动至退出、无读回、120/120 自然 EOF、无 IOVA 释放错误。B 三对均快，中位
**+21.86%**，两版均未达 60。结果是整配置对比，不拆分唤醒和缓存贡献，不与旧 OMX/Tina
或历史独立 PRIME 比速。见 `.qa/hevc-main10-stock-pair.PtEUB4Nw/verified.txt`。

### 0.1.0-5：VP9 P2 空闲映射诊断

同源 UHD60 P2 10-bit 120 帧（45.136／47.950 Mbps）在原版 FFmpeg 再验 **120/120**
全尺寸高 8 位 NV12、PTS `i/60` 与自然 EOF。另单开退出计数，三轮 `-f null`
GET/FREE/hit 都是 **77/77/43**，释放无错。进程窗比 FFmpeg `bench rtime`
长 **0.419–0.437 s**，不能把差值全归给驱动或把内窗当稳态。
这证明当前有反复映射，不是提速或 UHD60 达标；见 `.qa/vp9-p2-ffmpeg-iova.GTOxGBcd/verified.txt`。

### 0.1.0-6：VP9 P2 空闲映射 4／11 槽同片 A/B

同一原版 FFmpeg、库、anchor、输入与 boot，仅改变空闲映射上限。两组独立读回各 **120/120**
全尺寸 NV12 高 8 位 SHA、PTS `i/60`、自然 EOF；同源 45.136／47.950 Mbps。

| 配置 | 三对 `-f null` fps（AB／BA／AB） | 中位／最慢 fps |
|---|---|---|
| A：4 槽 | 45.751／46.585／44.833 | **45.751／44.833** |
| B：11 槽 | 51.589／51.611／52.732 | **51.611／51.589** |

启动至退出、无读回或计数。B 三对均快，中位 **+12.81%**，仍未达 60。另跑的无读回
GET/FREE/hit 从 A 前一诊断批的 77/77/43 到 B 12/12/108，均无释放错误。
不改变 backing、归还条件或输出布局，不算原厂差速。`0.1.0-6` 中对应 ELF 与 B 逐字节同；
见 `.qa/vp9-p2-ffmpeg-iova.GTOxGBcd/cap-pair/verified.txt`。

### 0.1.0-7：VP9 P2 包直拷贝 VA 启停诊断

同一 VP9 P2 120 包样片，原版 FFmpeg 两组均打开同一 DRM，只有 B 初始化 VA，均用
`-c:v copy`。独立核对两组逐包 SHA、长度、PTS/DTS `i/60` 和自然 EOF；VE0/VE2 均无增量。
三对 `-f null` 启动至退出的 B−A 为 **+43.975／+123.480／+15.469 ms**，配对中位
**+43.975 ms**。该值包含额外 VA 设备加载、校验与退出，不含解码上下文和建面；不记作硬解吞吐，
也不直接从旧解码进程窗减除。见 `.qa/vp9-p2-va-init-copy.82Z3xnha/verified.txt`。

### 0.1.0-7：VP9 P2 硬解上下文、建面与 AU 分段

同片原版 FFmpeg 单次 `wrapped_avframe -f null`，120/120、原包及输出 PTS `i/60`、
自然 EOF。创建 VA 解码上下文 **3.830 ms**、12 个表面登记 **0.110 ms**，实际延迟至
Begin 的 12 次首用 DMA-BUF 分配合计 **31.060 ms**。首 AU 的 Begin→End 为 **99.517 ms**
（SDK 调用 94.497 ms）；后 119 AU 中位／最慢 **13.739／18.951 ms**。
SDK 占后续 End 累计 **96.34%**，6 次调用本身超过 16.667 ms，下一优化优先查 SDK 等待慢尾。
嵌套时间不相加、SDK 墙钟不是 VE 忙时。单轮探针不计分，见
`.qa/vp9-p2-stock-au-phases.tak2HEm3/verified.txt`。

### 0.1.0-7：VP9 P2 逐 AU 的 VE 等待诊断

同片原版 FFmpeg 单轮实际硬解 **120/120**，源／输出 PTS `i/60`、自然 EOF。按真实 TID
和时窗把 SDK 调用与 `WAIT_VE_DE` 配对，每 AU 一次等待、返回均 `1`。首 AU 的 SDK／等待／
其余分别 **123.350／11.700／111.650 ms**；后 119 AU 对应中位 **15.200／11.826／2.820 ms**。
等待占后续 SDK 累计 **79.03%**，未发现冗余等待，未开 A/B。ptrace 单轮不计分；
等待不是 VE 忙时，差额也不是纯 CPU 时间。见 `.qa/vp9-p2-stock-ve-wait.MR8VAvGg/verified.txt`。

### 0.1.0-7：VP9 P2 首 AU 的 SDK 资源与收尾

同片原版 FFmpeg 单轮 120/120、源／输出 PTS `i/60`、自然 EOF。观察器与实际 VE 等待
按同 TID、时窗配对，首 AU SDK 墙钟 **91.391 ms**：首次 ASIC／FBM 资源初始化 **75.913 ms**、
其余提交前处理 **2.775 ms**、提交／等待衔接 **0.072 ms**、等待 **11.716 ms**、收尾 **0.915 ms**。
初始化占同轮非等待时间 **95.28%**，主要为 `Vp9CreateFbmBuffer`，整片只调用一次。
未证明资源可省，未做 A/B。带观察器单轮不计分、不和旧 SDK 耗时跨轮相减。见
`.qa/vp9-p2-first-au-attribution.Skm0dXsc/verified.txt`。

### VP9 P2：首 AU FBM 分配及归还归属

同片原版 FFmpeg 单次硬解 **120/120**、PTS `i/60`、自然 EOF。首 AU 的 **13 个 SDK FBM 槽**
全被请求；观察的 120 次输出、354 次参考配置和 120 对显示取还均使用绑定后的 **12 个 VA backing**。
117 次 SDK 普通归还恢复原描述符；末 3 次只在销毁阶段观察到恢复及释放，不计普通归还或复用。
13 个原 fd 均在销毁阶段解除。原 runner 的尾部所有权 HOLD 保留，已离线核同对象、锁内清暂存，
未重跑。原 fd 仍是绑定与恢复合同的一部分，未证实可删，不做 A/B。见
`.qa/vp9-p2-fbm-ownership.qv7Bg3M4/verified.txt`。

### VP9 P2：外部 FBM 注册的离线结论

匹配 CedarC 在首 AU 建 FBM 前没有注册目标；GPU 分支可以跳过 picture backing 分配，但注册不补
`nLower2BitBufSize`、`nBufSize`，空池生成的描述符不能通过现行 P2 布局检查。SDK 的注册、
归还与销毁还有自己的 IOVA GET/FREE，未证与现行同 VE handle 的清退顺序兼容。
因此不替换既有池，不建候选、不上板、不计分。见
`.qa/vp9-p2-external-fbm-offline.3mAp4JFQ/external-fbm-blocked.md`。

### 0.1.0-11：VP9 P2 进程启停分段

同源原版 FFmpeg 两轮各 **120/120**，到达自然 EOF。资格轮验证原包和输出 PTS、实载库命名空间。
分段轮记录同一单调时钟上的应用和驱动事件，启动至退出 **2186.804 ms**。
其中驱动入口前 **295.709 ms**，能力探测 **37.241 ms**，首个 End **97.861 ms**，
上下文销毁 **34.405 ms**，`vaTerminate` **0.006 ms**。在这轮的两秒目标窗中，
初始化与上下文销毁合计 **71.669 ms**，所需缩短时间为 **186.804 ms**。
分段轮单独记录。见 `.qa/vp9-p2-init-exit.seg9bUOw/verified.md`。

同源后续取证将父进程、glibc 加载、FFmpeg 和 VA 驱动事件对到 `CLOCK_MONOTONIC`。
两轮启动到驱动入口为 **302.787／289.389 ms**。启动至 loader 的 `la_preinit`
占 **199.875／185.686 ms**，`avformat_find_stream_info` 占 **91.261／92.098 ms**。
DRM 节点打开约 **0.04 ms**，`vaInitialize` 入口至驱动入口约 **9.2 ms**。
五轮各 120/120 自然 EOF。见 `.qa/vp9-p2-startup-audit.na7vwviV/verified.md`。

对固定的同一 IVF，原版 FFmpeg 在 `-i` 前加 `-nofind_stream_info` 可跳过这一段。
独立读回两组各 **120/120**，全尺寸高 8 位 NV12 SHA 与同源软件一致，输入和输出 PTS/DTS `i/60`，
自然 EOF。三对无读回中位／最慢由 **54.555／54.296** 到 **56.199／55.716 fps**，
最慢轮仍低于 60 fps。见 `.qa/vp9-p2-startup-audit.na7vwviV/skip-info/accounted.txt`。

同一 IVF 保持 `-nofind_stream_info`，用 `CLOCK_MONOTONIC` 对齐每帧的 VE0 IRQ、
`WAIT_VE_DE`、`VeWaitInterrupt` 返回和公开 `vaEndPicture`。原版 FFmpeg 120/120，原时间轴
与自然 EOF 通过，120 帧完整配对且丢样为 0。IRQ 至 SDK 等待返回 p50／p95／最大为
**68.792／199.958／230.958 µs**，累计 **10.902 ms**。其中唤醒至目标线程切入的上界
累计 **5.283 ms**，SDK 等待返回至 VA 返回另占 **18.402 ms**。相比既有最慢轮的
**153.797 ms** 差距，缩短唤醒的余量有限。见 `.qa/vp9-p2-irq-latency.m8d6Voco/verified.md`。

### VP9 P2 的实际提交与输入解码线程

同片逐帧对齐 SDK 入口、VE 寄存器启动写入和完成 IRQ，原版 FFmpeg **120/120**，原 PTS/DTS
与自然 EOF，通过 120 对配对且丢样为 0。首 AU 的 SDK 入口至写入为 **81.692–81.699 ms**。
后 119 帧该段累计 **124.663–127.694 ms**，单独启动函数 `Vp9AsicRun` 入口至写入累计
**3.154–6.185 ms**。写入至 IRQ 累计 **1323.587–1326.618 ms**，含硬件执行和中断递送。
九个输入线程轮流调用 `vaEndPicture`，119 个相邻调用之间的墙钟间隔总计 **197.482 ms**。

两组保持 `-nofind_stream_info`，B 仅在 `-i` 前增加输入选项 `-threads:v 1`。同一隔离驱动
两组各 **120/120** 全尺寸 NV12 高 8 位 SHA 与软件 `>>2` 一致，原 PTS/DTS 和自然 EOF
通过。三对 `wrapped_avframe -f null` 从启动计至退出，中位／最慢由 **56.845／56.542**
升至 **63.414／63.328 fps**，三对分别节省 **217.175／216.085／241.841 ms**。
差值包括线程配置对整个 FFmpeg 进程的影响。逐帧、功能和吞吐原始数据见
`.qa/vp9-p2-submit-latency.k3Rqj4s3/verified.md`。

用 `0.1.0-11` arm64 包内驱动和 anchor 对同片复验。两组各 **120/120** 高 8 位 NV12 SHA、
原 PTS/DTS `i/60` 和自然 EOF，核对实际 SDK 路径及命名空间。三对 `wrapped_avframe -f null`
中位／最慢由 **55.769／55.463** 达到 **60.800／60.572 fps**，三对分别节省
**174.279／170.636／221.339 ms**。单输入线程最慢 **1.981098 s**，较两秒预算留 **18.902 ms**。
这组结果覆盖 3840×2160p60、VP9 P2 10-bit、120 帧、**45.135784／47.949800 Mbps** 的固定 IVF。
逐轮证据见 `.qa/vp9-p2-submit-latency.k3Rqj4s3/release-thread-pair/accounted.txt`。

### 原装 OMX VP9 P2 的缩放与全尺寸 AFBC

同一 IVF 的输入始终为 3840×2160。原装 VP9 组件在 YV12 输出、宽高分别超过 1920 和
1088、AFBC 关闭时，独立于 `/etc/cedarc.conf` 的全局开关将横纵缩放指数设为 1。默认 arm
的 `InitializeVideoDecoder` 实收 `1/1/1`，120 个 SDK 缓冲均为存储 1920×1088、可见
1920×1080、8-bit YV12。

仅给原装进程添加 `AW_AFBC_MODE=1`，同一接口实收 `0/0/0`。120 个 SDK 缓冲均为存储
3840×2176、可见 **3840×2160**、10-bit AFBC，输出 caps 同时标明 `afbc=1` 与 `10bit=1`。
两组的原包入端口、非空出端口回调、SDK 与 sink 逐帧时间戳全部对齐，sink PTS 为
`floor(i × 10^9 / 60)` ns，均自然 EOS 后进入 NULL。AFBC 资格覆盖几何、布局和时间轴。
见 `.qa/vp9-p2-stock-omx-size.cYlwZvQs/verified.md`。

两端以各自原生硬件帧直接空消费，计时统一使用进程启动至退出。原版 FFmpeg 使用
`wrapped_avframe -f null`，原装 OMX 使用无时钟节流的 GStreamer `fakesink`。
无探针复核按 VA／OMX、OMX／VA、VA／OMX 交错三对，每轮 **120/120** 且自然结束。

| 实际输出 | 逐轮 fps | 中位／最慢 fps |
|---|---|---|
| `0.1.0-11` 原版 FFmpeg，高 8 位线性 NV12 | 60.667／55.219／56.694 | **56.694／55.219** |
| 原装 OMX，10-bit AFBC | 53.334／51.917／53.290 | **53.290／51.917** |

两路最慢均低于 60 fps。首批 OMX 计时曾自然 EOS 但仅交付 119 帧，原 HOLD 保留。
两轮额外取证均收齐 120 帧，未定位缺帧位置。同布局的原厂差速和 AFBC 逐帧像素对照待补。
见 `.qa/vp9-p2-stock-omx-size.cYlwZvQs/pair/accounted.txt`。

<details><summary>截图原列：profile、最大码率和元素名</summary>

| 格式 | 截图 Profile | 目标输入与速率 | Max Bit Rate | 截图 GStreamer 元素 | 本项目边界 |
|---|---|---|---:|---|---|
| H.265/HEVC | MP/L5.2 | 4K，60 fps，10-bit | 100 Mbps | `omxh265videodec` | 需真 10-bit HEVC（常规 4:2:0 为 Main10）；当前板端系统插件/FBM 组合未开放 |
| H.264/AVC | BP/MP/HP/Level5.1 | 4K，30 fps，10-bit | 60 Mbps | `omxh264videodec` | 与标准 AVC BP/MP/High 的 8-bit 范围不一致；8-bit 单列，不算完成 10-bit 行 |
| VP9 | Profile 2 | 4K，60 fps，10-bit | 50 Mbps | `omxvp9videodec` | 需真实 P2 10-bit；现有 P0 测试不能替代 |
| VP8 | N/A | 1080p，60 fps | 40 Mbps | `omxvp8videodec` | v0 已按接近码率上限的真实样片重测，VA 600/600 帧像素正确，三次最低 123.83 fps；见下节 |
| AVS/AVS+ | JiZhun | 1080p，60 fps | 30 Mbps | `omxavsvideodec` | libva 2.22 无对应标准 VA profile；不纳入 VA 对等覆盖 |
| MPEG1 | MP/HL（照图） | 1080p，60 fps | 100 Mbps | `omxmpeg1videodec` | 无独立标准 MPEG‑1 VA profile，不拿 MPEG‑2 冒充 |
| MPEG2 | MP/HL | 1080p，60 fps | 100 Mbps | `omxmpeg2videodec` | 小图 MPEG‑2 Simple 独立 I 帧不等于 Main/High Level |
| MPEG4 | SP/ASP L5 | 1080p，60 fps | 100 Mbps | `omxmpeg4videodec` | Simple 限 176×144 / 1920×1080，ASP 限 1920×1080，均为 8-bit 逐行单包 I/P；ASP 原版 FFmpeg 已匹配同流 OMX 像素，越级压力片不证明 L5 合规性能 |
| XVID | N/A | 1080p，60 fps | 100 Mbps | `omxxvidvideodec` | 单列；内部选用名为 XVID 的插件不等于已验 XVID 性能行 |
| H.263 | BP | 1080p，60 fps | 100 Mbps | `omxh263videodec` | 标准 VA 路径未开放 |
| MJPEG | N/A | 1080p，60 fps | 60 Mbps | `omxmjpegvideodec` | 需连续运动 JPEG；小尺寸 JPEG 单拍或编码速度不计入 |
| WMV9/VC‑1、VP6、Sorenson Spark、AVS2 | — | 不支持 | 不支持 | 不支持 | 按截图不设正向通过目标；手册另有硬件描述，不改写此列 |

</details>

### 板端成绩、已备输入和缺口（15 行）

**11 个正向目标中，原装 OMX 实际执行 7 行：6 行收到全部预期帧，1 行少帧，4 行跳过；
另有 3 个降规格对照收齐帧。** 所有 10 条实际管线都自然 EOS，无超时、无软件回退。
这不是 6 行通过截图验收：其中 3 行是压力流，VP9 没输出 UHD。
历史独立 DRM 导入口径中，Rust VA 的 **3/11（VP8、MJPEG、VP9 P2）** 在接近截图码率时输出全尺寸且三轮均超过 60 fps。
其中 VP8、MJPEG 完成了**同一输入、每帧独立 DRM 导入、双方各三轮**，框架和输出格式仍有差别。
OMX 的 VP9 分辨率及消费路径均不同，不与 Rust VA 直接比较速度。
这里的 11 保留截图的正向行数，不是 VA 开发分母。按标准 VA‑API 的交集继续对标时，
MPEG‑1 和 AVS/AVS+ 没有对应的独立 profile，留作原厂记录，不开发私有 VA profile。
XVID 可按 MPEG‑4 ASP 评估，H.263 Baseline、AVC High 10 也有 VA 枚举；
它们没实现或没合规测试流，不能列为“API 不支持”。4 个截图“不支持”项不设正向目标。
MPEG‑4 Simple 已过同流 OMX 像素；优化后同口径中位略高于原装，三轮均过 60。
该压力流仍不计入上述 3 个合规测点。

输入列的数字均为**视频包净荷平均 / 实测 1 秒滑窗峰值（Mbps）**，不是解码速度。
三份 UHD 片均为 3840×2160、真 10-bit 4:2:0、2 秒；可用于探测，不足以证明长时间稳态。
其余“1080p60”输入均为可见 1920×1080。**待测**表示未执行该硬解，不代表 0 fps。

| 截图行 | 已核对输入 | Rust VA | 板上原装 OMX |
|---|---|---|---|
| HEVC | UHD60 Main10 L5.2 High tier，120 帧，**98.401 / 99.159** | 使用原片重排参数的私有 VA 实验：**3840×2160，120/120，33.353 fps**（三轮独立 DRM 导入中位）。已交付帧均精确匹配，未达 60；主线仅提供需匹配 SDK 的 Main10 I/P | `omxhevcvideodec` 已注册，系统不匹配组合未重放；私有配套库无设备预检崩溃，尚无实际解码成绩。 |
| AVC | UHD30 High 10 L5.1，60 帧，**54.592 / 59.232** | 私有离线转译保留 60/60 VCL 且原生 10-bit 严格软解显示序 SHA 一致；High 10 VLD 仍未开放，未测 VA 硬解。私有 CB 8-bit 4K 结果单列 | 关闭自动缩放后协商 **3840×2176**，CropMeta 声明 3840×2160，**59/60**；同对象抽样不通过，未测速。旧配置下是 1920×1088、59/60；末帧根因未知。 |
| VP9 | UHD60 P2，120 帧，**45.136 / 47.950** | 单缓冲加 IOVA 复用 **3840×2160，120/120，63.766 fps**（三轮独立导入中位，最慢 62.758）。可见 NV12 像素逐帧精确匹配软件 `>>2` | 关闭系统自动缩放后 **1920×1088，120/120，59.972 fps**，仍不是 UHD；旧配置下两轮 57.688 / 60.197 fps，输出同样为 YV12 DMA-BUF 1920×1088。 |
| VP8 | 1080p60 v0，600 帧，**38.426 / 39.873** | **125.90 fps**（三轮独立导入中位），600/600 可见 NV12 帧匹配 | 三轮独立 DRM 导入中位 **131.38 fps**，均 600/600、自然 EOS。`fakesink` 另测 133.305 fps，不混入中位数。 |
| AVS/AVS+ | **无合规目标流**。JiZhun 1080p60 超级别；AVS+ 广播类 6.0.3 是另一 profile，缺样片。已有 AVS1 1080p30 诊断流 7.443 / 8.392，不作像素真值 | 无对应标准 VA profile | `omxavsvideodec` 已注册，目标未测；不以 1080i60、p30 或 AVS2 代替。 |
| MPEG1 | 1080p60 非受限 MPEG‑1，300 帧，**92.716 / 100.225**；无 MP/HL，DTS 峰值略超 100 | 无独立 MPEG‑1 VA profile | **300/300，105.576 fps**；非受限压力流，不作为 MP/HL 验收。 |
| MPEG2 | 1080p60 Main@HL 信令，300 帧，**95.705 / 101.525**；1080p30 对照 72.629 / 77.170 | 同文件强制 VA：查完 profile 后初始化失败，未创建 VA config；0 帧，无 fps | 压力流 **300/300，103.110 fps**；超 MP@HL 的样本速率和码率。p30 对照 180/180，91.373 fps。 |
| MPEG4 | 1080p60 SP L5 信令，300 帧，**96.104 / 99.953**；576p25 SP 对照 4.610 / 5.890 | 优化后 **1920×1080、300/300 可见像素与 OMX 精确一致**。同口径端到端三轮中位 **100.145 fps**、最慢 96.377 | 同压力流 **300/300**，CropMeta 可见 **1920×1080**；同口径中位 **99.065 fps**、最慢 77.414。历史 `fakesink` 128.142 fps 另计；576p25 对照 150/150，442.543 fps。 |
| XVID | 真 `libxvid`/XVID，1080p60 ASP L5 信令，300 帧，**95.799 / 97.825**；越级，实际只有 I/P，另有 576p25 的 B 帧片 | 私有真 ASP 单主 NV12，**1920×1080、300/300** 顺序 SHA 与通用 OMX 同；同外边界中位 **88.380 fps**、最慢 86.497 | 专用 `omxxvidvideodec` **未注册**。通用 `omxmpeg4videodec` 同片 **1920×1080、300/300**，中位 **99.177 fps**、最慢 98.521，不记作专用 factory 成绩。 |
| H.263 | **无目标流**。标准 Baseline 短头不能表示 1920×1080；仅 CIF 约 29.97 fps，1.333 / 1.913 | 未开放 H.263 VLD | `omxh263videodec` 的 CIF 对照 **180/180，548.555 fps**，不是 1080p 结果。 |
| MJPEG | 1080p60 Baseline 4:2:0，300 帧，**58.429 / 59.586** | **1920×1080 @ 88.848 fps**（三轮独立导入中位），全片 300/300 帧、Y/U/V 对软件参考各自最大差 1 | `omxmjpegvideodec` **1920×1080 @ 103.396 fps**（三轮独立导入中位）；可见裁剪实读 1920×1080，YV12 缓冲区 1920×1088。`fakesink` 单测 106.018 fps。 |
| WMV9/VC‑1 | 截图不设正向目标 | 无本驱动 VLD 成绩 | 无对应已注册 factory；未测速。 |
| VP6 | 同上 | 无本驱动 VLD 成绩 | 配置项的 GType 无效，未注册；未测速。 |
| Sorenson Spark | 同上 | 无本驱动 VLD 成绩 | 配置项的 GType 无效，未注册；未测速。 |
| AVS2 | 同上 | 无本驱动 VLD 成绩 | 无专用 factory；AVS1 元素不计；未测速。 |

**AVS 输入边界：** JiZhun HD 级限 244,800 MB/s，而 1920×1080p60 需要 489,600 MB/s，
也正是现存 `libxavs` 试片的越级报告。60 场/s 的隔行不能当 60 帧/s 的逐行。
[GY/T 257.1‑2012](https://www.nrta.gov.cn/art/2020/5/11/art_3715_51106.html) 附录 B 表
B.1/B.2/B.8 的 AVS+ 广播类 6.0.3（`profile_id=0x48`、`level_id=0x44`）容量可以覆盖目标，
但不能重标 JiZhun 码流代替；尚无可核合法样片或生成器。保留截图原行和性能分母。

**板端注册与实际解码分开验证。** 用 fresh registry 按默认配置查找，板上厂商插件注册了 0 个元素；
进程私有 Tina 配置下，11 个正向目标中 8 个按截图同名注册，2 个为上述 HEVC/AVC 别名，1 个缺专用 XVID 元素。
盘点时沙箱看不到设备，也未创建 decoder。VP8 既有成绩使用了指向原装组件的另一份私有配置。

**恢复批测前的状态：** 2026-11-19 12:16 UTC，同一 boot `9dd84752-a819-4ac2-a1d8-64425c6056c0`，
VE0 `active`、VE2 `suspended`、模块引用 0，当前用户未发现持有进程，IRQ 仍为 14971/1085。
未读取到内部 engine 引用计数，不能断言泄漏或已释放；共享板不擅自重启或代发释放。
本批按用户要求：VE0 的 `active` 照实记录，不单独阻断下一行。若确有其他使用者，
或上一条管线超时且未确认退出，则不并发打开解码器。
新一批 **14 个文件的 SHA-256 已在主机和板上逐件一致**。主清单末 VE0 IRQ 为 18190，
降规格对照后为 21956；VE2 保持 1085，boot 未变。最终 VE0 `active`，VE2 `suspended`。
上述 7 个主工况均测原装 OMX → `fakesink`、单轮、无像素映射；最终协商的输出均为
YV12 DMA-BUF 1920×1088，不是对每组可见裁剪、像素一致性或独立 DRM 导入的确认。
逐行 SHA、帧数、实测秒数、最终尺寸、IRQ 及原始日志在 `.qa/omx-full-hil.PbYvXtUA/{verified-rows.tsv,board/}`。
三条 1080p VA 拒绝记录使用 Rust 驱动 `800f89aa…`，无一触发 VE 中断；逐行诊断见 `.qa/omx-resnative.rNxbeXiZ/va-verified.txt`。拒绝发生在真正硬解前，不是测得 0 fps。
其中 MJPEG 现有后续成功记录：驱动 `f667d3ee…` 处理同一 SHA `10e1327e…`，PRIME 单对象、线性 NV12，
可见与描述符均为 1920×1080，pitch 1920，UV offset 2088960。无回读独立 DRM 导入三轮
**90.339 / 88.848 / 87.443 fps**。全帧像素对照另跑，均在每分量 ±1 内，非逐字节一致。
证据 `.qa/jpeg1080-hil.Q41LxfDe/verified.txt`。
同一输入的 OMX 独立 DRM 导入为 **103.396 / 103.797 / 102.651 fps**（三轮各 300/300 帧）。
去除额外 1080p 开关的 Rust 主线 `330c2f89…` 在原有 stream 和 JPEG 模式下另测 8/8 帧，
导出完整 1920×1080 线性 NV12；未把这一短测帧数用于计算上述三轮成绩。
证据 `.qa/mjpeg-omx-drm.cNVBj4wJ/verified.txt`。
修复 CedarC 解码 ABI 后，`8aea9459…` 用板载系统库复核同一样片，8/8 帧无回读独立 DRM 导入、
实际 1920×1080 NV12，VE0 IRQ +8；短测不另计吞吐。见 `.qa/jpeg-abi-smoke.gCs8xef2/verified.txt`。

后续普通构建用原版 FFmpeg `-f null` 的独立资格诊断同片 **300/300**、1920×1080 VA/NV12、
自然 EOF，VE0 +300；同次 strace 见 IOVA GET/FREE **307/307**、零错。计数含 SDK 自用，
不等同可缓存数量；非性能分数，旧独立 PRIME 比较不变。见 `.qa/mjpeg-ffmpeg-iova-qual.7uDpbNf0/verified.txt`。

### AVC High 1080p60 同片对照

`0.1.0-11` 包内驱动与同板原版 FFmpeg，及原装 `omxh264dec`，使用同一 1080p60
High L4.2 8-bit 样片（4 I／50 P／96 B，净荷均值／峰值 **7.221344／7.551656 Mbps**）。
两边各 **150/150**，全片可见像素逐帧 SHA 与同源软解一致。原包 PTS/DTS 与显示时间轴
均通过，原装 OMX 的实测 SEGMENT 换算误差至多 ⅔ ns。VA 自然 EOF，OMX 自然 EOS 后回到 NULL。
VA 导出单对象线性 NV12，OMX 为单对象 YV12，两边均以 1088 行表面存储 1080 行可见图像。
同片三对从启动至退出，原版 FFmpeg NV12 `wrapped_avframe -f null` 中位／最慢
**73.316／73.222 fps**，原装 OMX YV12 `fakesink` 为 **90.172／87.391 fps**。
各轮均完整交付 150 帧，最慢轮均过 60 fps。见 `.qa/avc-high-stock-omx.Fnrhc5O8/verified.md`。

### MJPEG Baseline 1080p60 同片功能对照

`0.1.0-8` 提取驱动配板上原版 FFmpeg，以及原装 `omxmjpegvideodec`，在同一 boot 读
同 SHA `10e1327e…`。两边各交付 **300/300**，可见 1920×1080 的 Y、U、V 逐帧 SHA
全部相同。FFmpeg 保持 PTS `i/60` 和自然 EOF。原装 OMX 的输入／输出 PTS 逐项相同，
纳秒量化最大误差为 ⅔ ns，并到达自然 EOS。FFmpeg 读回 NV12，原装 OMX 实际为单对象
YV12 1920×1088 并带 1080 行裁剪。见 `.qa/mjpeg-stock-omx-pixels.4G4EkhEc/verified.md`。

同一 boot 另核 `fakesink` 的 300 帧原生布局和 PTS，随后同片交错三对无读回，从启动计到退出。
原版 FFmpeg `wrapped_avframe -f null` 的中位／最慢为 **78.315／75.373 fps**。
原装 OMX `fakesink` 为 **88.781／88.773 fps**，每轮 EOS 统计 300 帧且放弃 0 帧。
两路最慢轮均过 60。实际缓冲布局和 sink 仍不同，见
`.qa/mjpeg-stock-omx-pixels.4G4EkhEc/perf-accounted.txt`。

同片隔离三槽 IOVA A/B 中，原版 FFmpeg 两组各 300/300 全尺寸 NV12 逐帧匹配原装 OMX，
核对原包 PTS／DTS、输出 PTS 和自然 EOF。GET／FREE／hit 从 **300／300／0** 降为
**3／3／297**，释放错误为 0。交错三对的中位／最慢由 **81.425／79.918** 提到
**88.809／85.372 fps**。见 `.qa/mjpeg-iova-ownership.GLpIAbxA/cache/verified.md`。

`0.1.0-9` 接入八个实载 CedarC 库的匹配，核对 JPEG anchor 所在命名空间内的 SONAME、
加载对象与 SHA-256。符合条件的 1080p 单主 NV12 路径自动启用三槽。用包内驱动同片复验，
A 显式关闭复用，B 使用默认设置。两组各 300/300 保持原装 OMX 像素、原时间轴和自然 EOF。
GET／FREE／hit 仍为 **300／300／0 → 3／3／297**，中位／最慢从
**83.064／82.519** 提高到 **88.028／87.527 fps**。实包及实板回包见
`.qa/mjpeg-iova-ownership.GLpIAbxA/release/verified.md`。

### MPEG-2 Main 首图完成条件

MPEG‑2 Main 另有实验后端，用测试适配器补充锚点之后的 B 帧数及流末尾标记。
合规 1080p30 和越级 1080p60 的重建码流已分别通过 180/180、300/300 帧软件像素对照；
这不是普通 VA 客户端的板端硬解成绩，不填入上表。
该候选接入 Cedar 后，1080p30 首个 I 图的 `vaEndPicture` 即失败（VE0 IRQ +2，未交付帧），
尚未到第二个锚点或 B 帧；未据此归因于 GOP 重排。见 `.qa/mpeg2-main-1080p/integration/hil.xesdLy9v/verified.txt`。
首图已通过 VA 参数验证与打包，失败落在同一 AU 的 CedarC 后端提交内；原日志没有 SDK 返回值或实际
FBM 绑定/裁剪数据，不能区分完成条件与表面保护拒绝。旧候选仍以 LBC-on 头构建，复核须先匹配
实际解码 ABI（`VideoPicture=0x140`、`VConfig=0xe0`）。
匹配 ABI 复核保持首 AU 的 228,863 字节及 `eos=0`。FBM 成功请求并绑定一次；SDK 依次返回
`OK → NO_BITSTREAM`，未报告解码完成，故首图被拒。请求元数据为存储 1920×1088、裁剪 1920×1080，
**没有实际可见输出或 PRIME 导出**。见 `.qa/mpeg2-main-first-i-abi-hil.AGWUu0dS/verified.txt`。
匹配的 `libawmpeg2.so`（`f93ffabb…`）中，`Mpeg2JudgeNextStartCode` 的静态核对显示，非 EOS 路径
需看到后继图片、序列或 GOP 的起始码；输入包尾不是完成信号。标准 VA 客户可在提交后立即同步，
不能让它等下一次提交。保留小图 Simple 独立 I 验证，不把独立图的 EOS/reset 用到连续 Main GOP。
失败试验已设置 `bIsFirstPart/bIsLastPart` 与 `bIsFramePackage`。按本轮板上文件 SHA 匹配的
SDK 静态核对，`InitializeVideoDecoder` 对 MPEG‑2 固定选择 stream SBM；
`GetSbmInterface(SBM_TYPE_FRAME_MPEG2=3)` 返回 `NULL`，通用帧式路径也没有 MPEG‑2
探测回调。旧首 AU 的 68 个 slice 后没有插件接受的边界；下一个序列头已在 AU 外。
现有库仍无合规的非 EOS 单 AU 完成入口，未重跑或更改能力。见
`.qa/mpeg2-main-frame-sbm.nFtnvoQv/frame-sbm-blocked.md`。
后续同源实板补采了原厂 OMX 和原版 FFmpeg 的首图轨迹。OMX 的起始码查找结果指向第二个
SBM 提交包的开头，当前图随后完成。FFmpeg VA 在第一次 End 内只提交当前 I 图，查找返回
`NO_BITSTREAM`。[统一对照与回包](OMX-DECODE-TARGETS.md)

另测 MPEG‑4 Simple 候选：普通 VA 客户端已从合规 720×576p25 片源取得全部 150 帧线性 NV12；
与软解相比 113 帧的全部分量误差 ≤2，37 帧超过该阈值，最大差 3。此为低规格软件对照，
尚未与原装 OMX 做同片像素比较；见 `.qa/mpeg4-1080p-hil.1GmPSfk9/sd-verified.txt`。
1080p 压力流同样导出单对象线性 NV12，pitch 1920，可见尺寸 1920×1080；
无回读三轮 97.352 / 95.803 / 96.497 fps。单独回读的 Y/U/V 最大绝对差分别为 4/3/4。
这是已完成的吞吐测量，不是放宽容差或认定误差根因的依据，见同目录 `hd-verified.txt`。
另用同一套厂商库，以原生 XVID 通路解同一份 720×576p25 片源，实际可见 NV12 的
**150/150 帧**与既有 VA 哈希完全一致；同样比较 1080p 压力流，实际可见
**1920×1080**，**300/300 帧**原生与 VA 哈希完全一致，均正常输出并归还。
两次原生对照均未发现对应样片的 VA 路径引入像素差异；不把越级压力流算作 L5 合规。
见 `.qa/mpeg4-native-contrast-hil.ABFsbVTK/verified.txt` 和
`.qa/mpeg4-native-hd-contrast-hil.tTaTMODd/verified.txt`。
同一 1080p 压力流再作纯软件对照：同一 FFmpeg 8.1.3，仅 `-idct auto`／`-idct int`
不同。两路严格软解自然 EOF，300/300 的 PTS 与帧型一致；11 个 I 帧最大差均为 1，
289 个 P 帧中 **262** 张任一分量差超过 2，Y/U/V 最大差为 **4/5/5**。
这说明 `Δ≤2` 受软件 IDCT 选择影响，不能据此单独判厂商缺陷，也不证明厂商结果正确。
见 `.qa/mpeg4-1080p-idct-contrast/{compare.log,delta.tsv}`。

**原装 OMX 像素对标通过（1080p60 压力流）。** 使用同一 SHA，原装 `omxmpeg4videodec`
实际交付 300/300、自然 EOS。读取原 YV12 DMA-BUF 的 CropMeta 与 VideoMeta，按
1920×1080 的可见 Y/UV 行计算 SHA；300 个实际 PTS 对齐后，**300/300** 与 Rust VA
归档值完全一致，Y/U/V 差为 **0**。因此对同一旧软件参考，原装也有 **222/300** 帧
最大差超过 2；软件差值保留为诊断，不再用作原厂像素对标失败的依据。
见 `.qa/mpeg4-stock-omx-compare-hil.gnKHJI1r/verified.txt`。上述读回不测速，
也不将越级压力流作为 SP/ASP L5 合规验收。

**原扫描版与原装 OMX 同口径性能。** 迁移产物 `9479fe58…` 在该 boot 复验
300/300 可见像素与原装一致、自然 EOF；299 次持有重导出及 297 次 VA ID 释放后复用均
保持原 DMA-BUF。另跑三对不回读，双方均每帧独立 DRM PRIME 导入、立即关闭 GEM handle，
按同一外边界从启动客户端到实际退出计时，含初始化与自然清理，不含回读、SSH 和 runner 检查。
OMX 为 **79.233 / 98.187 / 98.195 fps**，Rust VA 为 **89.190 / 91.408 / 84.239 fps**。
两路三轮均过 60；VA 中位仍低于原装，不称性能追平。历史 `fakesink` 和各自内部计时
不参与此次比较。见 `.qa/mpeg4-hd-rebase-hil.X3d71nJU/verified.txt` 与
`.qa/mpeg4-prime-paired-hil.JcfZpmXp/verified.txt`。
同一代码已合入 Rust 工作区，在原开关 `LIBVA_CEDARC_MPEG4=1` 下生效，默认仍关闭。
AArch64 `-Werror`、完整 `rust-check` 和板验 ELF 可分配节比对通过；不开放 576p、
其它中间尺寸、ASP 或 B 帧。见 `.qa/mpeg4-hd-integrated.hUybd4qg/verified.txt`。

同压力流单次无回读分段诊断：每 AU 的 Rust 打包 **1.013 ms**、SDK 完成调用
**6.623 ms**、映射与回收合计 **0.833 ms**；没有重试休眠，IOVA 300 次申请
对应提交期间 298 次、销毁时 2 次归还。诊断数据不当作正式跑分或硬件忙时。
见 `.qa/mpeg4-phase-timing-hil.ALf6VNNy/verified.txt`。

**等价起始码扫描已合入。** 只用 libc 的 `memchr` 找候选字节，保持边界、拒绝和
宏块字节不变，不改 IOVA 生命周期。新 boot 板验仍与原装 OMX **300/300** 一致；
同 VA 客户端无回读、三对 A/B 中位 **101.992→107.423 fps**，最慢
**100.247→106.242 fps**。另在同 boot 与原装 OMX 做三对启动至退出端到端对照：
OMX **77.414 / 99.065 / 104.554 fps**，VA **96.377 / 100.145 / 102.600 fps**；
均 300/300，VA 中位达到该压力流的原装成绩，但不是每对都更快。两种边界不混算。
主驱动 `f835015e…` AArch64 `-Werror`、完整 `rust-check`、板验版可分配 ELF
节比对通过。见 `.qa/mpeg4-scan-omx-hil.uwYLPQ4c/verified.txt`。

XVID 的私有离线正例保留真 ASP VLD profile 与 VOS/VOL，300 个 1080p60 单包 I/P 的
宏块和尾部位不变。默认软件解码受 Xvid 自动 IDCT 选择影响；双方固定同一 Xvid IDCT
后严格软解 300/300 可见 SHA 相同，不加原编码器标签、不放宽像素容差。
这份离线证据不代替板验；原装专用 XVID 元素仍缺。
见 `.qa/mpeg4-asp-va-repack/HANDOFF.md` 与 `.qa/mpeg4-asp-idct-contrast.MSsde1Zs/verified.txt`。

**原装通用 OMX 真 ASP 像素基准。** 同 AVI SHA `06df548e…`，实收 `advanced-simple` level 5
与 VOS `0xF5`；交付单对象 YV12 **300/300**，1920×1088 存储、可见 **1920×1080**，
自然 EOS 并转 NULL。保留实际 PTS（第 43 张重复 `1,000,000,000 ns`），不按 CFR 或序号补写。
像素按交付顺序比较，时间戳单列；顺序哈希清单 SHA `9ec5dd3c…`。固定 Xvid IDCT 的软件
对照逐序 SHA 匹配 0/300，只作诊断，不替代 OMX。历史首轮因 ABI-only 阶段私有 scratch
registry 变化保持 HOLD，观察器又因重复 PTS 只记 299 个哈希；后续轮不改判旧轮。
详见 `.qa/mpeg4-asp-stock-omx-order-hil.jBe1uFS6/verified.txt`。本轮只读回、不报 fps，
不计作专用 XVID 或合规 L5 成绩。

**私有真 ASP VLD 已过同流 OMX 像素门。** 只在隔离构建、显式开关下测试；真实 VA
profile 3 与 ASP VOS/VOL，同一 XVID SDK 通道产出单主线性 NV12。可见 **1920×1080、
300/300** 按交付顺序 SHA 完全相同，逐张同步、独立 PRIME 导入、自然 EOF 和清理通过。
VA 原始 `AVFrame.pts` 300 张均缺；同片 FFmpeg 7.1.5 软件原始包/帧 PTS 也全缺，软件
best-effort 和 OMX 的 PTS 不补入或重排 VA 序列。见
`.qa/mpeg4-asp-vld-hil.6TMD44JF/verified.txt`。不计入 3/11；
随后增加默认关闭的纯 Rust ASP VLD 入口（`LIBVA_CEDARC_MPEG4_ASP=1`），单独核对实际加载的五库。
未改 FFmpeg 7.1.5 的离线 `profile=3` 提交用它重建 300 个 I/P 包；同一 arm64 FFmpeg
固定 Xvid IDCT 严格软解，源和重建 **300/300** 可见 NV12 SHA 一致。新入口另用原版 FFmpeg
板验 **300/300**，与同流原装 OMX 像素一致；读回与无读回成绩见上方 `0.1.0-4` 小节，
与此处私有客户端分列。B/packed、qpel、矩阵与 resync 仍不支持；该压力片不证明 L5 合规。

**真 ASP 同口径无回读三对。** 同一 AVI，逐张独立 PRIME 导入/关闭，外计时从客户端启动
至自然结束；原装通用 OMX **100.770 / 98.521 / 99.177 fps**，私有 Rust VA
**86.497 / 88.380 / 91.347 fps**。六轮均 300/300，两路最慢均过 60，但 VA 三对均慢。
原装重复 PTS 每轮位置可变，按交付序记录，不作像素或性能的唯一帧键。见
`.qa/mpeg4-asp-prime-perf-hil.EHFpt4tA/verified.txt`。
单次另跑分段诊断：每 AU Rust pack **0.556 ms**、SDK 完成 **7.142 ms**、
map+reap **1.016 ms**，无非完成返回或重试休眠；300 GET、298+2 FREE。
SDK 墙钟非 VE 独占时长，不能用分段值解释全部差距。见
`.qa/mpeg4-asp-phase-timing-hil.1zySDQUU/verified.txt`。只减少一次压缩数据复制的隔离候选
仍与 OMX **300/300** 像素一致，但同客户端独立 A/B 中位 **93.862→92.422 fps**、
最慢 **90.874→86.151 fps**，三对均未改善。不合入、不重测凑分，原 OMX 配对成绩不变。
见 `.qa/mpeg4-asp-one-copy-ab-hil.TX7DoiLP/verified.txt`。

**UHD 缩放复测：** 板上两个 OMX 元素的 `scale` 属性默认即 0。显式传 0 后重跑同一文件，
AVC 和 VP9 的输出尺寸均未改变。这两组历史跑分的系统设置为 `enable_scaledown_while_4k=1`；
在该配置下，不能把元素的 `scale=0` 当作已经关闭厂商自动缩放的证明。
之后按用户要求已将板上 `/etc/cedarc.conf` 的 `[paramter] enable_scaledown_while_4k` 持久改为 `0`，
仅改该值，并从新的非隔离进程读回；配置变更不追溯改变上表成绩。原文件备份为
`/etc/cedarc.conf.pre-no-scaledown.20261119-133111`。
变更后两个原装 OMX 元素以真实宿主配置重跑同一 SHA，未覆盖元素属性；
结果见 `.qa/omx-resnative.rNxbeXiZ/uhd-verified.txt`。改动恢复了 AVC 的 UHD 输出宽度，但没有修复少帧，也没有恢复 VP9 的 UHD 输出。
对已有 AVC `fakesink` 原始日志离线复核：按 SHA `e2a2db00…` 的 MP4 原始时间戳
（`ffprobe -ignore_editlist 1`，时基 1/15,360），前 59 张的显示 PTS 全与 sink 逐一相同。
第 60 张应为 **2,033,333,333 ns**，在实际 segment `[66,666,666, 2,066,666,666)` 内；
收到的最后一张为 **2,000,000,000 ns**，随后自然 EOS。59 条链日志均有 `GstVideoCropMeta`，
但没有矩形值；仅确认末张未交付到 sink，不判断它在解码、排空或传递的哪个阶段丢失。
原日志 `.qa/omx-resnative.rNxbeXiZ/omx-run/avc-high10.log`，SHA `0cb8cf4c…`。
同 SHA 的原缩放首测和显式 `scale=0` 复测，sink 也恰好收到相同的 59 个有序 PTS；
两轮的缓冲区仍为 1920×1088，不能用尺寸变化解释这张缺帧。
同片的宿主 `h264parse` 确认可产出末 AU；不能据此证明板端已提交给 OMX。结束时的
`return pic when flush` 在收齐的 VP8/MJPEG 对照中也出现，不是末张被扣的证据。
单次实板回调跟踪（不改元素参数）：末 AU `2033333 µs`、194,422 字节，端口 0
`EmptyThisBuffer` 成功且收到同缓冲 `EmptyBufferDone`。59 个正长度 `FillBufferDone`
按 PTS 逐一到达 sink，末张 PTS 无输出回调；输出 EOS 后的 12 个回调均为空。
在这次观测中，丢点不在末 AU 提交之前，也无证据是 Gst 丢弃了已回调的末帧；
无法区分解码器内部未产出与未排空。可见矩形仍未读到，不报 fps。
Core/组件实加载已核，GStreamer 插件仅核磁盘 SHA；私有 registry 回查变化使 runner
记录 `HOLD`（75），尽管播放器正常 EOS/退出（0）。诊断不作为新的可比得分。
见 `.qa/avc-high10-omx-drain-hil.D3URomHl/verified.txt`。
独立持锁只读复核确认旧 PID 已退出、同 boot、无可见 VE 持有者、两域 IRQ 未再增长，
原厂库与两个配置文件指纹仍一致；私有 registry 变化保留，不归因、不恢复。
原 OMX 证据仍为 `HOLD`；只重新准入不使用该 registry 的直接 FFmpeg/VA/DRM 路径。
见 `.qa/avc-hil-hold-readmission.aMpUWmBR/verified.txt`。

**AVC High 10 原生单路对照（非 OMX、非 VA）：** 同一 SHA 的 3840×2160p30 片源经无损解封装，
保留 60 个 AU 的原 VCL 与 PTS，使用匹配的九库且无回退。60 个 AU 均已提交，但探针没有观察到解码完成
或显示图；EOS 终态为 `NO_BITSTREAM`，因缺少预期画面失败。两次 FBM 申请均已归还，VE0 IRQ +2。
NV12 仅为初始化配置，**没有实际输出尺寸、布局或 fps**。原样片 60 个 AU 各含一个 VCL，
`first_mb_in_slice` 全为 0；`H264CheckNewFrame` 的同一句告警在同流 OMX 日志中出现 38 次仍交付 59 帧，
不能据此归因于输入首切片。此结果不改变原装 OMX 的 59/60，也不开放 VA High 10。
见 `.qa/avc-high10-native-hil.SawkGP3K/verified.txt`。
派发诊断复核仍没有解码完成；确认容量后 108 个池快照均为总槽 9、空闲 9，两次成功申请均已归还。
这不支持“图池一直被占满”，也不能判断库未发出其他申请。见
`.qa/avc-high10-dispatch-hil.GMytOklJ/verified.txt`。
仅启用与主线 H.264 相同的 `IS_MIRACAST_STREAM` 再对照，仍是 60 个原 AU 提交、未完成或交付任何一帧；
归还后池恢复 9/9 空闲。此分包模式未解决该样片，停止复跑或盲试其他开关；不据此判断芯片是否支持 High 10。
见 `.qa/avc-high10-packetized-hil.0PMW0DEI/verified.txt`。
另核已存的系统库与旧原生库清单：`libawh264.so` 同为 `c977fe93…`，但 `libfbm.so` 指纹不同；
不能把两次结果当作同一栈。旧原生 2 MiB SBM 有 64 次申请重试，虽最终提交全 60 AU，
仍未完成任何图。厂商 OMX 源的 AVC 初始化不设置此上限；下一次只让同一原生探针用 SDK 默认
压缩队列，保持相同九库、输入与 NV12 请求，不把消除背压本身当成恢复解码。
实板只用 SDK 默认 VBV 后，提交 60 AU、自然输入结束，申请重试从 64 降到 0；
仍 **没有图完成或显示**，SDK 实际容量未从日志读出。消除观测到的申请背压未恢复图输出，
不解释原 OMX 少末帧。见 `.qa/avc-high10-native-default-vbv-hil.Xw0Qy0kP/verified.txt`。
保留原装 59/60 与原生无输出的区别。原装协商 `YV12` 不证明其首张硬件主图三平面、
裁剪或低位尾区；没有实际初始化和首张 `RequestPicture` 证据前，不再调包模式或盲改输出格式。
一次进程私有接口审计没有命中：实际 loader 原始名称为 `/lib/...`，候选精确匹配
`/usr/lib/...`，三项绑定未发生。独立 OMX 仍有 59 个正回调与 59 帧到达 sink；首个
端口 1 正回调是 `66666 µs`、12,533,760 字节，不能据此关联具体 Cedar `VideoPicture`。
见 `.qa/avc-omx-stock-contract-hil.T9sqmL2v/verified.txt`。
改用实际 `/lib` 名称后，三项审计绑定均命中，实际 init 接受 **YV12 请求**、`bGpuBufValid=1`
（仅请求位）。90 次 Decode 返回中有 59 次 `FRAME_DECODED`、20 次 `NO_FRAME_BUFFER`、
10 次 `NO_BITSTREAM` 和 1 次 `OK`；首个 stream 0 取图非空，但 picture 仍未解析。
这一带审计波次的最后一个正 FBD 是 `2000000 µs`，在输出 EOS 和请求 NULL 后到达；
`2033333 µs` 仍无正 FBD，不能把两者混同，或用此波次替换原装基线。见
`.qa/avc-omx-stock-contract-libpath-hil.Q2jlOAVj/verified.txt`。
原 fakesink pad 的单轮只读元数据观测：首个非空图的 `CropMeta=(0,0,3840,2160)`，
协商 3840×2176、单 DMA-BUF 内存段与 `fstat` 均为 12,533,760 字节。
没有 `GstVideoMeta`，不能证明真实分平面、像素或与 Cedar 首图同对象；全程 59 个非空 buffer、
目标末张 PTS 零命中。客户端的原始 JSON 证实 EOS/NULL 和退出 0，但 runner 漏读交织行，
历史 `rc75/HOLD` 保留；当次实际加载的私有插件路径也尚未独立核指纹。
见 `.qa/avc-stock-crop-meta-hil.Jvs2Cwmk/verified.txt`。
随后持锁只读确认该次播放器已退出、无可见 VE 持有者、IRQ 未再增加；私有插件与系统路径
**当前**解析到同一 inode 且 SHA 相同，不倒推历史进程的运行时指纹。
原 runner 记录不改，未重跑。见 `.qa/avc-stock-crop-meta-readmission.uT8yYX99/verified.txt`。
已核源的公开外部供给接口表明 `bGpuBufValid=1` 只参与地址映射，不能替代
`GetVideoFbmBufInfo` / `SetVideoFbmBufAddress` 的真实调用和对象身份；暂不凭分配大小改变原生输出格式。
精确 stock ELF 的调用槽和 DWARF 已核：`VideoPicture.nBufFd` 是 `0xa8` 的 32 位字段，
`FbmBufInfo` 为 `0x38` 字节。下游只见一条身份腿；需要在同一进程关联 Set、Request 与
GstMemory 的实际对象后，才讨论原生等价入口。不从不同运行的相同 fd 数字推关系。
随后五接口同进程观测通过：实际 FBM 要求 **12 个 3840×2176、格式 4、32 对齐、`b10bit=0`**
的输出缓冲，12 次 Set 真实接受。首图窗口内唯一的 **Set → Request → fakesink**
三处 `fstat(dev, ino, size)` 相同，大小 12,533,760 字节；CropMeta 声明 3840×2160。
此证据限该窗口的一张图：无 VideoMeta 或像素回读，不证物理平面、内部参考写入、全程同对象或
通用 NV12 能力。下游仍 59 个非空 buffer，无末帧，不报 fps。
见 `.qa/avc-stock-fbm-chain-hil.IbJIoAuj/{verified.txt,match.json}`。
真实首次供给不是 Init 后等待，更不是先注册齐 12 张：先出现空 Get，解码推进到
`NO_FRAME_BUFFER` 才读到非空 Get；第一张 Set 后即首次 `FRAME_DECODED`，第二张 Set 后才首次 Request。
原生与 OMX 也不是同一输入传输合同：同 MP4 的 60 个 AU 中，旧原生索引与实读 OMX ETB
的包长差（OMX 减原生）为 `+7` 一包、`+6` 58 包、`−32` 一包；PTS 均相差 66,666 或
66,667 µs。不能从长度差认定具体附加 NAL，也不人工补 AUD 或移动 PTS。
本机 `qtdemux → h264parse` 真捕获（未接解码器）与板端 60 条 ETB 的包长及 µs PTS
逐项一致；原 MP4、捕获、旧 Annex B 的 VCL 字节及严格软件解码的 60 帧原生 10-bit
显示序哈希均相同。捕获与旧 Annex B 的第 31 包 `−32 B` 来自参数集重发差异及前缀/AUD；
这仍不是板端已捕获的 ETB 字节，不能归因少帧。见 `.qa/avc-stock-input-oracle/HANDOFF.md`。
原生外部池还须证明配池与 VE 映射各自归还。分配器 fd 由分配器持有，Cedar 和输出端借用；
旧源中 Set 可另取 IOVA，而普通 pfree 只归还分配器一侧。另有 `FbmDestroy`/
`RequestReleasePicture` 的 SDK 释放分支，须核准确 stock 库的匹配条件和销毁顺序，
不能仅因进程已退出或引用计数为零而断言已配平，也不凭源代码宣布板上泄漏。
精确 stock ELF 确认固定完整外池的两层路径：分配器 palloc/pfree 的 GET/FREE，
以及 Set GET 与外池、IOMMU、非软解条件下的 `FbmDestroy` FREE。预期先归还已取图，
保留原 fd 销毁 decoder，再逐对象 pfree；分配器 fd 不重复关闭。
这不解决 Set 已尝试但登记未知的失败路径。未来原生固定池须实证对象的 VE attachment
配平；无法读到或唯一识别时保留未知，不补发 FREE 或以退出代替证据。
原装 Init 的白名单前后实读相同：H.264 3840×2160、frame-package=1、CSD 长度 0，
单主路 YV12；副输出、缩放、旋转、AFBC 与软解标志为 0，GPU 缓冲请求为 1，
对齐 32，四种持帧数为 `0/4/0/3`。VBV 字段为 0，实际容量仍未知。
`debugfs` 的 `dma_buf/bufinfo` 当时不可读，未验证 attachment 配平。见
`.qa/avc-stock-init-contract-hil.15T44pzD/verified.txt`。
本地 BSP 的 `/proc/self/fdinfo/<fd>` 会报告 DMA-BUF 文件引用数，排除读取本身的临时引用；
已在 A733 的单页自有对象上校准 **1 → 2 → 1**，三次 `fstat` 确认为同一对象，
未打开 VE 或 DRM，IRQ 未增。它为未来用每对象唯一观察 dup 验证退出引用提供依据，
不是 attachment 逐项身份或以往池配平的证据。见同工作区
`linux-aw2511/.qa/dmabuf-fdinfo-smoke-hil.Ww29tVRL/verified.txt`。

私有原生外池候选 `c9717dd1…` 已通过本机构建和六种 mock，覆盖副路被改、错误图及销毁后引用数不明时的拒绝。
首次板端仅核过产物、输入和九个原厂库的文件指纹；旧 runner 因 `card0` 和 `renderD128`
被占用而误拦。原生对照不打开 DRM；独占只针对测试用的 VE，不针对桌面共享的 DRM 节点。
首次未判断内存余量、未启动候选。见 `.qa/avc-stock-native-external-hil.KTu6fqsY/verified.txt`。
更正为仅检查 VE 占用后，保持桌面运行实测同一候选：提交全部 60 AU 后到真实 EOF 并置 EOS，
但耗尽进度预算，实际 **14 个 SDK 完成、12 张取出并归还**；12 张均为匹配显示 PTS 的可见
**3840×2160 YV12**，错误标志为 0，未验像素或测速。只注册了 5 个目标对象；本轮这 5 个
在标准销毁后均同对象且 `fdinfo count=1`，不外推到未分配对象或其它 SDK 资源。
进度预算日志的 `rc=0` 并非最后一次 Decode 状态，也不表示排空成功。见
`.qa/avc-stock-native-external-hil.1PTG99bD/verified.txt`。
原装 OMX 的另一轮跟踪中，首个正长度 `FillBufferDone` 前已调用 14 次正长度 `EmptyThisBuffer`，
收到 13 次正长度 `EmptyBufferDone`。接口时序不等于瞬时 SBM 队列深度；原生目前只在
`NO_BITSTREAM` 后续送下一 AU。先单测补足 SDK 请求的 12 个外池对象，不把这两项变化同时引入。
仅补足同一外池后，12/12 均在首图前注册，实际完成、取出、归还均提升到 **59/60**。
59 张逐 PTS 校验、可见 3840×2160、YV12 且错误标志均为 0；只缺最终显示 PTS **2,033,333 µs**，
与原装 OMX 基线相同。输入 60 AU 后真实 EOF，再置 EOS；进度预算耗尽，最后的 SDK 状态为
`NO_BITSTREAM`。12 个实际外池对象均通过销毁后的身份和 `fdinfo count=1` 检查。
补足外池改善出图，但末帧仍未解决；未验像素、未测速。见 `.qa/avc-stock-native-full-pool-hil.7IkpRM6T/verified.txt`。
两个独立对照各实跑一次，均 **59/60**、同一末 PTS 缺失、12 个实际对象清理通过：
确认真实 EOF 后立即传 EOS，第一次带 EOS 的调用就返回完成；有界提前供包实际提前 55 个 AU，
终态的公开 SBM 字节、包数和有效图计数均为 0。两者都不能定位末帧是在解析还是解码阶段丢失；
没有新的可归因证据，不再调供包节奏、EOS 次序或进度预算。见
`.qa/avc-stock-native-physical-eof-hil.WdnQDqUa/verified.txt` 与
`.qa/avc-stock-native-prefeed-hil.ljFhhCAx/verified.txt`。

**High 10 离线 VA 参数转译：** 原样 FFmpeg 7.1.5 在常规文件捕获 sink 上请求 profile 36，
采集 60 组真实 picture / IQ / slice 参数和数据。受限 Rust 候选按 `QpBdOffset=12`
重建 High 10 L5.1、3840×2160、`yuv420p10le`；**60/60 VCL** 按解码序逐字节等于源 MP4，
独立严格软解的 **60/60 显示序 SHA** 与原参考一致。`rust-check-h264` 通过。
重建 SHA-256 `b8d80ac1ebaae881bc41dd13dccc240245a5c9ba323ded5b416d0b3cbe6bc498`；
见 `.qa/h264-high10-va-repack/HANDOFF.md`。捕获时未开设备；测试 sink 的 P010
只是逻辑格式，不是实际输出。本结果不改变主线 caps 或硬解帧数。

**原生单主图只读取证：** 原供包和满外池不变，59/59 张实读到同一注册对象的
YV12 元数据：3840×2176，裁剪 3840×2160，`pData0/1/2` 对象相对偏移
`0/8355840/10444800`，Y stride 3840，色度 stride 1920/1920 为候选，
未报 AFBC、低 2 位区和第四 plane。只读 mmap 和 DMA-BUF READ 同步通过；
按真实 PTS 在每张图取 20 组分散 Y/V/U 点，**0/59** 张与软件 `>>2` 相符，
3,540 字节中有 3,335 个 255。这**不证明可消费的线性 YV12**，更不能按 NV12 导出；
不能据此判定硬件位深限制或原装 OMX 的像素表现。12 个实际对象清理通过，
末张仍同缺，未测速。见 `.qa/avc-stock-native-plane-proof-hil.rvfUzkfU/verified.txt`。

**FIXME（AVC High 10 末帧，待 VA 客户端验收）：** 同一片源的原装 OMX 和满外池
原生 CedarC 均交付 59/60，缺同一末张（2,033,333 µs）。两路共享原厂解码链，未证实是
硬件本身的限制；暂停追末帧根因，优先验证客户端可用性。FFmpeg 7.1.5 会请求
`VAProfileH264High10`，但当前主线未开放这一 VLD profile；离线转译不含硬件接桥，
原装与原生结果不证明 VA 可消费。若普通 VA 客户端无需软件回退即可同步、消费
已交付的全尺寸正确表面，且能正常到达 EOF 并清理，则仅将同一末张缺失保留为非阻断 FIXME。
不补帧、不增加整帧拷贝；实际帧数仍照报，59/60 不计作完整性或性能达标。
历史回包按 AU 复核后，确认缺失的是末个提交的 P 图。OMX 在归还其输入后缺相应的非空 FBD，
原生回包的 SDK 完成计数已是 59。[逐 AU 证据与阶段边界](OMX-DECODE-TARGETS.md)

现板原装 OMX 同源补采已确认 AU 60 的帧式 SBM 数据被取出。其 PTS 对应的图未出现逐图解码完成，
在 `eos=1` 的 `NO_BITSTREAM` 调用内以 `valid=0` 归还。[首缺事件和复验记录](OMX-DECODE-TARGETS.md)

输入位深和输出协商分开验：[FFmpeg 7.1.5](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavcodec/vaapi_decode.c#L301-L374)
从驱动实报的 surface formats 选取输出，不因真 10-bit 输入就要求 P010。只认已实证的
同主对象与真实 plane 布局；现有 NV12 测试客户端不能验证 YV12，不做整帧格式转换兜底。
另用常规文件 sink 分别只声明逻辑 NV12 或 YV12：原样 FFmpeg 7.1.5 两次均以
8-bit RTFormat 提交相同 60 组 High 10 VA 参数。NV12 运行 6/6 次 surface 请求均为
3840×2160 NV12。证明输入位深与输出协商可分开，不是硬解或 PRIME 证据；
见 `.qa/h264-high10-va-{nv12,yv12}-contract/HANDOFF.md`。

**以 Cedrus 的单主线性 NV12 为参考。** 固定公开 media 快照 `6628e7d4…` 的
`cedrus_video.c` / `cedrus.h` 把 NV12 与 `NV12_32L32` 分开协商；线性 NV12 的色度地址是
同一 capture 对象的 `bytesperline × 存储高度` 偏移，并非第二输出。借鉴这项布局原则，
不把该对齐常量套到 CedarC。`../cedrus` 含本地 A733 增量；它和该上游快照的
`cedrus_try_ctrl()` 都拒绝非 8-bit 的 H.264 SPS。上游 HEVC split-10、当地 P010 CPU
重排及 scaler/secondary 路都不是 AVC High 10 单主 NV12 的证据。源快照和差异见
`../linux-aw2511/.qa/cedrus-upstream-remediation/upstream-refresh-20261106/manifest.json`
与 `../cedrus/handoff-20261119/README.md`。

**单主 NV12 外池实测（exact stock）：** 旧未出图 NV12 使用内部池和不同 `libfbm`，
不是格式对照。新同库单变量中 Init 实回 NV12=6，`GetVideoFbmBufInfo` 实报
NV12、12 个 3840×2176、align32 的对象；只在该描述成立后按 NV12 平面注册。
实际 **59/60** 图为同注册 fd、裁剪 3840×2160、Y/UV 相对偏移 0/8,355,840，无副路；
逐 PTS 计划样点软件 `>>2` 匹配 **0/3,540**，其中亮度 **1,180/1,180** 字节与
上一次 YV12 同点相等。仅改格式没有修复亮度，不认证 NV12 可用像素，
也不归因于硬件位深。12 个对象清理通过，未测速，不开放 High 10。
见 `.qa/avc-stock-native-nv12-contract-hil.OoYXtqTB/verified.txt`。

**原样 OMX 同对象像素对照：** 同一 MP4 与九个匹配解码库，保持原 YV12/fakesink
管线，**59/60**、自然 EOS/NULL。首图仍有同进程 Set→Request→下游身份链；
全 59 个 Gst DMA-BUF 在借用期间只读同步成功，未添加转换、第二输出或回读落盘。
没有 VideoMeta，只按界内候选 YV12 布局抽样；**0/3,540** 字节匹配同 PTS 软件
`>>2`，3,350 个为 255。与原生 YV12 同点相等 **3,462/3,540**，不能说两路
逐帧相同。失配不只在原生接法可见；这仍不是硬件根因证明或 NV12/VA 支持证据。
见 `.qa/avc-stock-omx-plane-proof-hil.6cMkJll1/verified.txt`。

**同几何 High 8-bit 阳性对照：** 同一动态源另编码为 High L5.1、3840×2160p30、
真 8-bit（56.505/63.138 Mbps，平均/1 秒峰）。原生用同九库和单主 NV12 外池，
**60/60** 完成、交付和归还到自然 EOF/EOS；前 12 张（含 I/P/B）同对象可见 NV12
全行 SHA **12/12** 与软件一致，12 个对象清理通过，未测速。证明该外池可正确交付
此 8-bit 流，不把两流差异归因于单一硬件原因。见
`.qa/avc-stock-nv12-high8-control-hil.47k5KxI7/verified.txt`。
精确 stock `libawh264.so c977fe93…` 的 `H264DecodeSps` 在 `0xade4/0xadf0`
解析但不保留两个 SPS 位深值，已核的 AVC VE 配置未发现另一条明确的 High 10 入口。
这是这版软件的静态证据，不是硅片能力判定；不继续试格式或标志。

早期 VA P2 候选 `6849d1ce…` 的首个 FBM 申请为 3840×2176、可见 3840×2160，
带分离的低 2 位数据（`split10=1`）；在绑定 VA 表面前拒绝，未导出 PRIME，VE0 IRQ 未增加。
这是对**首个缓冲区**的观察，不能推断厂商不提供其他显示输出；见 `.qa/vp9-p2-hil.gYCy2a8T/vp9-first.log`。
随后保持第二输出关闭，允许 CedarC 使用自己的参考池完成解码，再调用 `RequestPicture()`。
3/3 张显示图的可见裁剪均为 3840×2160，且均与各自的 split10 参考图共用同一对象，并已归还。
这证明主路无需另写显示图即可交付原生 10-bit 图，**不证明该对象已经是可导出的标准 NV12**。
该试验未复制像素、未启用二路、未测 VA 吞吐；见 `.qa/vp9-display-hil.IINiLlNK/verified.txt`。
在第二帧的同一主 DMA-BUF 上只读抽样（Y 偏移 0、UV 偏移 `0x7f8000`），
12/12 个分散坐标的 Y、U、V 都等于同帧软件 10-bit 值右移 2 位，色度为 UV、非 VU。
原探针在解码器归还参考图后还持有显示帧，却因 ABI 不匹配提前停止：运行库的 `VideoPicture`
为 `0x140` 字节，探针按 `0x150` 布局读取，所谓 `bIsLossy` 变化实际是相邻帧节点的解码占用标志，
不是该图的压缩或像素变化。真实的 fd、地址和布局字段检查均未变，但当次没有复读像素，
尚不能证明主图的高 8 位在后续消费期间保持稳定。见
`.qa/vp9-high8-guard.x1NOX6rB/abi-verdict.md` 和 `.qa/vp9-high8-hil.mF93ASZz/verified.txt`。
用匹配运行库的 ABI 重测后，第二帧保留显示持有权，跨过第三帧的参考归还和第四帧的实际缓冲申请；
未被复用，三个时点的 12 组样点均匹配。此处只验证了原生主缓冲区在该次持有期间的抽样稳定性，
当次未做 VA 或 PRIME 导出。见 `.qa/vp9-high8-abi.rBJpbusQ/verified.txt`。

**原厂 CedarC 整片功能。** 沿用匹配 ABI 和原生主 FBM，用同 SHA 的 VP9 P2 UHD60 IVF
交付并归还 **120/120** 帧。每帧一个 DMA-BUF，存储 3840×2176、可见 3840×2160，
高 8 位线性 NV12 Y／UV 的 pitch 均为 3840，偏移 0／8,355,840，低 2 位参考数据留在同一
对象从偏移 12,533,760 开始的尾区。逐帧可见像素 SHA 与软件 `>>2` 及已有原版 FFmpeg VA
读回一致。原始 PTS `i/60` 按微秒截断逐帧匹配。输入物理 EOF 后首次 SDK 排空返回
`NO_BITSTREAM (5)`，随后 `reset → destroy`，无活动 FBM 槽残留。见
`.qa/vp9-p2-native-full.96e6DPMx/verified.md`。

**原生与原版 FFmpeg 同片吞吐。** 同一 boot，继续使用该 UHD60 IVF。原生直接调用匹配
SDK 的 `RequestPicture`／`ReturnPicture`，原版 FFmpeg 用包内 `0.1.0-11`、输入单线程和
`wrapped_avframe -f null`。交错顺序为原生／VA、VA／原生、原生／VA，关闭读回及探针，
统一从进程启动计至退出。

| 路径 | 三轮 fps | 中位／最慢 fps |
|---|---|---|
| 原厂 CedarC 主图取还 | 77.170／76.633／76.749 | **76.749／76.633** |
| 原版 FFmpeg VAAPI | 63.245／64.434／63.830 | **63.830／63.245** |

六轮均 **120/120** 和自然结束，两路最慢均过 60。原生三轮显示全部归还，原 PTS 全匹配，
物理 EOF 后 SDK 返回 `NO_BITSTREAM (5)`。首轮关闭旧 anchor 的回调后遇到
`NO_FRAME_BUFFER`，改为直连厂商 SDK 后完成三对。见
`.qa/vp9-p2-native-va-pair.sssxPie3/verified.md`。

后续单缓冲 VA 候选 `80a956f5…` 将低 2 位参考数据留在同一个 VA DMA-BUF 的尾部，
只读 PRIME2 描述其高 8 位的线性 NV12 双平面。实际可见和 PRIME 尺寸均为 **3840×2160**，
对象大小 15,667,200 字节，Y/UV pitch 均为 3840，UV 偏移 8,355,840。
第二输出关闭，无缩放或额外整帧拷贝；独立正确性测试 **120/120** 帧像素哈希完全匹配。
三轮无回读独立 DRM 导入均 120/120 帧至 EOF：**53.866 / 54.886 / 56.731 fps**，
持有期重导出、释放后复用均未更换 backing。见 `.qa/vp9-single-hil.1LxA03JD/verified.txt`。
初始实现按 `LIBVA_CEDARC_VP9_P2_UHD=1` 合入主线；该版 `6c6d6494…` 与已测候选的
ELF 装载段逐字节相同，VP9 anchor 整文件一致。主线差异不另算新测速。

同流分段单测为 **56.583 fps**，不替换三轮中位数。首帧 87.179 ms，
之后 119 帧平均 17.089 ms/帧，其中 `avcodec_send_packet` 15.633 ms/帧、
独立 DRM 导入并关闭 handle 1.305 ms/帧。`send` 包含用户态提交、映射、硬解等待及调度，
不能把这一段的全时长视为 VE 忙碌时间。证据 `.qa/vp9-timing.PgOGlnNK/verified.txt`。
同流另一次后端分段测量把重复 IOVA 申请/释放定位为 **2.041 ms/帧**，全片各执行 120 次；
码流入队（含压缩字节搬运）仅 **0.160 ms/帧**，阻塞 SDK decode 为 **12.781 ms/帧**，后者并非纯硬件忙时。
证据 `.qa/vp9-backend-timing.pjuBIVQo/verified.txt`。

**映射复用的同板交替 A/B：** 对同一 SHA、同一套匹配库和未改消费行为的客户端，各跑三轮
逐帧独立 DRM 导入，均 120/120 帧到 EOF。基线 `6c6d6494…` 为 **56.305 / 55.498 / 54.505 fps**，
候选 `6176eef8…` 为 **62.758 / 63.766 / 65.596 fps**。仅复用同一解码表面的 VE 映射；候选每轮
GET/FREE 各 4 次、命中 116 次、释放错误 0，基线 120/120 次的计数来自上面的独立分段测量。
候选单独做全片正确性验证：**120/120** 帧与软件参考逐帧一致，仍为同一个可见 3840×2160 线性 NV12 对象，
无第二输出或整帧拷贝。原始日志 `.qa/vp9-iova-hil.uQMTztwC/verified.txt`。
该版本已合入主线 `49eece6c…`；驱动、VP9 anchor 与客户端的全部 ELF 装载段
均与已板测版本一致，复用同一板验结果；合入后完整离线回归通过。

**HEVC 匹配库原生短流：** 私有九库闭包、无系统库回退，单路 Main8 40/40、Main10 4/4，
可见 3840×2160、存储 3840×2176、pitch 3840。Main10 的 Y/C 与低 2 位尾区在同一 fd；
四幅图在 EOS 排空才显示，未做像素验证、VA/PRIME 导出或 100 Mbps 测速。
它不改变原装 OMX 那一列；见 `.qa/hevc-primary-hil.cjptHFZH/verified.txt`。
同一 Main8 短片用未改 FFmpeg 7.1.5 离线提交：40/40 个 VCL 逐字节重建，
两路严格软解的可见 NV12 SHA 一致。原生首次出图在 AU9；这与后续普通 FFmpeg
同步提交的 40/40 板验是不同口径。离线证据见 `.qa/hevc-main8-stock-ffmpeg-qa.2zsKUPvR/`，
实板结果见上面的 HEVC 回归小节。
实际近上限 Main10 样片有 B 帧与 WPP，原 4 帧 I/P 短流不能覆盖这两项。
离线 VA 捕获确认目标样片能协商 Main10 并提交首个 10-bit 图像，但现有重排入口在进入 Rust 转译前拒绝该位深；
这不是硬件解码失败。见 `.qa/hevc-main10-target-repack/evidence/target-submit.log`。
仅开放该位深的私有单 slice 重排对照保持 **120/120 个 VCL NAL** 字节不变，严格软解按显示顺序
**120/120 帧**原生 10-bit 像素一致。首版合成 VPS/SPS 未保留 High tier L5.2，且不携带原片 VUI/HRD；
它验证的是转译和像素，不是原片信令或板端 100 Mbps 性能。见同目录 `vcl.log` 与两份 `.framehash`。
后续离线对照把 UHD Main10 重排通路的合成 VPS/SPS 设为 High tier L5.2，再次验证 120/120 原 VCL 和
120/120 原生 10-bit 像素一致。只校准 tier/level，不声称复原原片 VUI/HRD。证据为同目录 `high-tier.verified.txt`。
单个 Main10 IDR 的实机对照中，只增加 7 字节 AUD 边界即可在下一个 AU 或 EOS 前完成首图。
未追加时没有帧完成，两组最后都因 EOS 进度预算退出；reset 正常归还并销毁单池。
该试验未覆盖连续提交、像素或 VA 导出，见 `.qa/hevc-au-boundary.trPCnBX9/verified.txt`。
随后 VA 候选 `71a6377e…` 用匹配九库处理真实 Main10 I/P 短流，4/4 帧到自然 EOF；
可见及 PRIME 均为 3840×2160，线性 NV12 每帧单对象，全部高 8 位像素与软件 `>>2` 一致。
三次持有期重导出对象未改，VE0 IRQ +4。未启第二输出、未做整帧拷贝，不算 4K60 或 B 帧成绩。
见 `.qa/hevc-main10-va-hil.qYTJ5Gcv/verified.txt`。
首版 I/P 路径合入主线 `992b13fd…`，默认关闭，可通过 `LIBVA_CEDARC_HEVC_MAIN10_UHD=1`
与匹配库显式启用；主线的驱动和客户端 ELF 装载段与 I/P 板测版相同，不重复计作板测。
另备 Main10 I/P 专项：3840×2160p60、High tier L5.2、2 I / 118 P，原片净荷平均
**95.448 Mbps**、1 秒峰值 **98.815 Mbps**。主线的合成 Main tier L5.1 不覆盖此码率；
私有候选仅更正 UHD Main10 I/P 的合成 tier/level，不恢复 VUI/HRD。离线复核
120 个原 VCL 字节不变、120 帧软件原生 10-bit 哈希一致；不替代 A1 B 帧结果或计作板端吞吐。
见 `.qa/hevc-main10-ip-near-limit/{structure.log,bitrate.json}` 和 `.qa/hevc-main10-ip-high-tier/verified.txt`。
此 I/P 专项的私有候选首个 GOP 已交付 **60/120** 帧可见 3840×2160 单对象 NV12，
已交付帧全部匹配软件参考；第二个独立 IDR（AU61）在 `vaEndPicture` 失败，没有下一次 VE 中断。
该次没有记录后端拒绝分支，不能沿用 A1 B 帧实验的根因。未到 EOF，未测 fps。
见 `.qa/hevc-main10-ip-high-tier-hil.qY1dr2qg/verified.txt`。
后续 I/P 候选 `6c6f62fe…` 实测 AU61 同一 backing 确实忙，独立 IDR 经一次受限重试后通过。
同一片源 **120/120** 帧精确匹配并自然 EOF，PRIME2 为 **3840×2160 线性 NV12 单对象**
（15,667,200 字节，Y/UV pitch 3840，UV 偏移 8,355,840）；119 次持有期重导出和
116 次释放后复用均为原对象，无第二输出或额外整帧拷贝。另三轮无回读逐帧独立 DRM 导入
为 **34.520 / 33.554 / 33.188 fps**，中位 **33.554**，未达 60。此结果仅为该 I/P 工况，
不替换 A1 B 帧成绩。见 `.qa/hevc-main10-ip-idr-hil.oY5V4j0R/verified.txt`。
已将相同 I/P 逻辑合入主线 `380184b4…`，仍默认关闭；驱动、客户端和匹配 anchor 的整个 ELF
装载段均与已板验产物一致。没有合入 B 帧、延后绑定或 A1 的 IOVA 复用实验。
同一 I/P 片源、同一二进制的空闲 IOVA 映射 A/B：两组皆 **120/120** 像素精确、
自然 EOF、3840×2160 单对象不变。关闭/开启复用的 GET/FREE 从 **120/120 降至 8/8**，
开启命中 112 次、释放错误 0。各三轮无回读独立导入中位 **35.713 → 36.815 fps**，
最慢 **32.561 → 36.377 fps**，未达 60；不替换原 33.554 fps 基线或 A1 成绩。
见 `.qa/hevc-ip-iova-compare-hil.mbt03LRh/verified.txt`。
已按 `LIBVA_CEDARC_HEVC_IP_IOVA_REUSE=1` 合入主线 `cc4dfe51…`；未设置时原行为不变。
驱动、客户端、anchor 的 ELF 装载段与实测版相同，不另算一次板测。
另在同一 I/P SHA、固定开启 IOVA 复用时，私有候选 `9edd266f…` 只改变压缩 AU 封装：
A 为原 Annex B 加 7 字节尾 AUD，B 为同序同字节的 NAL 加四字节大端长度、无尾 AUD。
两臂各 **120/120** 帧对软件高 8 位逐帧精确并自然 EOF；均为 3840×2160 线性 NV12
单对象，持有与释放后复用均不换 backing，GET/FREE `8/8`、112 命中、无释放错误。
未引入第二输出或额外整帧写入，也不靠下一提交或假 EOS 才完成当前 AU。
另做一对无回读独立 DRM 导入测量：**40.173 → 46.605 fps**（2.987078 → 2.574805 s）。
计时轮的 `NO_BITSTREAM` 总次数 **244 → 116**，实际休眠及 SDK 内部发布未单独测量。
这只是一对，未达 60，不替换既有三轮成绩、不代表原片 B 或原厂 OMX。
见 `.qa/hevc-ip-length4-ab-hil.Q04CxTvh/{verified.txt,framing.tsv}`。
另用同一试验二进制与同一输入做 **AB、BA、AB 三对**，不包含先导结果。无回读独立 DRM
导入 A 为 **36.762 / 36.722 / 38.059 fps**（中位 **36.762**、最慢 **36.722**），
B 为 **45.435 / 47.107 / 46.034 fps**（中位 **46.034**、最慢 **45.435**）。
六轮均 120/120 到自然 EOF，同 backing、IRQ 和映射配平；三对均有收益，但最慢未达 60。
这是同一 I/P 的独立私有 A/B，不替代原片 B 或主线既有成绩。
见 `.qa/hevc-ip-length4-perf-hil.HBsdkrzt/{verified.txt,framing.tsv}`。
采用相同独立 DRM 消费的另一轮 B 分段诊断，120 帧全窗 **2.638 s**，其中独立 DRM
导入和关闭 **0.259 s**。`send+receive` 共 **2.343 s**，已经包含驱动打包到同步提交返回的
**2.153 s**；该窗口内差额 **0.190 s**，不能全部归到 FFmpeg 或硬件。
只优化 DRM 这一段不足以把同一串行窗缩短到 2 秒，且不把省略消费当作达标。
诊断用不同客户端，不替换三轮；各段墙钟不是 VE 忙时。
见 `.qa/hevc-ip-length4-client-timing-hil.UYNOYEVo/verified.txt`。
移除诊断的纯功能候选 `7c53dd8e…` 再验默认未设和显式开启两臂各 **120/120** 像素精确、
自然 EOF、239 次单对象 PRIME2 导出、映射配平，未测速。见
`.qa/hevc-ip-length4-mainline-hil.3dUDoX6X/verified.txt`。
已原样合入 Rust 主线 `f2eb0dab…`，仅显式 `LIBVA_CEDARC_HEVC_IP_LENGTH4=1` 启用，
默认仍为 Annex B＋尾 AUD。重建驱动和客户端的 ELF `SHF_ALLOC` 节与纯功能板验版逐节相同，
匹配 anchor 全文件相同；AArch64 `-Werror` 与 `make -j6 rust-check` 通过。不将旧诊断版
三对测量记为此版本测速。见 `.qa/hevc-ip-length4-integrated.07f54cOL/`。
再用同消费的一轮 B 核实轮询开销：120 帧全窗 **2.628 s**，其中空 Decode 调用实测
**2.399 ms**、原休眠 **234.307 ms**，合计只占该轮超过 2 秒预算部分的 **37.72%**。
即便假定两段全部消除、其它成本不变，仍需 **2.391 s**；不再盲调轮询。
118 个稳态 AU 的成功 Decode 调用均值 **13.835 ms**，是 SDK 墙钟而非硬件忙时；
内部发布时刻仍未知。见 `.qa/hevc-ip-length4-decode-timing-hil.augcg9Mo/verified.txt`。
已核现有完成边界：VA 在 `vaEndPicture` 内提交当前 AU 并等待完成，`vaSyncSurface`
随后只核状态。原生原片流水线则在 `NO_BITSTREAM` 时返回喂包循环，并在物理 EOF 后
自然排空，不是同一 I/P 测点或同一调度。仅把等待挪到当前串行客户端的 `vaSyncSurface`
不能证明缩短全窗，不做这个改动。length4 的单片 P 复用已有码流两段提交（生成前缀
与已校验的原 VCL），避免连续压缩中间缓冲，IDR/多片仍用旧路径。板验 **120/120**、
自然 EOF、IOVA 配平；无回读同一客户端内钟三对中位 **45.581→46.910 fps**，
两对较快、一对较慢，不称每轮都提速。仅等价减拷贝合入，工作区 `2c4311ca…`
的 26 个可分配 ELF 节同板验 B，原 length4 开关不变。
见 `.qa/hevc-ip-length4-single-p-spans-{hil.TTUoiHPi,ab-hil.kHlG0cR6}/`。

同片追 Tina demo 数字时，另测只缩已校验单片 P 空返回休眠至 1 ms（仍有界，
不等下一提交、IDR 仍用旧路径），像素/清理 120/120，保留逐帧独立 PRIME。
按进程启动至退出的外钟，旧路径三轮中位/最慢 **43.225/41.702**，1 ms
候选 **43.229/43.220 fps**；两对外钟极小负差，未达 demo 的
**51.624/50.540 fps**，不合入。见 `.qa/hevc-ip-length4-poll1-ab-hil.Lnps4Teh/result.json`。
不把不同消费当等开销，不继续盲调轮询。

未复用 VP9 的压缩缓冲 pin：现有 HEVC 在 Render 时保留快照，此后合法的 Map
无需分配；pin 的写时复制会在 Map 新增分配失败点，Render 条件不能排除后续 Map。
保留原路径，无新候选或测速。当前版全 `make -j6 rust-check` 用原 FFmpeg 7.1.5
通过，同片无设备捕获复核了 118 P 的两段字节等价和 2 IDR 的旧路径。
见 `.qa/hevc-ip-length4-single-p-pin/HANDOFF.md`、
`.qa/hevc-ip-length4-host-check.DUYWIlNG/`。

再测同一 I/P 合成 NAL 的**原生 CedarC 单 AU 同步**路径：固定同九库、只用原厂主池，
每个 AU 完成、同 fd 输出、独立 DRM 导入/关闭及归还后才提交下一个。共 **120/120**，
实际可见 **3840×2160**，单主图 split10 NV12；自然 EOF 后真实 EOS 仅确认空尾，
未做硬件像素回读。主循环 **2.360529 s（50.836 fps）**，不含最后空尾检查和销毁。
原生成功 Decode 调用全 120 个平均 **14.513 ms**，同流 VA 对应全 120 个 **14.246 ms**；
没有观察到原生主池使成功 SDK 调用显著更短。两路池和窗口不同，不算倍速、硬件忙时或
原装 OMX 成绩。见 `.qa/hevc-native-ip-synchronous-hil.EioyK8k5/verified.txt`。

**Tina 包内 `vdecoderdemo` 实测（同一 I/P 片）。** 已安装的原样 ELF 与
A733 `.deb` 字节相同，实际加载的九库同包。MP4 仅封装转换为 Annex B，原始
120 个 VCL；未加尾标的首轮只解出/取出 **119/119**，VE0 +119，未计性能。
只在物理文件末尾增加一个 8 B 合法 filler-data NAL（不是图像或 EOS；120 个 VCL
字节不变）作为独立对照后，原 demo（`-codFmat 2 -outFmat 6`、不设帧数上限、
不落盘或显示）每轮均 **120/120**、VE0 +120，报告 3840×2160 NV12。
不带 loader/VA trace，从进程启动至退出三轮 **50.540 / 51.624 / 51.628 fps**，
中位 **51.624**、最慢 **50.540**。demo 自报 `cost` 只显示整秒，不能以 2 秒
反推 60 fps。未做独立 DRM PRIME 导入、像素或裁剪读回；不拿该窗与 VA 内计时
或 OMX 算倍速。两种输入结果分别见 `.qa/tina-vdecoderdemo-hil.zyZ0sN8A/result.jsonl`
与 `.qa/tina-vdecoderdemo-tail-hil.rnK0FxhM/result.jsonl`。

**提交方式与同窗诊断。** Tina demo 的 `rawStreamParser.c` 按 Annex B NAL 提交；
Tina `sbmFrameH265.c` 的 Annex B 路径要到后继起始 NAL 或 EOS 才发布最后一张，
length4 路径发现首片且当前数据用尽即可发布，不要求后继 VA 提交。
`VideoStreamFrameNum` 在公开源码里合计原始队列和已组帧队列，不能作为该 AU
就绪通知。不移植 demo 的预填、虚报 EOS 或猜测 VConfig。

当前 spans 驱动另做一次有 loader 取证、无 VA trace 或像素读回的分段诊断：
仍独立 PRIME **120/120**、自然 EOF、AU61 与 IOVA 账本通过。
同轮外钟 **2928.185 ms**，主循环 **2678.051 ms**，DRM 导入/关闭 **262.942 ms**，
VA 同步/导出/布局检查 **3.374 ms**；循环外 **250.133 ms** 未分段。
即使假设完全隐藏本轮 DRM 时间，其余不变，外钟算术差仍为 **2665.243 ms**。
这是定位，不是无 PRIME 性能、三轮验收或 VE 忙时；不能把剩余差距全部归给 DRM，
也不以客户端流水化替代原客户端的驱动成绩。
见 `.qa/hevc-ip-length4-spans-client-timing-hil.nRM1JFQC/verified.txt`。

一次无 loader/VA trace 的生命周期分段仍完整 120/120、自然 EOF。主循环外
**282.237 ms**，其中 `av_hwdevice_ctx_create` **70.383 ms**、
`avcodec_free_context` **65.771 ms**，这是应用至接口返回的时间，不是纯驱动开销。
另外启动至 `main` **100.892 ms**、最后时标至外侧 `wait` 返回 **42.926 ms**，
不能归入驱动，也不从正式口径扣掉。
见 `.qa/hevc-ip-length4-startup-timing-hil.6Vf4ZMwG/verified.txt`。
收尾保留 SDK reset：客户端归还持图不等于解码 DPB 已解除引用，销毁后的 IOVA
配平也不能反证 reset 前安全。仍在原 VE handle 存活时完成 FREE，再销毁。

板上 `renderD128` 绑定 `powervr`。BSP 的 DRM PRIME 对同设备原生 GEM 可绕过
attach/map；把现有 `/dev/dma_heap/system` 对象导入再导出只会拿回原 DMA-BUF，
不会命中这条快捷路径。换原生 BO 则会在 shmem 新页初始化之后再做一次约
**15.67 MB/对象** 的全量清零（分配时，不是逐帧）；VE0 导入又只返回首个 SG
DMA 地址，不能验证整段 IOVA。两项均未满足现有准入，不改分配器、不做 VE 写入，
也不把源码快捷路径当实测速率。相关 BSP 入口为 `pvr_gem_object_create`、
`drm_gem_prime_import_dev` 和 `map_dma_buf_addr`。

**VE0 等待的一次诊断。** 原驱动及同流，仅 trace 自行启动的客户端：
120 次 `/dev/cedar_dev` `WAIT_VE_DE(0x102,1)` 都回 1，没有 1 秒超时；
120 次独立 PRIME、自然 EOF 和 IOVA 回收不变。该 wait 组墙钟合计
**1614.908 ms**，每次中位 **13.153 ms**，约为同轮带 trace 的
send/receive **66.7%**。VE0 的其余 ioctl 合计 **112.801 ms**；
GET/FREE IOVA 集中在首段、AU61 附近和退出，未发现逐帧反复映射。
ptrace 会扰动墙钟；这些时间不是 VE 忙时、逐帧 IRQ 归因或新的验收分数。
SBM 异步发布仍未取到时间戳，不能把空等全归给它。
见 `.qa/hevc-ip-length4-vewait-hil.JWe7nigC/verified.txt`。

同 SHA SBM 的封装探测只持续到首次判型成功，reset 不重做；公开接口没有 HEVC
length4 提示。`SubmitVideoStreamData` 的分片标志会汇成一条 SBM 记录；改成两条独立
记录则没有原来的一次提交保证，不为缩短启动扫描拆第一 AU。

**HEVC 起始码校验等价减耗。** 现有客户端的独立 `perf cpu-clock:u` 诊断中，
HEVC 校验的滑窗扫描占 **54/268** 个用户态采样，不是墙钟占比。改为用 `memchr`
找 `01` 并核查其前两字节，仍从 slice header 末两字节起拒绝同一 `00 00 01`。
FFmpeg 7.1.5 无设备两路字节一致、边界测试通过；板上 **120/120** 像素精确、
239 次单对象导出、自然 EOF，AU61 和 IOVA **8/8/112** 保持。
独立三对无读回、保留逐帧 PRIME，启动至退出的中位 **41.701→42.460 fps**、
最慢 **40.293→41.719 fps**，三对都快，仍未过 demo 的两项门槛。
只合入这项等价扫描，AArch64 `-Werror`、26 个可分配 ELF 节同板验 B，
工作区 `ad921b29…` 的全 `make -j6 rust-check` 通过，未改板上安装。
见 `.qa/hevc-ip-length4-usercpu-hil.1VcxA9ad/` 和
`.qa/hevc-start-prefix-scan-{HRdwffoY,hil.48eZjb0u,ab-hil.7b5Ffos9,integrated.rrBbXkfh}/`。

**相同参数集复用未提速。** 同片 120 组全相同的 VPS/SPS/PPS，仅在已校验
length4 单片 P 省略 116 组（8,352 B），AU 1/2/61/62 仍送全头。保留原 VCL、
原 token、一次提交、AU61 reset/retry。离线严格 10-bit 像素和板端可见
NV12 oracle 均 **120/120**，239 个单对象导出、自然 EOF 和映射回收通过。
同客户端、逐帧 PRIME、无 trace 的三对外钟，中位 **43.998→43.206 fps**、
最慢 **43.191→43.192 fps**，两对较慢。无可复现收益，不合入，不重跑凑分。
见 `.qa/hevc-ip-length4-ps-cache-{hil.LjlmJ706,ab-hil.nFXBgejP}/`。

**等到发布后仍在休眠。** 用独立自有诊断 anchor 观察真实 `addFramePic` 的
entry/return，未改变厂商库、旧 2 ms 节拍或同步完成。先用实际 loader binding
和同片 120/120 像素证实观测透明，再用同一 ELF 无 loader/VA trace、无读回、
保留逐帧 PRIME 作一次时序诊断。120 个不重叠 AU 窗口各包含一个成功 PUB。
130 次实际休眠 **270.224 ms**，其中 **233.186–233.397 ms** 处在本 AU 已发布
之后（约 **86.3%**）；118 个 P 单列为 **230.289–230.498 ms**。
这个区间不是 SDK 已可解码、实际可省墙钟或性能成绩，不把通知当完成。
见 `.qa/hevc-sbm-publication-hil.ZlDIfwFL/verified.txt`。

**单 P 有界唤醒（私有候选）。** 同代 PUB 只允许在原 2 ms 截止前额外调用一次
SDK；仍空或未完成则等原期限，依旧要求原解码完成/唯一 FBM，不依赖下一 AU。
实板匹配 anchor、**117** 次额外尝试、120/120 像素、239 次导出、EOF、AU61 和
IOVA 回收通过。接着独立三对无读回、逐帧 PRIME、同外钟：
中位 **41.721→45.692 fps**、最慢 **41.709→43.160 fps**；两对变快、
一对变慢，仍未过 **51.624/50.540 fps**。保留隔离候选，不把混合收益当稳定的
主线提速，也不再补跑。见 `.qa/hevc-sbm-wakeup-ab-hil.Mu3KKiXJ/verified.txt`。

**客户端限定为 stock FFmpeg。** 板上 `/usr/bin/ffmpeg` 为
7.1.5-0+deb13u1（`74f28ebf…`），未安装或替换。同片以
`-hwaccel vaapi -hwaccel_output_format vaapi -extra_hw_frames 1`
解码，日志证实 `hevc_vaapi` 初始化与 `Picked nv12 ... for yuv420p10le`；
三轮均 **120/120**、退出 0、自然 EOF、VE0 +120、无 `hwdownload`/第二输出。
进程启动至退出 3.884990/3.482692/3.686508 s，即中位 **32.551 fps**、
最慢 **30.888 fps**（FFmpeg-only decode-only，单轮离散明显）。
但 stock FFmpeg 的 VAAPI→DRM 只是 `vaExportSurfaceHandle` 单次导出并 `close`
fd；`hwcontext_drm` 只 mmap/同步，`null` 丢弃、wrapped_avframe 包装、
`hwdownload` 拷贝。**没有旧客户端每帧独立 render fd 上
`drmPrimeFDToHandle`/`drmCloseBufferHandle` 的消费者**，因此旧“保留逐帧独立
PRIME”的 VA 验收无法由 stock FFmpeg 复现，旧自写客户端成绩只作历史；
也不把 FFmpeg-only 数字与 Tina demo（另一客户端，51.624/50.540）当同客户端比较。
见 `.qa/hevc-ffmpeg-only-baseline.mw4BI5K6/verified.txt` 与
`.qa/hevc-spans-ffmpeg-cli.bw8SkTD2/verified.txt`。

旧 FFmpeg-only 唤醒 A/B 两边都没开 length4，B 实际未武装；原收益判断作废。
同片单次 strace（默认 Annex B，仅诊断、ptrace 墙钟 4.128800 s）显示 120 次
`IOCTL_WAIT_VE_DE` 全返回 1，合计 **1.659815 s**、中位 **13.160 ms**、
最大 30.051 ms；不跨轮扣减，也不拿它判断活跃唤醒收益。

两臂改为都显式 `LIBVA_CEDARC_HEVC_IP_LENGTH4=1`，先实证 B 118/117/117
的武装/领取/额外 Decode。随后同原版 `ffmpeg -f null`、启动到退出、无 trace：
A 中位/最慢 **37.775/36.564**、B **41.565/40.306 fps**，三对全快。
另以同一原版 FFmpeg 经 `vaapi → drm_prime → hwdownload → framehash` 核
120/120 可见 NV12 SHA256 与 PTS（读回不计分）。驱动同步与结尾保持原语义。
已整理为[独立目录、默认关闭的 GNU Make 目标](../README.md#hevc-main10-的可选唤醒构建)；
默认与唤醒重建的可装载代码分别和 A、B 一致，全 `rust-check` 通过，未改板上安装。
随后只计数的一轮确认 **73 次已证空闲映射因 4 槽配额淘汰**，普通非空闲
淘汰/slot steal 为 0；不是 GPU 上屏或性能结果。
见 `.qa/hevc-ffmpeg-length4-wakeup-hil.8qko8GhJ/verified.txt`。

同唤醒配置下只将合格上下文的空闲映射上限 **4→11**，不改 SDK/显示归还证明、
表面数或收尾顺序。原版 FFmpeg 独立读回的 **120/120 NV12 SHA 与 PTS** 一致；
不计其时间。另三对同口径 `-f null` 均快：中位 **39.013→43.214 fps**，最慢
**39.003→40.348 fps**，每轮 GET/FREE/hit **80/80/40→11/11/109**、零释放错误。
仅用于可选唤醒构建的合格上下文，普通构建保持 4 槽。见
`.qa/hevc-ffmpeg-iova11-hil.dHOKyIIs/verified.txt`。
本节环境设置为历史板验配置；当前匹配 SDK 下 length4 和 IOVA 复用默认启用，参见[构建说明](rust.md#构建和选择)。

集成版原版 FFmpeg 的单次文字 trace 同样完成 120/120、自然 EOF、IOVA 11/11/109；
Begin/Render/End 配对 **120/240/120**，无 public SyncSurface/ExportSurfaceHandle。
同轮末日志→状态的含锁上界，End 合计 **1811.113 ms**，Begin **42.118 ms**，
两次 Render 类别合计 **17.540 ms**。非 coded Create/Destroy 无完整打点；
不据此估算 VE 忙时、可省耗时或更新无 trace 的分数。
见 `.qa/hevc-ffmpeg-va-phases.LHJ5Rl3s/verified.txt`。

另用隔离驱动一次同钟分账，未叠加 libva trace/ptrace：120 帧 End 的 **2023.104 ms**
中，SDK `DecodeVideoStream` 调用占 **1855.584 ms（91.72%）**，不是 VE 忙时。
118 个 P 无常规 2 ms 休眠，115 次提前调用都返回 `FRAME_DECODED`；22 次常规休眠
仅见于两 IDR。未找到足够的已证可消除成本，保留同步语义与原三轮成绩，未达 4K60。
见 `.qa/hevc-ffmpeg-end-split.8upazEjQ/verified.txt`。

原 A1 的重排候选 `ba173211…` 前 60 个 AU 解码提交成功（VE0 +60）；交付 58 张可见
3840×2160 的单对象 NV12，逐帧匹配。第 61 个 AU 是第二个 `IDR_N_LP`，`vaEndPicture` 报错，
未见下一次 VE 中断；该版未记录具体拒绝分支，也未进行测速。见 `.qa/hevc-main10-reorder-hil.bGu5BR1z/verified.txt`。
受限重试候选 `b2c2a46a…` 实机确认 AU61 同 backing 忙，独立 IDR 重试一次后通过；AU66 的普通 P 帧仍被忙槽拒绝。
实际交付 63/120 张 3840×2160 线性 NV12，全部匹配并覆盖 IDR 前后，VE0 +65，未达 EOF 和测速门槛。
当前不能据 VA 引用列表推断厂商已归还表面，也不对普通 P 帧 reset；见 `.qa/hevc-idr-reuse-hil.TtK5F4cF/verified.txt`。
租约定位确认 AU66 提交前，旧表面虽已完成解码，但解码和显示两侧都未归还；
AU61 则仅解码侧未归还。延后至真实 FBM 申请时，AU66 两侧仍未归还，驱动拒绝覆写；见
`.qa/hevc-lease-state-hil.JlffJxmQ/verified.txt` 和 `.qa/hevc-late-bind-hil.PqbXQon7/verified.txt`。
原 A1 的 VPS/SPS 重排上限为 2，之前重建为 4，DPB 上限字段均为 4。同一 SHA 的私有对照
恢复原始重排上限，不改 120 个 VCL。真机 **120/120** 帧高 8 位 NV12 精确匹配到自然 EOF；
AU61 仍安全重试一次，AU66 不再忙。三次无回读逐帧独立 DRM 导入均完成 120 帧：
**33.227 / 33.353 / 34.045 fps**；119 次持有重导出和 113 次释放后复用对象均未变化。
证据 `.qa/hevc-reorder-metadata-hil.Su0mg81y/verified.txt`。VA 不传该确切数值，
此实验不证明主线支持任意 B 帧流，也没有达到 60 fps。

**标准 VA 准入复核：仍限 I/P。** 精确 FFmpeg 7.1.5 源码与 A1 原片的离线对照中，
120 个 AU 的参考角色／L0、L1 顺序与旧 libavcodec trace 一致。WPP 的 67 个 entry
points 在各原 VCL 头，不在该客户端留零的 VA 计数字段。VA 只传 DPB `minus1=4`，
不传原 VPS/SPS 的重排上限 2；POC 能核对引用与重排下界，不能恢复该声明。
旧私有 `eos=0` 完成取证依赖另注重排值，且 AU61 仍需忙槽 reset/retry，不能算自然
双归还。该轮为离线核验，见 `.qa/hevc-main10-b-standard-offline.RWxvmpfo/admission.md`。

随后在隔离纯 Rust 候选中用合成 `dpb_minus1=4`、`reorder=4`、`latency=0` 采集原版
FFmpeg A1 板验。**120/120** 当前 AU 的 SDK 完成、同对象绑定和全尺寸 split-10 布局均通过，
AU61 无忙槽或 reset 重试；FFmpeg null 交付 120 张、原时间轴与自然 EOF 通过。
CedarC 取还显示图 116 张，114 张自然完成双侧归还。EOF 时 AU114、118、119、120 仍未
从 CedarC 显示队列取出，退出 reset 清退后无残留。标准 VA 的参数集恢复、自然双侧归还与
逐帧像素仍是准入门槛。见 `.qa/hevc-a1-stock-ledger.2EXhpwV9/verified.md`。

同流单轮分段测量（29.611 fps，不替代三轮成绩）中，稳态 SDK decode **15.123 ms/AU**，
`NO_BITSTREAM` 后休眠 **5.957 ms/AU**，IOVA 申请与释放合计 **2.786 ms/AU**。
SDK 墙钟不等于 VE 忙时，休眠也并非都可省。
见 `.qa/hevc-backend-timing.YOE6SBtJ/verified.txt`。
同一带计时的候选用 2 ms 和 0.5 ms 各跑一次；短间隔先验过 120/120 精确。
缩短间隔使稳态休眠由 9.464 降至 6.785 ms/AU，但增加 858 次 Decode 调用，全片仅省 0.113 秒。
单对结果不足以确认可复现收益，不合入该改动，也不替换原 33.353 fps 的三轮中位。
见 `.qa/hevc-retry-interval-hil.ovbUJwfL/verified.txt`。
原生同源对照首次停在 AU10 的读入／SBM 提交阶段，未完成任何帧，未测得吞吐。
该 AU 恰使累计输入从 2,061,834 增至 2,348,252 字节，超过配置的 2 MiB VBV；
旧日志不足以确认是哪一步失败。后续同容量候选实测为输入缓冲申请受阻，累计重试 27 次，
推进到 AU120；实际解码完成 119 个 AU，显示、导入并归还 117 帧，EOS 排空时耗尽进度预算，
仍不报告 fps。见 `.qa/hevc-native-a1-hil.j4Lvbo3i/verified.txt` 与
`.qa/hevc-native-a1-backpressure-hil.Dzi3ZoSE/verified.txt`。
在 2 MiB VBV 不变的情况下，末尾无进展时有限等待的原生候选单轮完成 **120/120** 帧解码、
显示、独立 DRM 导入和归还，实际可见 **3840×2160**，为同 fd 单对象 split10。
含最后 11 帧的自然 EOS 排空共 **2.020674 秒，59.386 fps**。这是原始 NAL 和 PTS 的原生应用
对照，不是 OMX、VA 或纯 VE 吞吐，也不是像素正确性验证。VA 的 33.353 fps 仍单列。
见 `.qa/hevc-native-a1-eos-wait-hil.ATv48qYb/verified.txt`。
同二进制、同原片的 VA 映射缓存单对板测，两组均 **120/120** 像素精确；只复用已归还的映射，
GET/FREE 由 **120/120** 降到 **14/14**，106 次命中，释放错误为 0。每帧独立 DRM 导入的
全片耗时 **3.745226 → 3.407071 秒**，即 **32.041 → 35.221 fps**。
此单对验证了映射调用减少，不替代三轮成绩、也未达 60 fps。证据 `.qa/hevc-va-iova-reuse-hil.V6V6mGjn/verified.txt`。
同一私有 A1 候选固定开启 IOVA，再单独对照参数集去重。两组均 **120/120** 像素精确，
自然 EOF，输出为 3840×2160 单对象线性 NV12；均为 14 次 GET / 14 次 FREE、释放错误 0。
开启后实际省去 **118 组、8,732 字节**；无回读逐帧独立 DRM 导入各一轮为
关闭 **35.977 fps**、开启 **35.533 fps**。该单对未见收益，去重不合入主线，
也不替代 A1 旧三轮成绩。证据 `.qa/hevc-va-parameter-sets-hil.5nP5Wwpv/verified.txt`。
原片的长度前缀候选两臂已离线验证原 120 个 VCL 及完整软件像素一致。首次板端暂存因
SSH 连接被重置而停止在 runner 之前；两臂均未执行，无新帧数、IRQ 或 fps。
见 `.qa/hevc-a1-length4-ab-hil.m0Sryumq/verified.txt`。它不改变上述原片成绩。
随后复用板存素材的缩小暂存成功，但 A 臂在 VA profile 查询后退出，未装载匹配九库、
未提交解码。该次把 anchor 暂存为符号链接，不符合 `O_NOFOLLOW` 检查；下一次仅更正为
同 SHA 普通文件，不改检查或驱动。见 `.qa/hevc-a1-length4-ab-hil.ipRFIpOK/verified.txt`。
换普通 anchor 后两臂各 **120/120** 像素精确、自然 EOF、3840×2160 单对象线性 NV12，
持有/释放后同 inode，GET/FREE `14/14`、106 命中，PS 省略为零。紧接一对无回读逐帧
独立 DRM 导入为 **35.514 → 43.349 fps**。只验证原片 B/WPP、已知重排深度 2 的
私有路径；单对不替换旧三轮，不算通用 B 或 60 fps 达标。
见 `.qa/hevc-a1-length4-ab-hil.wIJUTYGg/verified.txt`。

配套库 OMX 的第一次无设备预检在 PAUSED 收到崩溃信号，当时 HEVC 插件尚未初始化。
隔离进程随后退出，IRQ 保持不变。
见 `.qa/hevc-omx-matched-hil.TjeU95Nh/{verified.txt,isolated-cleanup.log}`。
补挂私有 `/proc` 后的唯一管线复检仍在 PAUSED 退出（139），自身正常完成进程回收，仍未证实 HEVC 插件加载。
两次预检均停在实际 VE 解码之前。当前系统 SDK 的 Main10 I/P 板测见上文。
预检记录见 `.qa/hevc-omx-proc-check.Z7sxcf3S/actual/`。

离线复核：[主清单](../tests/omx-manifests/a733-full.json)有 15 行，`--plan-only` 展开
7 条管线（4 个接近目标的候选、3 个压力工况），另外 8 行逐行注明跳过原因。
[低规格对照清单](../tests/omx-manifests/a733-controls.json)另有 5 行，3 条管线和 2 个跳过项。
在仓库根执行 `python3 tests/omx_matrix.py tests/omx-manifests/a733-full.json --plan-only` 可复核；不会启动解码器。

本地原始证据（不分发媒体）：`.qa/omx-full-10bit/near-limit/attempt{1,2}.json`（校准后的三份 UHD 流），
`.qa/omx-full-inputs/{manifest.md,measurements.json,SHA256SUMS}`（10 份 8-bit 片及其限制），
`.qa/omx-full-inventory/inventory.tsv`（15 行注册状态），`.qa/omx-full-staging.skWdvGdk/board-check.log`（板端文件校验）。

## 怎么判

[解码输出约束](../AGENTS.md#解码与缓冲区)及[验收与性能规则](../AGENTS.md#验收与性能)统一在 AGENTS.md。
表里的 UHD 是 3840×2160 项目测点，和手册另列的 4096×2304 不是同一工况。

历史 VP8 v0 `1920×1080p60`、约 8 Mbps 样片：600/600 帧正确、VA **148.6 fps**。
这是尺寸和帧率基线，**不是 40 Mbps 行的成绩，也不是 OMX 实测值**。
[芯片手册规格](A733-SPEC-PERFORMANCE.md)和[以往 HIL 基线](HIL-MATRIX.md)保留作旁证。

## VP8 v0：接近截图 40 Mbps 上限的同流实测

板 `radxa-cubie-a7a-gpu`，输入 SHA-256 `74024c8e3a474844b6a01ff0d8f10cdcfffa6df647814777c46745035e833bef`。
1920×1080p60，10 秒、600 帧、5 个关键帧；视频净荷平均 **38.426 Mbps**，
1 秒滑窗峰值 **39.873 Mbps**。此测试没有用无效字节填充，也不声称平均恒定 40 Mbps。

### 原版 FFmpeg 与原装 OMX：同片进程外窗

原版 FFmpeg 7.1.5 使用 `0.1.0-6` 提取驱动，原装 `omxvp8videodec` 使用
`OMX.allwinner.video.decoder.vp8`。在同一 boot、同一 IVF 上分别独立读回，
**各 600/600** 可见帧 SHA 与软件一致，
可见均为 1920×1080，PTS `i/60`（OMX 按实际纳秒量化），自然 EOF/EOS。VA 为线性 NV12；
OMX 实际仍为 1920×1088 单对象 YV12 DMA-BUF，按 CropMeta 验可见区。

| 无读回通路 | 三轮 fps，按每对编号 | 中位 / 最慢 fps |
|---|---|---|
| 原版 FFmpeg `wrapped_avframe -f null` | 112.506 / 115.735 / 111.407 | **112.506 / 111.407** |
| 原装 OMX → `fakesink`，仅观察帧数与元数据 | 120.412 / 118.031 / 119.220 | **119.220 / 118.031** |

交错三对，均启动至退出、不限速，最慢轮均超 60 fps。输出格式、客户端与消费路径仍不同，
**不算差速，也不认定性能追平**。见 `.qa/vp8-stock-ffmpeg-omx-pair.rXzX1GVd/verified.txt`。

离线按已验 SHA 核对原装路径：GstOMX 的 VP8 DMA-BUF 模板只给 YV12／NV21；匹配
`libOmxVdec` 初始化及更新主格式均向 Cedar 写 `PIXEL_FORMAT_YV12`，无已证原生单主
NV12 路。读回中按 NV12 顺序计算 SHA 不改变布局。外窗定义虽同，OMX 的逐帧元数据探针
与 FFmpeg 包装、丢弃和归还仍不等价；不准入重跑或计算差速。见
`.qa/vp8-stock-ffmpeg-omx-pair.rXzX1GVd/native-nv12-offline.md`。

原装 Tina `vdecoderdemo` 也未通过本片准入：A733 包内同 SHA ELF 的 `-codFmat`
没有 VP8，raw parser 不读取原 IVF 帧长和 PTS。`-outFmat 6` 只请求 NV12；旧 HEVC
首图打印不证明 VP8 的真实单主布局。无文件输出模式仍持图并在归还前等 2 ms，不视为
等同 FFmpeg null 消费。未接板或复测。见
`.qa/tina-vdecoderdemo-hil.zyZ0sN8A/vp8-native-offline.md`。

### 历史独立 DRM 导入与 `fakesink` 探针

| 通路 | 帧与输出 | 实测 |
|---|---|---|
| Rust VA，`cedarc_rs` | 正确性单跑 600/600 个可见 NV12 哈希与软解一致；测速同步后 PRIME2 导出、独立 DRM 导入，无像素回读 | **125.90 / 123.83 / 128.52 fps**；中位 **125.90**，三次均超过 60。每次 600 帧，599 次持有期重导出、597 次对象复用均未更换 backing。 |
| Allwinner OMX → `appsink` → 独立 DRM 导入 | 同 boot、同 SHA，三轮各 600/600、可见裁剪 1920×1080，每帧单对象 YV12 DMA-BUF，无映射或格式转换；均自然 EOS 并成功回到 NULL | 计至末帧导入 **131.989 / 131.382 / 130.490 fps**；若计至总线 EOS 则为 **131.837 / 131.251 / 130.367 fps**。OMX 客户端是 PyGI，计时含 PLAYING/preroll；Rust 输出 NV12，客户端另查重导出／复用。可对照应用路径，不将差值归因为硬件性能。 |
| Allwinner OMX，本板私有 factory `cedarcqaomxvp8dec` → `OMX.allwinner.video.decoder.vp8` | 无软件回退，输出协商为 YV12 DMA-BUF、1920×1088，帧带 `GstVideoCropMeta`；`fakesink` 收到 600 帧并正常 EOS | 单轮 4.548 秒（约 131.9 fps）；该轮不读取裁剪值、不校验像素、不做独立 DRM 导入，**不能直接对 Rust 算快慢百分比**。 |
| 同一 OMX 组件，历史独立导入小窗 | 确认单 fd、Y/V/U stride 1920/960/960、可见裁剪 `(0,0,1920,1080)`；3 帧均成功导入 DRM，按真实平面提取的可见像素与同源软件参考 3/3 相同 | 该次提前停止后管线退回 `NULL` 超时（124），当批未取得独立导入连续吞吐；不影响后来完整自然 EOS 的 `fakesink` 记录。 |

板上默认 registry 未注册截图中的 `omxvp8videodec`。本次使用进程私有 OMX 配置，
没有改 `/etc/cedarc.conf`（`enable_scaledown_while_4k=1`），也没有安装或替换厂商插件。
本轮 Rust 驱动 SHA-256 前缀 `800f89aa`。每次完整 600 帧的解码器 IRQ 增加 1200，编码器 IRQ 不变。
OMX 额外小窗超时后的只读观察为 VE0 `active`、VE2 `suspended`、模块引用 0，
未发现设备持有进程；不据此诊断内部 engine 引用，不重试、不写 PM 或强制复位。
原始证据：`.qa/omx-board.OidZrOza/`；输入与软件真值：`.qa/omx-ref-fixture-vp8/`。
两条 UHD `scale=0` 与三轮 VP8 独立导入补测：`.qa/omx-followup.bVwdGn5C/verified.txt` 及同目录原始日志。

`make omx-vp8-fixture` 可生成同一规格的自有样片、软件哈希和码率 JSON。
Make 配方固定了编码速度设置以便重现；该配方样片为平均 **38.434 Mbps**、1 秒峰值
**39.857 Mbps**，不是上述已板测 SHA 的文件。换样片须用它自己的软件参考并重新测速。

### HEVC Main8 尾速阶段与 11 槽映射默认（2026-12-09）

最终包的临时阶段 trace 使用包 `2a7242bf…`／驱动 `cf9bd01f…`，boot
`6625d281…`，120 个 AU 全部通过。尾窗输出间隔中位 18.512 ms。
SDK `DecodeVideoStream` 中位 **11.414 ms**、SBM 入队 0.451 ms。
映射和 `reap` 呈双峰，60 帧中 33 帧新映射，映射中位 **4.409 ms**、
均值 2.386 ms，命中帧约 0.02 ms；`reap` 中位 **2.310 ms**、均值
1.716 ms。整轮 `MAIN8_IOVA get=69/free=69/hits=51/free_errors=0`。

FBM 池有 11 个表面。4、6、8、9、10、11槽三轮尾速中位依次为
`54.105／61.662／70.740／69.852／69.543／69.656 fps`。GStreamer
native-memory 在8槽已经饱和为 `get/free/hit=9/9/591`，FFmpeg
hwdownload 继续从11槽获益，因此正式默认覆盖完整11表面池。
正式11槽包对旧4槽包的三对逐对提升为
**30.04%／28.19%／29.05%**。正式包与同boot原装OMX交错三对为 VA
**69.610／69.481 fps**、OMX **56.455／56.288 fps**，VA 中位／最慢
领先 **23.30%／23.44%**。

旧4槽与11槽各跑120帧
`hwdownload,format=nv12`，framehash 完全相同 `f9b96ffe…`，PTS 一致。
600 帧 framehash 也完全相同 `61982ad3…`，IOVA 从
`480/480/137` 降到 `206/206/411`。
目标 mpv 路径用 `--profile=fast --hwdec=vaapi --vo=dmabuf-wayland --untimed --frames=120` 通过，保持 `hwdec-current=vaapi`、
`current-vo=dmabuf-wayland`、`vaapi[nv12]`，decoder/frame drop 均为0。
Main8 普通构建默认11槽。Main8 11槽验证包为 `96d164fa…`／驱动
`5c2ffced…`；交错结果来自只加入 VP8 分支前的 `42873a30…`／
`b60cbbb0…` 验证包。证据在
`.qa/tail-speed-20261209/remote-hevc-stream-trace/`、
`.qa/tail-speed-20261209/remote-main8-idle11-ab/` 与
`.qa/tail-speed-20261209/remote-main8-idle11-pixels/`、
`.qa/tail-speed-20261209/remote-main8-idle11-pixels600/`、
`.qa/tail-speed-20261209/remote-main8-slot-curve/`、
`.qa/tail-speed-20261209/remote-main8-default4-vs11/`、
`.qa/tail-speed-20261209/remote-main8-default4-vs11-pixels/`、
`.qa/tail-speed-20261209/remote-main8-slot11-final-mpv/` 与
`.qa/tail-speed-20261209/remote-main8-final-va-omx/`。

### HEVC Main10 I/P 11槽映射默认（2026-12-09）

普通、非重排 Main10 I/P 的已归还映射上限由4提高到11。该批重排 A1
仍为4，后续另行提升。
最终包 `65e0f51d…`／驱动 `398fd5c0…` 对基线
`96d164fa…`／驱动 `5c2ffced…`，在 boot `59db682d…` 的
95.448／98.815 Mbps UHD60 I/P 上交错三对。最后60个输出间隔为：

| 臂 | 三轮 fps | 中位／最慢 |
| --- | --- | ---: |
| 4槽基线 | `48.632／47.071／48.095` | **48.095／47.071** |
| 11槽最终包 | `67.410／64.348／63.374` | **64.348／63.374** |

中位／最慢提升 **33.79%／34.64%**。每轮 IOVA 由
`80/80/40` 降为 `11/11/109`，零释放错误。独立读回
120/120高8位 NV12 与参考逐帧相同、PTS `1/60`、自然 EOF；
目标 mpv 120帧保持 `dmabuf-wayland vaapi[nv12]`，双 drop为0，
VE0/VE2 `+120/+0`。证据在
`.qa/main10-idle11-final-20261209/`。

10秒600帧复测中，实时腿 dropped 485，`decoder-frame-drop-count=0`；
`--untimed` 腿两种 drop 均为0，两腿 VE0/VE2 `+600/+0`。实时丢帧仍在
KWin/PVR 呈现消费侧，记录在 [`linux-aw2511/mpv.md`](../../linux-aw2511/mpv.md)。

### HEVC Main10 A1 重排11槽默认（2026-12-09）

A1 重排路径的已归还映射上限随后由4提高到11。当前正式包
`4e78daea…`／驱动 `d5832781…` 对上一正式包 `65e0f51d…`／驱动
`398fd5c0…`，在 boot `59db682d…` 的 A1 600帧 Main10 I/P/B 片上
交错三对。只取最后300帧：

| 臂 | 三轮 fps | 中位／最慢 |
| --- | --- | ---: |
| 4槽 | `42.288／40.844／41.234` | **41.234／40.844** |
| 11槽 | `53.050／53.070／52.839` | **53.050／52.839** |

中位／最慢提升 **28.66%／29.37%**，三代配对全为正。IOVA 由
`392/392/208` 降为 `41/41/559`，零释放错误。独立读回
600/600高8位 NV12，PTS/DTS `0…599`、3840×2160、自然 EOF、
VE0/VE2 `+600/+0`；退出后 `refcnt=0` 且无媒体进程。
`make rust-check` 为39/39。证据在
`.qa/hevc-reordered-idle11-ab-20261209/`。目标 mpv 的
`--untimed` 120帧无drop；实时腿 decoder drop为0、显示侧drop为85，
两腿保持 `dmabuf-wayland vaapi[nv12]`且无copy，证据在
`.qa/hevc-reordered-idle11-mpv-20261209/`。

随后对标准 FFmpeg 的 `-extra_hw_frames 4/8/16` 各跑两轮600帧。
八轮 IOVA 均保持 `41/41/559`，尾速中位变化 `-0.38%～+1.44%`，
最慢轮变化 `-0.27%～+1.11%`。该选项没有扩大当前动态FBM池，
因此没有超过11个有效对象可供更高槽位命中。证据在
`.qa/hevc-reordered-pool-probe-20261209/`。

当前正式包的单轮相位诊断进一步显示，尾窗 VE 等待占70.52%、
SDK占73.53%，IOVA GET/FREE合计仅1.32%。300帧诊断尾速为52.350 fps，
与未追迹正式值接近。剩余差距位于同步VE等待、End内非SDK工作和End间隙，
不是槽位缓存。证据在 `.qa/hevc-reordered-idle11-phases-20261209/`。

尾窗343个`perf`样本中，`hevc::has_start_prefix` 占6.81%，
MutexGuard析构3.54%，参数集0.64%，slice span校验0.34%；
高占比libc地址对应memcpy/memmove。把64字节SIMD扫描
改为全切片 `memchr(1)` 的三对尾速中位仅 `+0.095%`，逐对中位
`+0.074%`，最慢轮 `+0.134%`；穷举和600/600像素通过后仍因噪声撤回。
证据在 `.qa/hevc-prefix-memchr-ab-20261209/`。

### VP8 8槽映射默认（2026-12-09）

VP8 的已归还映射上限按边际效应设为8。boot `e068dcb9…` 上最终包
`96d164fa…`／驱动 `5c2ffced…` 对旧4槽包 `42873a30…`／驱动
`b60cbbb0…` 交错三轮。4槽尾速为 `107.830／108.232／108.217 fps`，
8槽为 `118.364／119.280／118.401 fps`；组中位由 **108.217** 提高到
**118.401 fps（+9.41%）**，最慢由 **107.830** 提高到
**118.364 fps（+9.77%）**，三对逐对提升为
`+9.77%／+10.21%／+9.41%`。GStreamer IOVA 由
`204/204/396` 变为 `7/7/593`，三轮 `free_errors=0`。

同 boot、同包的严格 VA／OMX 交错三对为 VA
`118.394／118.936／118.533 fps`、OMX
`121.637／112.789／121.880 fps`。组中位／最慢差为
**−2.55%／+4.97%**；OMX 第二轮形成其最慢值。

600 帧 `hwdownload,format=nv12` 的旧4槽/最终8槽 framehash 完全相同，
SHA-256 为 `364dd0ce…`，PTS一致。FFmpeg 路径的 IOVA 由
`468/468/132` 降为 `337/337/263`。目标 mpv 路径
`--profile=fast --hwdec=vaapi --vo=dmabuf-wayland --untimed --frames=120`
rc=0，保持 `hwdec-current=vaapi`、`current-vo=dmabuf-wayland`、
`vaapi[nv12]`，decoder/frame drop 均为0。

历史曲线还测过 12、16、20、24槽，尾速均落在约117–119 fps；8槽已是
该 GStreamer 客户端的边际点。H.264 的4、8、12、16、20、24槽也均停在
约108–110 fps，继续保留4槽。证据在
`.qa/tail-speed-20261209/remote-vp8-idle4-vs8/`、
`.qa/tail-speed-20261209/remote-vp8-final-va-omx/`、
`.qa/tail-speed-20261209/remote-vp8-idle4-vs8-pixels/`、
`.qa/tail-speed-20261209/remote-vp8-final-mpv/` 与
`.qa/tail-speed-20261209/remote-h264-vp8-idle-curve/`。

### MJPEG marker 扫描：逐字节到 `memchr`（2026-12-09）

当前 boot 的 MJPEG `fakesink` perf 显示，驱动的首要 CPU 热点是
`jpeg::scan_size` 对整帧 entropy data 的逐字节扫描。候选保留原有 stuffing、
RST、EOI 和尾随零校验，只把候选起点定位改为 libc `memchr(0xff)`。

完备性测试逐组合比较旧实现，覆盖长度 0–5、marker/data 字符集、
`last=false/true` 和两组 restart interval。`make rust-check` 为
**39 passed / 0 failed**，JPEG optimal／restart 夹具的 entropy 字节和软解帧不变。

同 boot baseline `0d746bad…`／驱动 `fb92eee0…` 对候选 `40da7beb…`／驱动
`867f965e…`：

- GStreamer `VAMemory` 两批共 12 对，组中位 **61.241 → 71.051 fps（+16.02%）**，
  逐对提升中位 **+16.32%**，最慢轮 **+5.64%**。
- FFmpeg 主口径 6 对，中位 **62.260 → 65.647 fps（+5.44%）**，
  5/6 对为正，最慢轮 **+5.68%**。
- `vaEndPicture` 每帧线程 CPU **2.302 → 1.334 ms**，300 帧合计
  **0.672930 → 0.386438 s**。同步 VE 等待保持约 2.40 s。
- instructions 中位降低 **22.2%**，`scan_size` 从驱动首要热点
  降到约 0.8%。300 帧像素哈希完全相同 `4c0f990e…`。

候选同批稳定 VA 为 72.702／72.498 fps，OMX 中位 88.651 fps，剩余约 −18.2%。
证据在 `.qa/mjpeg-memchr-ab-20261209/`、
`.qa/mjpeg-memchr-ffmpeg-ab-20261209/`、`.qa/mjpeg-decode-pacing-20261209/`
与 `.qa/mjpeg-gst-perf-20261209/`。

2026-12-09 在最终包尾速口径重新确认了这段分账。一次性内部 trace 使用
包 `7db85949…`／驱动 `4e15fe56…`，300 个 AU 全部通过。尾窗单 AU 中位
8.748 ms，其中 SDK `DecodeVideoStream` 为 **8.156 ms**，FBM 映射
0.029 ms、SBM 入队 0.504 ms、取图归还 0.025 ms，空读和显式休眠均为 0。
相邻输出间隔中位 14.206 ms，扣除驱动内阶段后约 **5.46 ms** 位于公共
VA 调用之外，主要是 GstVA JPEG parser 与管线侧。公共 timeline 中最后
Render 到 End 为 0.035 ms，End 返回到下一次 Begin 为 4.572 ms。现有
`LIBVA_CEDARC_DEC_FINE_POLL=1` 累计九对尾速 A/B 为组中位 **+0.50%**、
逐对中位 **+0.45%**、7/9 为正，最慢轮 **+1.46%**，继续默认关闭。
trace 构建随后撤回，当时正式包恢复为 `40da7beb…`／驱动 `867f965e…`。证据在
`.qa/tail-speed-20261209/remote-mjpeg-stream-trace/` 与
`.qa/tail-speed-20261209/remote-mjpeg-fine-poll-ab6/`。

2026-12-10 当前最终包 `af91b44e…`／驱动 `097ea8c0…` 在 boot
`caeaf310…` 的完全 stock 三轮为 VA `72.699／72.380 fps`、OMX
`95.346／95.041 fps`，VA低 **23.75%／23.84%**。同 boot 的旧包
`4e78daea…` 与当前包三对 A/B 为逐对中位 **−0.25%**、最慢轮
**+0.37%**，没有当前包回归；两包都出现约67与73 fps双相。当前包的
999 Hz profile 为1554样本、丢失0，`gst_jpeg_parse` self **55.65%**、
项目驱动 self **1.63%**、最大驱动单点0.16%；instructions 513.63M与
旧boot 513.39M基本相同。证据在
`.qa/mjpeg-current-final-20261210/`、`.qa/mjpeg-package-ab-20261210/`
与 `.qa/mjpeg-current-perf-20261210/`。

AVC 的 `perf` 同时显示 `h264::Reader::skip_plain` 占约 24%，于是1080p试验用
`memchr(0x00)` 跳过无零区间。6 对 native-memory 的组中位为 baseline
87.672、候选 91.041 fps（+3.84%），但逐对提升中位只 **+1.56%**，
仅 3/6 对为正，且 `perf stat` 的 instructions 中位没有下降，该1080p候选
当时撤回。证据在 `.qa/avc-memchr-ab-20261209/`
与 `.qa/native-codec-perf-20261209/avc/`。

2026-12-09 只按尾速重测：`memchr(0x00)` 四组共 12 对中 8/12 为正，
逐对中位 **+0.81%**，范围 `+7.68%～−6.00%`；16-byte 两字块候选三对
逐对中位 **−0.69%**。后续4K Annex B profile把同一函数推到整轮
**20.22%**，最终有界`memchr(0x00)`零搜索在8对4K尾速中把组中位／最慢
由**35.953／35.206 fps**提高到**37.100／36.756 fps
（+3.19%／+4.40%）**，1080p三对未退化。4K profile的driver self由
**28.80%降到4.40%**，`skip_plain`由**20.22%降到1.40%**。
`plain_zero_skip_matches_the_byte_walk`已进入41项聚合门禁。证据在
`.qa/tail-speed-20261209/remote-avc-ab/`、
`.qa/tail-speed-20261209/remote-avc-memchr-current-ab*/`、
`.qa/tail-speed-20261209/remote-avc-skip16-ab/`、
`.qa/avc-uhd-memchr-ab-20261209/`、
`.qa/avc-uhd-memchr-confirm-20261209/`与
`.qa/avc-uhd-memchr-perf-20261209/`。

AVC 在 boot `6625d281…` 的尾速阶段 trace 使用包 `e7d0bd5b…`／驱动
`49161e73…`，150 个 AU 全部通过。尾窗相邻输出间隔中位 9.415 ms，
单 AU 驱动内中位 8.161 ms，其中 SDK `DecodeVideoStream` 为
**7.579 ms**，映射 0.024 ms、入队 0.410 ms、取图归还 0.018 ms。
每个 AU 固定一次 `NO_BITSTREAM`，随后 25 µs `nanosleep` 实测 0.131 ms。
最后 Render 到 End 为 0.026 ms。历史 `sched_yield` 自旋已证明没有稳定
收益。trace 构建已撤回，当时正式包恢复为 `40da7beb…`／驱动 `867f965e…`。
证据在 `.qa/tail-speed-20261209/remote-avc-stream-trace/`。

原厂 JPEG `InitializeVideoDecoder` 的只读审计得到 `codec=257`、`pixel=4`、
`align=16`、`display=4`、`smooth=3`、`disp_error=1`、`gpu_valid=1`。
当前 VA 的 align 已一致，只有 FBM `2/2` 对 `4/3`。把 JPEG 改为 `4/3`
后，两批 12 对中两臂都出现约 63 fps 与约 73 fps 的固定双档；八次诊断的
JPEG IOVA 均为 `get=2/free=2/hits=298`，与档位无关。快档上限没有改变，
慢档候选还出现更差离群值，因此 `4/3` 已撤回。证据在
`.qa/jpeg-omx-vconfig-20261209/`、`.qa/jpeg-fbm43-ab-20261209/` 与
`.qa/jpeg-iova-mode-20261209/`。

VP8 的旧 perf 描述「单点最高不足 1%」已撤回。按8槽改动前 perf 包 Build ID
`1067edff…` 重新映射后，349 个样本覆盖 238.174M cycles，其中 27 个
顶层驱动样本合计 17.681M cycles，占整轮 **7.42%**。最大单点
`vpx::vp8_control` 占整轮 **2.03%**，`stream_submit_spans` 占 1.16%，
`vpx::vp8_frame_from_va` 占 0.94%，`render_picture` 占 0.84%。其余
提交、取图和归还路径分散。该短采样只用于 CPU 归因，不替代尾速 A/B。
该批次正式包 Build ID 为 `2e20b18c…`；相对该 perf 包先后只改变 VP8、
Main10 I/P 与 A1 重排的空闲映射保留上限。
证据在 `.qa/tail-speed-20261209/remote-vp8-perf/` 与
`.qa/tail-speed-20261209/final-symbols/`。

VP8 的后续阶段 trace 使用包 `abffa320…`／驱动 `0520722a…`，600 个 AU
全部通过。尾窗单 AU 中位 7.230 ms，其中 SDK `DecodeVideoStream` 为
**6.567 ms**，FBM 映射 0.028 ms、SBM 入队 0.457 ms、取图归还 0.022 ms，
600 帧空读和显式休眠均为 0。公共 VA trace 的 600 次 `vaEndPicture`
合计 4.755 s，中位／p95 为 7.263／9.797 ms，线程 CPU 中位 0.880 ms。
最后 Render 到 End 为 0.026 ms，End 返回到下一次 Begin 为 1.814 ms。
现有 `LIBVA_CEDARC_DEC_FINE_POLL=1` 三对逐对
`+0.33%／+0.16%／−3.27%`，没有收益。trace 构建随后撤回，当时正式包恢复为
`40da7beb…`／驱动 `867f965e…`。证据在
`.qa/tail-speed-20261209/remote-vp8-stream-trace/`、
`.qa/tail-speed-20261209/remote-vp8-pacing/` 与
`.qa/tail-speed-20261209/remote-vp8-mjpeg-fine-poll-ab/`。

HEVC Main8 native-memory perf 的首要驱动热点仍是
`hevc::has_start_prefix`（2.08%）。试验把 64-byte NEON 扫描替换为
glibc `memmem(00 00 01)` 后，墙钟受快慢相位影响看似提高，但 instructions
中位从 **395.2M 增至 623.3M**，用户 CPU 也上升，因此已撤回。证据在
`.qa/hevc-native-perf-20261209/` 与 `.qa/hevc-memmem-ab-20261209/remote/`。

MPEG‑4 的 FFmpeg VA perf 中驱动样本分散，单点最高约 0.28%；
`mpeg4::has_start_code` 约 0.26%，没有值得重写的热点。证据在
`.qa/mpeg4-ffmpeg-perf-20261209/`。

mpv 0.40 的默认 `hwdec-codecs` 不含 MJPEG。默认目标命令对 MJPEG 会软件
解码并在上传阶段失败。显式加 `--hwdec-codecs=mjpeg` 后，最终包 120 帧
rc=0，保持 `hwdec-current=vaapi`、`dmabuf-wayland ... vaapi[nv12]`、
decoder drop 0 和 VE0 `+122`。证据在
`.qa/mjpeg-dmabuf-wayland-smoke-20261209/`。

MPEG‑4 原始 MP4 的 Simple Profile 在 mpv 中以 `coded_width=0` 失败；
加 `--demuxer-lavf-probe-info=yes` 后，1080p 原始 MP4 的实时 300 帧
显示侧掉 9 帧，`--untimed` 为 0，两腿 decoder drop 均为 0，
VE0/VE2 `+300/+0`，保持 `dmabuf-wayland vaapi[nv12]`。
同一压缩码流无损 remux 为 AVI 或 MKV 后，两者都通过 100 帧
`dmabuf-wayland vaapi[nv12]`、VE0 `+102`。1080p MPEG‑4 ASP AVI
通过 100 帧、VE0 `+103`。因此这是容器相关的 mpv/FFmpeg 初始化边界，
不是 VA 解码缺失。证据在 `.qa/mpeg4-mpv-samples-20261209/remote/`
与 `.qa/mpeg4-container-probe-20261209/remote/`。

`0x0` 最小表面尺寸候选同样失败于 FFmpeg 的
`IMGUTILS: Picture size 0x0 is invalid`，且未创建 VA context、surface
或 VE IRQ。候选源码已撤回。证据在
`.qa/mpeg4-zero-min-mp4-20261209/`。

720×576 MP4 与同流 MKV remux 仍在 VA 初始化后触发 KWin/PVR
display-fd 错误，证据在 `.qa/mpeg4-mpv-option-probe-20261209/remote/`。
最终包八项 100 帧 mpv 矩阵均为 VAAPI + `dmabuf-wayland vaapi[nv12]`、
decoder drop 0，证据在
`.qa/standard-mpv-final-matrix-20261209/remote/`。

## VP9 Profile 0 exact UHD60 的已归还 IOVA 映射复用（2026-12-09）

VP9 P0 旧通用路径每 AU 重新 `mmap` 完整输出对象并执行 IOVA GET/FREE。
300 帧阶段诊断的最后 150 AU 中位总时间为 `16.039 ms`，其中 mapping
`2.519 ms`、reap `3.113 ms`、SDK decode `10.063 ms`。纯 FFmpeg
`wrapped_avframe -f null` 未发生 `DMA_BUF_IOCTL_SYNC`，也没有项目整帧
CPU 复制。

精确 `3840×2160` P0 随后启用与 H.264/VP8 相同的双归还证据链，只保留
同一 FBM 池、同一 generation、同一 backing、已完成、SDK 已归还且显示
队列已归还的 mapping。600 帧 UHD60 同包 A/B 关闭复用尾速
`51.502／52.431／50.551 fps`，开启复用
`77.489／77.290／77.042 fps`。最终无诊断包三轮尾速
`77.533／77.914／77.084 fps`，中位／最慢 **77.533／77.084 fps**。

620 个 AU 的 IOVA 账本为
`get=26/free=26/hits=594/free_errors=0`，
`bind_verified=620 complete_sets=620`。软解与复用关/开硬解的完整
600 帧 `framemd5` 相同，SHA-256 `b166f601…`。

同源原装 `omxvp9videodec` 在 `AW_AFBC_MODE=1` 下协商全尺寸
3840×2160 YV12 DMABuf、`afbc=1`，最后 300 间隔为
`61.457／59.779／59.913 fps`，中位／最慢 **59.913／59.779 fps**。
两条客户端路径不同，只作绝对尾速参考。目标 mpv 的 untimed
frame/decoder drop 为 0，实时 decoder drop 为 0、显示侧 drop 112。
证据在 `.qa/vp9-p0-iova-reuse-ab-20261209/`、
`.qa/vp9-p0-iova-reuse-final-20261209/` 与
`.qa/vp9-p0-omx-reference-20261209/`。

## H.264 exact UHD 的已归还 IOVA 映射复用（2026-12-09）

H.264 的精确 `3840×2160` 与 `4096×2304` 随后采用与 VP9 P0 相同的双归还
证据链。只复用同一 FBM 池、同一 generation、同一 backing，且当前 AU 已
完成、SDK 和显示队列均已归还的映射。空闲缓存固定 4 槽，避免把非稳定
槽位曲线转成默认状态。

300 帧 4K30 Constrained Baseline 的同包 A/B 使用候选包
`4e4b0feb…`／驱动 `9f92e50c…`、boot `01cc4317…`：

| 路径 | 三轮尾速 | 中位／最慢 |
| --- | --- | ---: |
| 复用关闭 | `38.463／39.058／38.712 fps` | `38.712／38.463 fps` |
| 复用开启 | `55.434／52.970／55.722 fps` | `55.434／52.970 fps` |

开启臂中位为关闭臂的 **143.194%**。软件、关闭与开启三份完整
`framemd5` 相同，SHA-256
`97c237f93e2aa40ff43d8547985f7030f9b447a732051b1d500606ce60e011ac`；
开启臂 IOVA 为 `get=2/free=2/hits=298/free_errors=0`。

最终包 SHA-256 `af1af989…`、驱动 `8793379f…`、Build ID `a1657eae…`。
boot `ccc078c3…` 的 stock GStreamer 交错三轮中，3840 CB 为 VA
`52.411／51.141 fps`、OMX `43.724／43.419 fps`，VA 领先
**19.87%／17.79%**；4096 High I/P 为 VA `48.326／46.758 fps`、OMX
`39.439／39.101 fps`，VA 领先 **22.53%／19.58%**。原版 FFmpeg
单解码线程最后 150 帧为 CB `54.978／54.911 fps`、4096 High I/P
`46.928／46.908 fps`。

4/8/12/16 槽没有稳定收益曲线：4K CB 的 4 槽已命中 `297/300`，8 槽只少
一次 GET；4096 High I/P 四档均为 `30/30/270`；Main/High B2 也无稳定
改善。因此默认保留 4 槽。

boot `74b507b4…` 的最终默认包门禁覆盖 3840 CB、Main B2、High B2、
High 四切片和 4096 CB/Main B2/High B2，7 个功能点的完整软硬
`framemd5` 均相同。mpv 3840 CB 两腿和 4096 untimed 腿 frame/decoder
drop 均为 0；4096 实时腿 decoder drop 0、显示侧 drop 1。
所有腿保持 `dmabuf-wayland vaapi[nv12]`。

修正测试脚本后，性能批次在新 boot `ccc078c3…` 从头重跑，最终板端
harness rc=0；4 个 warm-up、12 个正式 GStreamer run 和 1 行表头合计
17 行，全部正式运行 rc=0。

证据在 `.qa/avc-uhd-iova-reuse-ab-20261209/`、
`.qa/avc-uhd-iova-slot-curve-20261209/`、
`.qa/avc-uhd-iova-reuse-final-20261209/` 与
`.qa/avc-uhd-final-default-gate-20261209/`。

## Jellyfin HEVC UHD60 8bit／10bit／HDR10 对照（2026-12-10）

板上三个同族文件均为 3840×2160p60、1797 帧、29.95 秒、约 39.37 Mbps、
`has_b_frames=0`。原版 FFmpeg 使用单解码线程和最后300帧尾窗：

| 文件 | FFmpeg 尾速中位／最慢 | mpv 实时显示侧 drop | decoder drop |
| --- | ---: | ---: | ---: |
| BT.709 Main 8bit | **69.348／69.345 fps** | 228 | 0 |
| BT.709 Main10 | **57.996／57.578 fps** | 474 | 0 |
| BT.2020/PQ HDR10 Main10 | **58.023／58.001 fps** | 483 | 0 |

三条 `--untimed` 均为 frame/decoder drop 0。输出保持
`dmabuf-wayland 3840x2160 vaapi[nv12]`，`hwdec-current=vaapi`，
无 `vaapi-copy`。HDR10 的 decoder format 和 VO reconfig 均保留
`bt.2020-ncl/bt.2020/pq/limited`。

同源 stock `omxhevcvideodec`（AFBC=1）交错三轮为8bit
`58.842／58.817 fps`、10bit `58.180／57.078 fps`、HDR10
`57.015／56.502 fps`。VA相对OMX为
**+17.85%／+17.90%**、**−0.32%／+0.88%**、
**+1.77%／+2.65%**。客户端内存路径不同，只作同源绝对参考；结论是
Main10约58 fps上限同样存在于原装OMX。

10bit profiler 的 IOVA 为 `get=100/free=100/hits=501`。同包
`nDecodeSmoothFrameBufferNum=2/3` A/B 的 IOVA 都是 `100/100/501`，
尾速中位／最慢只从 `57.565／57.230` 提高到
`57.666／57.596 fps`，即 **0.17%／0.64%**，低于2%门槛，候选已撤回。
原装 OMX 对 HDR10 文件使用 `display=4/smooth=3`、AFBC10bit。当前线性
NV12 合同下只把 FBM 改为 `4/3` 仍保持 `100/100/501`，三对尾速全部
下降，组中位／最慢 **−1.05%／−0.69%**，同样恢复 `2/2`。

证据在 `.qa/hevc-jellyfin-sdr-ffmpeg-tail-20261210/`、
`.qa/hevc-hdr10-ffmpeg-tail-20261210/`、
`.qa/hevc-jellyfin-sdr-mpv-20261210/`、
`.qa/hevc-hdr10-mpv-20261210/`、`.qa/hevc-main10-profile-20261210/`
、`.qa/hevc-main10-smooth3-ab-20261210/` 与
`.qa/hevc-jellyfin-omx-tail-20261210/`。

随后用主树诊断把 smooth `2/3/4/6` 扩展到实际 **11/12/13/15面**。Main10
六轮600帧untimed中，smooth3对2的逐对中位仅提高 **1.496%**、组中位
**1.594%**，smooth4为 **1.386%／1.143%**，均低于2%门槛。实时三轮drop
中位中，HDR10为`480/475/474`（2/3/6），Main10为`429/455/432`，没有
一致收益。首次压力曾见smooth2一次surface max-exceeded，但v2交叉批
2/3/4各6/6通过，无法稳定归因于池大小。默认继续smooth2和11个空闲映射；
诊断代码已撤回，主树重构建包恢复`af91b44e…`。证据在
`.qa/hevc-smooth-slots-display-20261210/`。

此前两次偶发surface错误码11又做了30个独立Main10进程、每进程300帧的
创建审计。30/30通过、无软件回退，473条`vaCreateSurfaces2`记录的最高
在用槽为 **18/64**、最小空闲46，没有复现错误码11，也未接近固定64槽
上限。因此不扩大`MAX_SURFACES`；审计代码已撤回。证据在
`.qa/surface-limit-audit-20261210/`。

当前 H.264 显示归还最终包 `af91b44e…`／驱动 `097ea8c0…` 在 boot
`caeaf310…` 重跑了 BT.709 10bit／8bit。VA最后300帧为
**57.091／56.877 fps** 和 **69.000／68.880 fps**；同 boot OMX为
`57.258／56.962` 与 `58.489／58.318 fps`，VA差分别为
**−0.29%／−0.15%** 和 **+17.97%／+18.11%**。两条 `--untimed`
mpv frame/decoder drop均为0，首画面到EOF约57.1／63.0 fps。实时交错三轮
显示侧drop，10bit为 `442／372／348`、8bit为 `12／10／10`，两路decoder
drop全为0；输出保持 `dmabuf-wayland vaapi[nv12]`。证据在
`.qa/hevc-jellyfin-final-20261210/` 与
`.qa/hevc-jellyfin-realtime-repeat-20261210/`。

### Jellyfin HEVC HDR10／Main10／Main8 同批（2026-12-10）

当前最终包 `af91b44e…`／驱动 `097ea8c0…` 在 boot `caeaf310…` 把三条
Jellyfin UHD60 40M 文件重新放进同一批次。原版 FFmpeg 和原装 OMX 各完成
9个正式600帧尾窗，mpv完成3个untimed和9个实时600帧播放：

| 文件 | VA中位／最慢 | OMX中位／最慢 | VA差 | 实时三轮drop |
| --- | ---: | ---: | ---: | --- |
| BT.2020/PQ HDR10 Main10 | **57.567／57.223 fps** | **56.747／56.458 fps** | **+1.44%／+1.35%** | `488／482／468` |
| BT.709 Main10 | **57.252／57.206 fps** | **57.465／57.315 fps** | **−0.37%／−0.19%** | `479／413／467` |
| BT.709 Main8 | **69.508／69.244 fps** | **58.658／58.504 fps** | **+18.50%／+18.36%** | `207／245／212` |

所有mpv腿decoder drop为0，保持
`dmabuf-wayland 3840x2160 vaapi[nv12]`，HDR10元数据完整到达
compositor。三条untimed同样无frame/decoder drop，但首画面到成功结束只有
`40.609／49.579／57.061 fps`。Main8服务端VA尾速为69.508 fps，说明其
零drop播放仍低于60的损失不在解码块。HDR10 untimed IOVA为
`502/502/99`，Main10为`105/105/496`，显示归还节奏会限制映射复用。
当前边界位于VA表面归还与dmabuf-wayland/KWin/PVR呈现消费，尚不能单独
归责VA export或GPU。

板端stock GStreamer没有`vah265dec`，同客户端VAMemory隔离无法建立；
`--vo=null`会拒绝VA device并回退软件解码，已剔除。批末`refcnt=0`、
VE0/VE2 suspended、无媒体进程。证据在
`.qa/hevc-jellyfin-threeway-current-20261210/`与
`.qa/hevc-jellyfin-boundary-isolation-current-20261210/`。

Main10 I/P的11/12/16/32空闲映射上限审计均保持
`get=100/free=100/hits=501`，尾速为`56.8–57.2 fps`。拒绝原因稳定为
`disp_ret=98`、`failed_dropidle=2`，cache扩容无效。补充HEVC显示归还
slot标记的候选未改变IOVA，600帧framemd5与基线相同，已撤回。证据在
`.qa/hevc-main10-idle-limit-20261210/`、
`.qa/hevc-ip-display-return-ab-20261210/` 与
`.qa/hevc-ip-return-audit-smoke-20261210/`。

为确认I/P单picture分支是否少排了显示队列，又做了一个进程私有
`LIBVA_CEDARC_HEVC_DISPLAY_DRAIN=1`候选。它通过48/48 host测试，但板上
120帧日志为`batches=0 outputs=0 extra=0 invalid=0`，说明目标Main10
文件实际走已经排空队列的B/重排`reordered_display()`。当前`disp_ret=98`
对应从未进入显示队列的参考picture，不能安全标成display-return。候选
源码和测试已撤回，主树重新构建仍为`af91b44e…`；证据在
`.qa/hevc-display-drain-ab-20261210/`。

当前正式包 `af91b44e…`／驱动 `097ea8c0…` 在 boot `caeaf310…` 复验
HEVC Main8 第二个独立 IDR 延后绑定。120帧
`-threads:v 1 -extra_hw_frames 1` 完成，尾窗 **69.342 fps**，
VE0/VE2 `+120/+0`，Main8 IOVA `4/4/116`。120/120 可见 NV12 SHA-256
与软件和原装 OMX 参考一致。证据在
`.qa/hevc-main8-p1-current-20261210/`。

当前正式包的七码流标准 FFmpeg 矩阵覆盖 AVC、HEVC Main8、HEVC Main10 I/P、
VP8、MJPEG、VP9 P2 和 MPEG-4，各120帧共 **840/840** 帧参考哈希匹配。
全部运行 rc=0、VE2 不变，最终 `refcnt=0`、两引擎 suspended。证据在
`.qa/current-codec-matrix-final-20261210/`。

当前正式包的八条标准 mpv 零拷贝路径也全部通过。AVC、HEVC Main8/Main10、
VP8、VP9 P2、MJPEG、MPEG-4 Simple/ASP 均保持
`hwdec-current=vaapi`、`current-vo=dmabuf-wayland` 和
`vaapi[nv12]`，decoder drop 全为0。证据在
`.qa/standard-mpv-final-current-20261210/`。

当前正式包的VP8同boot三轮为VA `118.195／117.484 fps` 对OMX
`112.523／110.884 fps`，VA中位／最慢领先 **5.04%／5.95%**。
OMX三轮出现约110.9–112.6与126.1 fps两个相位。证据在
`.qa/vp8-current-final-20261210/`。

## H.264 多 picture 显示归还标记（2026-12-10）

三 B 重排长片中，SDK 显示队列当前返回的 picture 往往对应较早的重排帧，
旧逻辑只把当前解码顺序的 selected surface 记为 display returned。
600 帧基线因此只记录 127 次显示归还，IOVA 执行 474 次 GET/FREE。

新逻辑在成功 `put` 前按 picture 定位精确 slot，`put` 成功后标记该 slot
的显示归还，同时保留原 selected-frame 回退。额外标记只对
`≤1920×1088` H.264 启用，exact UHD 继续使用原语义。

| 样片 | baseline | candidate | 提升 |
| --- | ---: | ---: | ---: |
| 150帧1080p60短片 | `108.228 fps` | `118.135 fps` | **+9.15%** |
| 600帧三B长片 | `93.214／92.801 fps` | `104.488／104.294 fps` | **+12.10%／+12.39%** |

短片对同 boot OMX 低 **3.28%／1.87%**；长片对 OMX 从约 18% 缩到
**7.81%／7.82%**。长片 IOVA 由 `474/474/126` 降为
`173/173/427`，600/600 完整 `framemd5` 相同。exact UHD 三轮 A/B
没有稳定回退，更新后的 4/8/12/16 槽无效，默认继续 4 槽。目标 mpv
1080p 150 帧实时和 `--untimed` 的 decoder/frame drop 均为 0。

单独省掉 selected 回退的候选会让短片退化约 7%，已撤回；关闭额外标记的
exact UHD 回退也必须保留。证据在
`.qa/avc-display-return-reordered-ab-20261210/`、
`.qa/avc-display-return-short-ab-20261210/`、
`.qa/avc-display-return-short-va-omx-20261210/`、
`.qa/avc-display-return-final-va-omx-20261210/`、
`.qa/avc-display-return-uhd-ab-20261210/`、
`.qa/avc-display-return-final-gate-20261210/` 与
`.qa/avc-display-return-mpv-1080p-20261210/`。
