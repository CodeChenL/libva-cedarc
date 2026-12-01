# A733 能力与验收口径

下表记录开发范围和实证，不是 `vainfo` 广告清单。“匹配”指满足本路径需要的 ABI、依赖与接口；
SHA 标识板测样本和产物，不是能力开关。能力上报、缓冲区和验收的通用规则见 [AGENTS.md](../AGENTS.md)。

| 方向 | 组合 | 当前证据或限制 |
|---|---|---|
| 解码 | H.264 Constrained Baseline | A733 已验证独立 IDR 走硬件，NV12 PRIME2 导入，像素与软解相同。不是完整的 CB profile 验收。 |
| 解码 | H.264 Main / High | 转译覆盖逐行 8-bit、I/P/B、POC 0/2。High L4.2 1080p60 单片样片用原版 FFmpeg 与原装 `omxh264dec` 各验 **150/150**，可见像素逐帧 SHA 与软解一致，核对原时间轴和自然结束。原版 FFmpeg NV12 `-f null` 中位／最慢 **73.316／73.222 fps**，原装 OMX YV12 `fakesink` **90.172／87.391 fps**。 |
| 解码 | H.264 High 10 | 原样 FFmpeg 7.1.5 的 VA 参数经私有离线转译，60/60 VCL 和严格软解 10-bit 显示序 SHA 一致。原生单主确实接受 NV12 外池，但像素抽样与软件 `>>2` 不符，亮度样点与 YV12 的失配一致。主线未开放 VLD；此像素阻断与 [末帧 FIXME](OMX-DECODE-TARGETS.md) 分开。 |
| 解码 | HEVC Main10 | 匹配 anchor 与 CedarC 九库通过校验后，只开放已验 Main10 UHD I/P。length4 与空闲 IOVA 复用默认开启。`0.1.0-13` 配 Tina 1.5.5 系统 SDK 实板输出 3840×2160 单对象 NV12，120/120 帧匹配软件 `>>2`，PTS/DTS 与自然 EOF 通过。95.448/98.815 Mbps 样片无读回三轮中位／最慢 **47.600／47.582 fps**，未达 60。B 帧仍为私有实验。 |
| 解码 | HEVC Main（8-bit） | 匹配九库后自动开放 3840×2160 单片 IDR/I、P，输出单主线性 NV12，默认使用四字节 NAL 长度。Annex B 已用原版 FFmpeg 验 25 fps 短片 40/40、近百兆 UHD60 120/120。两种分帧均通过近百兆片 120/120 全帧像素、PTS 与自然 EOF。无读回 A/B 中位／最慢 **33.522／33.075 → 41.722／41.711 fps**，目标为 60 fps。 |
| 解码 | JPEG Baseline | 已板验小图 320×256 及 1920×1080 的逐行 4:2:0 单扫描 MJPEG。1080p60 同片原版 FFmpeg 与原装 OMX 各 300/300，可见像素 SHA 逐帧相同，均自然结束。`0.1.0-9` 在匹配的八个实载库下默认复用三个已归还映射。原版 FFmpeg NV12 `-f null` 三轮中位／最慢 **88.028／87.527 fps**。原装 OMX YV12 `fakesink` 同片为 **88.781／88.773 fps**。 |
| 解码 | MPEG‑2 Simple / Main | 320×256 的 Simple 独立 I 图像在同一预导出 DMA-BUF 内与软解的各分量最大差 1。FFmpeg 7.1.5 的 VAAPI 客户端对原 MKV 交付一帧并到达 EOF；保留 `AV_EF_EXPLODE`，只禁用硬解不更新计数的**软件**错误隐藏。裸 ES 最后一个 VA slice 携带 sequence-end 时的拒绝已修复，离线与无结束码版本重建为相同 AU，尚未重做板测。主线只开放小图逐行 Simple I；Main 私有候选在 1080p30 首 I 绑定后，未从 SDK 得到当前图完成，不开放连续 GOP。 |
| 解码 | VP9 Profile 0 | 板上 6 帧 8-bit 样片逐显示帧与软件 NV12 哈希完全一致；独立无回读运行 6/6 DRM 导入成功。不推及 Profile 2 或长流。 |
| 解码 | VP8 Version0_3 | 匹配厂商插件时默认启用，仍只接受版本 0 码流。隐藏 alt-ref 样片 72 个可见帧逐帧匹配软解。另用 libvpx 实际编码的 v0/v1/v2/v3 各自板测：v0 为 60/60；v1–3 首帧均被拒绝，0 个 VE 中断。`VAProfileVP8Version0_3` 是一个 VA 枚举，并非四个版本都已支持。 |
| 解码 | VP9 Profile 2 | 限真 10-bit 4:2:0 的 3840×2160 子集，核对实际 split‑10 布局后输出单对象只读高 8 位 NV12。`0.1.0-11` 的原版 FFmpeg 对固定 UHD60 IVF 在 `-i` 前加 `-nofind_stream_info -threads:v 1`，**120/120** 帧与软件 `>>2` 一致，原 PTS/DTS 和自然 EOF 通过。三轮 `-f null` 中位／最慢 **60.800／60.572 fps**。见[提交分段及线程对照](OMX-DECODE-TARGETS.md#vp9-p2-的实际提交与输入解码线程)。 |
| 解码 | MPEG‑4 Part 2 Simple | 流式路径限精确 176×144 或 1920×1080、8-bit 逐行单包 I/P 且无 resync，走 XVID `0x10a`。1080p60 压力流单主 NV12 与原装 OMX 可见像素 **300/300** 精确一致、自然 EOF；优化后同口径三轮独立 PRIME，中位 VA 100.145／OMX 99.065 fps，不证明 L5 合规。 |
| 解码 | MPEG‑4 Part 2 Advanced Simple | 同命名空间五库匹配才自动上报；限 1920×1080 单包 I/P。原版 FFmpeg 实板 **300/300** 可见 NV12 SHA 与同流原装通用 OMX 一致，原包 PTS 全缺、自然 EOF。压力流 `-f null` 中位/最慢 **86.240/84.991 fps**，不计 L5 合规，不与旧独立 PRIME 比速度。 |
| 解码 | H.263 Baseline | 普通短头的 QCIF/CIF I/P 子集仅在调用方提供原始头的前 7 字节时验证通过；普通 VA 缓冲不能区分会改变 P 帧像素的 UMV 位，不广告。 |
| 编码 | H.264 High `EncSlice` | 原版 FFmpeg `hwupload` 已验 **1280×720 High L4、1920×1080 High L4.2**，各 60/60、单片 I/P、GOP30、自然 EOF、严格软解。1080p 仅容许已写入的 CMA 上传面与 1088 行编码 context 配合，须实际裁剪到 1080；不放宽 PRIME2。请求 CBR 8 Mbps，实测 1.850072/2.065312 Mbps；`0.1.0-7` 同片三轮中位／最慢 **59.789/59.684 fps**，仅验证该 1080p30 软件上传工况，不计 UHD 或原厂差速。 |
| 编码 | H.264 High UHD `EncSlice` | 3840×2160p30 High L5.1 软件上传子集无需 UHD 开关。原版 FFmpeg `-async_depth 1` 输出 60/60，GOP30、自然 EOF、严格软解，VCL 与原生同样本逐包一致。三轮中位／最慢 **20.735／19.608 fps**，低于 30 fps。 |
| 编码 | HEVC Main | 显式 PPS 的私有请求已验固定单图 1080p 连续 60 IDR，不代表通用客户端、CBR 或主线支持。原版 FFmpeg 实板验收仍缺，见[编码对照](ENCODE-TARGETS.md)。 |
| 编码 | JPEG Baseline `EncPicture` | 原版 FFmpeg `hwupload` 已验 320×256 NV12 的 60/60 帧，严格软解 Y/U/V 最大误差各 1。`0.1.0-11` 另经 `LIBVA_CEDARC_JPEG_UHD=1` 验证 3840×2160p15 Q50，60/60 同原生整流、自然 EOF、严格软解。同步预热文件中位／最慢 **19.942／19.543 fps**，密封内存输入 **20.431／19.532 fps**。 |
| 编码 | H.264 Baseline / CB / Main | 参数转译已备；原厂 BP/MP 1080p L4.2 各实际返回单 IDR、SPS/PPS 符合请求，但严格软解均失败。CB 未做同轮板验；VA 不开放这三种编码。 |

不纳入 A733 当前软件交集：VA 虽定义 VC‑1、AV1 等 profile，但现有 CedarC
2.0/1.0.7 包没有相应的硬解插件。VP8 编码不能由 `VENC_CODEC_VP8`
枚举推出，A733 v2 编码设备表并未启用它。HEVC Main10 编码也缺少已验证的
10-bit 输入方案。参照 A733 User Manual §14.1–14.2、SDK `vencoder/vencoder.c`
与实际设备包，而不是只参照 libva 枚举。

MPEG‑2 Main 的 B 帧转译已用含 14 个 B 图像的 25 帧闭合 GOP 样片验证：
提供可信显示序号时，重建流逐显示帧与原流一致。普通 VA 提交不包含该序号，
故不把这项测试算作板端或通用 VLD 的 B 帧支持（见 `tests/test_mpeg_jpeg.md`）。

**MPEG‑4 插件映射：** A733 SDK 的 Linux OMX 适配器
`libcedarc_v2.0/openmax/vdec/src/omx_vdec_aw_decoder_linux.c:288–289` 把
`OMX_VIDEO_CodingMPEG4` 映射为 `VIDEO_CODEC_FORMAT_XVID`（`0x10a`）；CedarX
的 `libcore/parser/mov/CdxMovAtom.c:1085–1092` 对 `mp4v` 做相同选择。
`VIDEO_CODEC_FORMAT_MPEG4`（`0x104`）不是这条路径：板上该插件走短头
解析并在请求图像缓冲前失败。不能用它的注册成功或失败替代 `0x10a` 的板测。

**H.264 High 跨 GOP 验收：** BBB 1080p60 原片前 360 帧与同一 MP4 的软解逐帧一致。独立的无回读测试中，360 帧完成解码、同步和 DRM 导入共 4.022 秒（约 89.5 fps）；354 次释放后重用均保持同一 DMA-BUF 对象。这不是显示性能或 DRAM 带宽测量。

**HEVC 运行库兼容性。** `0.1.0-13` 配 163 板原系统 SDK 的 Main10 I/P 首帧验收失败。
同为 `1.0.7`，原系统 FBM（`4e62691f`）与新装 FBM（`711db0ea`）的 `VideoPicture` 等大，
但前者为 `pMetaData` 分配 64 B，后者为 24,856 B；共用的 HEVC 插件（`6adc1bba`）要求后者的容量。
这是元数据 ABI 差异，不是由 SHA 推断的能力。当前驱动没有公开容量查询可据以拦截，**不要在该不兼容组合上使用此路径**。
见[同片取栈与容量核对](OMX-DECODE-TARGETS.md#hevc-main10-元数据-abi)。

**板端状态：** 新内核 `6.6.98-16+edid1-aw2511` 下 VE0 和 VE2 均绑定 `sunxi-cedar`，`/dev/cedar_dev_ve2` 已出现；授权后普通用户也能访问 `/dev/dma_heap/reserved`。可枚举三个编码入口不等于编码成功；实测情况见 [HIL 矩阵](HIL-MATRIX.md)，不是另一个驱动的 `/dev/video1` 测试。

**编码输入：** [CMA 输入限制](../AGENTS.md#编码与零拷贝)是当前驱动的合同，不是 VE2
硬件只能读 CMA 的结论。此前板上 `/dev/dma_heap/reserved` 为 `root:root 0600`；
恢复 VE2 不等于应用已经拥有合规的输入 fd。
