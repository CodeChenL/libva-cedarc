# A733：按官方规格验收 libva-cedarc

本文仅记录芯片手册的理论上限及辅助测试；用户指定的解码主基准是[官方 OMX 实测矩阵](OMX-DECODE-TARGETS.md)。例如本页 VP8 的 8 Mbps 样片不算完成 OMX 的 40 Mbps 行。

本页的对比对象是本驱动的 VA-API + DMA-BUF 通路，不是裸 VE、Cedrus/V4L2 或显示合成器。
手册给出最高能力，不保证任意码流都以这一速度运行；[验收与性能规则](../AGENTS.md#验收与性能)见 AGENTS.md。

## 依据

- Allwinner *A733 User Manual* V1.00：§14.1 编码，印刷 pp.637–638（PDF 页 658–659）；§14.2 解码，印刷 pp.639–640（PDF 页 660–661）。本地文件 `A733_User Manual_V1.00.pdf`，SHA-256 前缀 `cdd77e5779d3`。
- Allwinner *A733 Datasheet* V1.01：§3.5.1–3.5.2，印刷 p.12（PDF 页 29）；首页为概述。文件 `A733_Datasheet_V1.01.pdf`，SHA-256 前缀 `21bcbb12f736`。
- 两份原件均在 `/work/tina/docs/A733/Hardware硬件类文档/芯片手册/`，不随项目分发。解码按 User Manual 的**具体宽高**，不把所有 “8K” 统一成 7680×4320。编码章节只写 “4K”，没有给出确切宽高；若选择 3840×2160，应明确标为本项目的 UHD 测点。

## 解码目标与缺口

| 编码格式 | 官方最大速率测点（解码） | 本驱动证据 / 缺口 |
|---|---|---|
| H.264 Baseline / Main / High，L5.1 | **4096×2304，30 fps，8-bit** | 当前上限 1920×1088。BBB High 显示 1080p、约 97 fps 不等于此项达标。 |
| HEVC Main / Main10，L5.2 | **8192×4352，24 fps，10-bit** | 既有匹配九库下，原版 FFmpeg 验证了 UHD I/P 的 Main8、Main10 全帧和像素，均未达 60 fps。Main10 输出同对象高 8 位 NV12；不从 UHD 外推 8192×4352。 |
| VP9 P0 / P2，L6.1 | **8192×8192，24 fps，10-bit** | 真 P2 10-bit 已在 UHD 验证原版 FFmpeg 120/120 全帧及高 8 位 NV12；UHD60 无读回中位/最慢 51.611/51.589 fps，未达 60，未测试 8192×8192。 |
| VP8 | **1920×1080，60 fps** | **v0 已在该测点通过**：600/600 帧像素哈希一致；三次实测 **149.30 / 147.78 / 148.60 fps**，最慢一次也超过 60。v1–v3 不包含在此结论。 |
| MPEG‑4 SP / ASP，L5；XVID | **1920×1080，60 fps** | Simple、真 ASP HD 单包 I/P 已分别与同流原装 OMX 匹配可见像素；ASP 原版 FFmpeg `-f null` 三轮最慢 84.991 fps。越级压力片只测该工况，不计 L5 合规；专用 XVID OMX 元素未注册。 |
| MPEG‑2 Main Profile / High Level | **1920×1080，60 fps** | 只开放最大 704×576 的 Simple 独立 I；profile、画面尺寸与帧型覆盖均不同。 |
| MJPEG（Datasheet 也列 JPEG） | **1920×1080，60 fps** | 手册另列的 16384×16384 是最大图像尺寸，不带此帧率。当前只开放小尺寸 baseline 4:2:0。 |
| H.263 Baseline | **1920×1080，60 fps** | 标准 VA 路径未开放。 |

手册还列 AVS2 **8192×4608@24、10-bit**，以及 MPEG‑1、Sorenson Spark、
AVS/AVS+ 等 1080p60；不能映射到本发行栈的已验证 VA profile 时，不写成性能失败或通过。
WMV9/VC‑1 的 User Manual 详列 **1080p30**，Datasheet 合并项写 **1080p60**；
两个说法分别保留，当前厂商包没有可用 VC‑1 VA 路径。
10-bit 是上述手册**速率行**的条件，不表示 HEVC Main 或 VP9 P0 自身是 10-bit profile。

**H.264 的 level 与吞吐要分列。** 4096×2304 的逐行图像每帧有 256×144 =
36,864 个宏块；30 fps 相当于 1,105,920 MB/s（这里 MB 是 *macroblock*，
不是 megabyte）。H.264 Annex A 的 L5.1 `MaxMBPS` 为 983,040，所以不能
把该尺寸的 30 fps 码流随意标为合规 L5.1。可用合规 L5.1、24 fps 输入
在不按播放时钟限速的情况下测能否每秒解出至少 30 帧，再用 L5.2、30 fps
输入独立覆盖源速率；两次分别报告，保留手册原列值，不改 SPS 标签。

在本板的原生 CedarC 首帧检查中，4096×2304 的 Constrained Baseline 输入得到
全尺寸线性 NV12：裁剪范围 `(0,0)–(4096,2304)`，stride 4096，UV 偏移
9,437,184，图像大小 14,155,776 字节。厂商内部只建立一个帧缓冲池。
这证明该配置未把输出尺寸减半；单帧元数据不证明 VA 输出像素或 30 fps 吞吐。

## 编码目标与缺口

板端原厂和 Rust VA 的逐工况结果另见 [编码对照矩阵](ENCODE-TARGETS.md)。

| 编码格式 | 官方标称上限 | 本项目应如何验 |
|---|---|---|
| H.264 Baseline / Main / High，L4.2 | **4K@30 fps** | 分开报告 profile；实读 SPS/PPS、严格解码多帧输出，再测编码吞吐。不能用单个低分辨率 IDR、也不能用 High 代替 Main/Baseline。手册把 level 和 4K 并列；实测需报告实际 level，不改头来匹配。 |
| HEVC Main，L5.0 Main Tier | **4K@30 fps** | 目标不含 Main10 编码。实际 PPS 与 VA 请求不一致则拒绝，诊断码流可软解也不算 VA 验收。 |
| JPEG/MJPEG Baseline，顺序 DCT | **4K@15 fps** | 实测需区分单张 JPEG 的正确性与连续 MJPEG 吞吐。手册另列 **64 MP 单张抓拍**，不代表 64 MP@15。 |

当前编码路径仍限受支持的 CMA NV12，编码入口上限为
1920×1088；即使先打通单帧也不能标为 4K 编码达标。解码与编码的单项最高值
不能相加作为并发承诺；两份文档均未给本组测试的并发组合、时钟或内存带宽基线。

**低分辨率编码基线（不是官方速率测点）：** H.264 High 的 320×256、Level 4.0
全 IDR 和 GOP 30 I/P 分别为 629.8 和 721.0 fps；同尺寸 MJPEG Baseline
质量 50 为 523.5 fps。各运行 3×120 帧、逐次严格软解通过。质量 100 时厂商 JPEG
量化表与请求不符，驱动拒绝发布。可复核的 HEVC Main 小图日志仅记录 `vaEndPicture`
错误 10，未留实际 VA 参数或厂商 PPS，不能据此判定 PPS 不符；未通过编码验收。

### VP8 实板证据

内核 `6.6.98-16+edid1-aw2511`，Rust 驱动 SHA-256 前缀 `4be88317`。
使用 1920×1080p60 的 8-bit 4:2:0 VP8 v0 运动样片，10 秒、5 个关键帧、595 个 P 帧；
原始 IVF 的 SHA-256 为 `f782c75e63bd7e602a44ccc304694bbcfc55c6f0b26f73df577c572b6a99014b`。
正确性单跑 600 个可见帧；测速每次导入 600 帧，耗时分别为 4.018635、4.060200、
4.037682 秒。每次独立运行 VE0 中断增加 1200，599 次持有期间重导出、597 次释放后
重用均未更换对象；结束时 VE0 和 VE2 均为 `suspended`。这是 DMA-BUF 消费路径的
实测，不保证任意码流或长时间热稳态。

可在主机运行 `make spec-vp8-fixture` 生成同规格样片及配套软件哈希。
上面的实测使用已[归档](../archive/pre-pure-rust/README.md)的 `stream_decode`。
原版 FFmpeg 的 `-f null` 不执行独立 DRM 导入，测得的时间应单列。编码器版本变化
可能产生不同输入；正确性比较使用对应样片的参考哈希。

## 测量口径

通用测量规则见 [AGENTS.md](../AGENTS.md#验收与性能)。本页旧吞吐使用独立 DRM 导入，
不是原版 FFmpeg `-f null` 的数据。JPEG/MPEG‑2/MPEG‑4 的历史小样像素结果按逐分量误差保存。
