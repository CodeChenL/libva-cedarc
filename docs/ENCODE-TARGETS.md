# A733 编码对标：官方规格、板上原厂、Rust VA

依据 Allwinner *A733 User Manual* V1.00 §14.1（PDF 658–659，SHA-256 `cdd77e5779d3c69d…`）
及 *A733 Datasheet* V1.01 §3.5.2（PDF 29，`21bcbb12f736944f…`）。两者的编码项均未给
`4K` 的确切宽高或数值码率。以下用 **3840×2160** 作为项目 UHD 测点，不把测试输入的
8-bit NV12 或所选码率写成官方限定。解码结果另见 [官方 OMX 对照](OMX-DECODE-TARGETS.md)。

| 工况 | 官方指标 | 板上原厂实际输出尺寸与 fps | Rust VA 实际输出尺寸与 fps |
|---|---|---|---|
| AVC Baseline | 合列 L4.2、最高 4K@30 | 4K 未测；1080p L4.2 单 IDR 子测点有包，严格软解失败，无可报告 fps | 未开放 Baseline 编码；不以 High 代替 |
| AVC Main | 合列 L4.2、最高 4K@30 | 4K 未测；1080p L4.2 单 IDR 子测点有包，严格软解失败，无可报告 fps | 未开放 Main 编码；不以 High 代替 |
| AVC High | 合列 L4.2、最高 4K@30 | **3840×2160 High L5.1，60/60，28.775 fps**（最慢 28.440，未达 30）；历史预填 CMA 的原生 CedarC L4.2 1080p 子测点 113.220 fps，非 OMX | 原版 FFmpeg 软件上传 **3840×2160 High L5.1，60/60，中位 20.735 fps**（最慢 19.608，未达 30）；历史私有 PRIME2 中位 27.437 fps（最慢 26.325） |
| HEVC Main | L5.0 Main Tier，最高 4K@30 | **3840×2160 Main/Main Tier L5.0，GOP30、60/60、37.852 fps**（最慢 37.149）；请求 1 Mbps，实际净荷均值/峰值 13.794/14.103 Mbps | 私有显式匹配 **3840×2160 Main/Main Tier L5.0、IDR→首 P 2/2**，原头、两包及软解像素同原生两帧；主线未开放 UHD，未测速 |
| MJPEG Baseline 顺序 DCT | 最高 4K@15 | 原生 **3840×2160、60/60，26.941 fps**（最慢 26.773） | 原版 FFmpeg 软件上传 **3840×2160、60/60，19.942 fps**（同步落盘并预热，最慢 19.543），同源字节与原生一致。历史私有 PRIME2 中位／最慢 26.023／25.169 fps。 |
| JPEG 单张抓拍 | 手册列 64 MP 单张，不列连续帧率 | 未测 | 未开放 64 MP 工况 |

**历史纯 Rust 快速 HIL：** [原版 FFmpeg 的五项成绩均为解码](OMX-DECODE-TARGETS.md#纯-rust-快速-hil原版-ffmpeg无读回)。
上表的 UHD 编码成绩不变。历史 AVC High 和 MJPEG 的 VA 双 CMA 路径由自写 `encode_prime` 分配、
直接导入 DMA-BUF 并调用 libavcodec，不是板上 `/usr/bin/ffmpeg` 的命令行入口。
已验证的编码入口无需私有启用开关。符合合同的 PRIME2 导入可直用，无需映射上传。普通 VA 面可走标准
[`vaDeriveImage` 软件上传](../README.md#软件帧上传后编码可选)：成功派生前取得最终 CMA，
按 `vaMapBuffer2` 的读写方向同步，只读映射不把未写表面变成编码输入。旧 `vaMapBuffer` 按读写处理。
只支持这条 NV12 派生路径，不实现 `vaCreateImage`／`vaGetImage`／`vaPutImage` 的中转、
缩放或转换。软件上传不计入零拷贝直导；system heap 解码面经重导入也不满足 CMA 检查。
通常编码尺寸上限为 **1920×1088**；AVC High L5.1 和 JPEG Baseline Q50 另接受下文验证过的 3840×2160 软件上传子集，不放开任意中间尺寸。

| 编码工况 | 原版 FFmpeg HIL 状态 |
|---|---|
| AVC Baseline / Main | 标准 VA 编码未开放，不拿 High 代替 |
| AVC High | 原版 FFmpeg 软件上传 1280×720 High L4、1920×1080 High L4.2，GOP30 各实板 60/60；后者三轮中位／最慢 **59.789／59.684 fps**，该 1080p30 样片达标；不计零拷贝、UHD 或原厂差速 |
| MJPEG Baseline | 原版 FFmpeg 软件上传 320×256 与 3840×2160 Q50 各 60/60。UHD 同原生码流，同步预热文件的最慢轮 19.543 fps。 |
| HEVC Main | 历史 libavcodec 客户端的小图请求被拒，原版 FFmpeg CLI 无实板正例；UHD context 尺寸门仍在 |
| JPEG 单张 64 MP | 未测；当前 CMA 无法容纳一张约 96 MB 的紧密 NV12 输入 |

### 原版 FFmpeg 软件上传：MJPEG Q50

`0.1.0-4` 提取驱动与板上原版 FFmpeg 7.1.5：320×256 全范围 NV12 合成源（SHA `1ce92503…`），
60 帧、30 fps、2 秒；`format=nv12,hwupload` → `mjpeg_vaapi -global_quality 50`。
实际 `VAEntrypointEncPicture`，CQP，VE2 **+60**、VE0 **+0**，60 包自然 EOF；
原始 NV12 与裸 MJPEG 均无存储 PTS；按 `-framerate 30` 读入，实测分包、编码和写包日志 PTS `i/30`。
同次码流的 **60/60** 个包独立确认 SOF0、8-bit 4:2:0、Annex K Q50 DQT、单扫描；
净荷共 **148017 B**，均值／1 秒峰值 **0.592068／0.592200 Mbps**。原版 FFmpeg 严格 CPU
软解 **60/60**，帧序一致，Y/U/V 全样本最大绝对误差各 **1** 码值，不称 bit-exact。

原 runner 因日志格式 HOLD；另获授权后只核验同一暂存码流，没有再次硬编。复核 IRQ 不变、
两 VE 已休眠、暂存已清。只证明小图软件上传功能，不报 fps、不计零拷贝或官方 UHD 行，
也不和上表旧原厂直导成绩算差速。见 `.qa/mjpeg-stock-hwupload-hil.bIz7pcvb/verified.txt`。

### 原版 FFmpeg 软件上传 MJPEG UHD Q50

3840×2160p15 紧密 NV12，Q50。历史 `0.1.0-11` 需设置编码及 JPEG UHD 开关；当前代码不再要求。
原版 FFmpeg `-vf format=nv12,hwupload -c:v mjpeg_vaapi -async_depth 1 -global_quality 50 -huffman 1`，
实际 `VAEntrypointEncPicture`。两幅图案与历史原生输入同可见像素，软上传 CMA 的 pitch 3840、存储行 2176。

实际交付 **60/60**，原输入与编码包为 `i/15`，自然 EOF。严格软解 60/60，实际 Baseline SOF0、
8-bit 4:2:0、Annex K Q50，整流 **45,356,610 B** 与原生 CedarC 逐字节一致。
包净荷平均／1 秒峰值 **90.713220／90.713584 Mbps**。三轮相同码流，磁盘文件输入从启动至退出中位／
最慢 **18.448／4.330 fps**，慢轮低于 15。见 `.qa/mjpeg-stock-uhd.BipezjWW/verified.md`。

`0.1.0-11` 的同驱动在同片再测，文件输入完成写回并预热后，中位／最慢为 **19.942／19.543 fps**，
密封内存文件输入为 **20.431／19.532 fps**。两组各三轮均过 15 fps，码流逐字节一致。
先前的长尾未复现。两路均包含标准软件上传。见 `.qa/mjpeg-stock-uhd.BipezjWW/input-pair/accounted.txt`。

### 原版 FFmpeg 软件上传：AVC High L4

`0.1.0-4` 提取驱动与板上原版 FFmpeg 7.1.5：1280×720 NV12 合成源（SHA `96400b3b…`），
60 帧、30 fps、2 秒；`format=nv12,hwupload` → `h264_vaapi`，High `EncSlice`、CBR/VBV
各请求 1 Mbit/s、1 Mbit。本次实际 Annex B **60/60**、自然 EOF，编码端逐包 SHA 与长度对齐；
分包、编码和 tee PTS 为 `i/30`，不使用裸流重解复用产生的时间戳。

实读 High L4、逐行 8-bit 4:2:0、可见／编码 1280×720 无裁剪、CABAC、PPS 启用 8×8，
单片 **2 IDR + 58 P**（GOP30）。净荷 170804 B、均值／1 秒峰值 **0.683216／0.788672 Mbps**，
实测不等于请求 1 Mbps。严格 CPU 解码 60/60、像素帧序正确，Y/U/V 最坏单帧 MAE
**0.0110/0.1991/0.4631**。VE0/VE2 **+0/+60**，退出 rc0、已休眠并清理。仅该工况功能，
不报吞吐、不计零拷贝或 UHD。见 `.qa/avc-high-stock-hwupload.Nt4cjSBq/verified.txt`。

### 原版 FFmpeg 软件上传：AVC High 1080p

同源 1920×1080 NV12 合成片（SHA `4996d7af…`），60 帧、30 fps、2 秒。`0.1.0-4`
在首 `vaBeginPicture` 返回 `INVALID_SURFACE (6)`，libva trace 确认 1080 行上传面与
1088 行 context。`0.1.0-5` 仅对已写入、布局匹配的 CMA 上传输入放行这一对尺寸，
按真实 VA 序列裁剪验证可见几何，不改重建面或 PRIME2 的几何条件。

新版用同一原版 FFmpeg 实际输出 **60/60**，High L4.2、8-bit 4:2:0、单片 GOP30
（2 IDR + 58 P）、编码 1920×1088、SPS 底裁 8 像素至可见 1920×1080。逐包 SHA、
PTS `i/30`、自然 EOF 及严格 CPU 软解 60/60 和像素帧序通过。CBR 请求 8 Mbps，
实测净荷均值／1 秒峰值 **1.850072／2.065312 Mbps**。VE0/VE2 +0/+60，空闲、清理通过。
该批只验证功能，见 `.qa/avc-high-1080p-stock-hwupload.o3HRDieU/verified.txt`。

后续用正式 `0.1.0-7` 提取驱动在同一源上先复验：60/60、编码侧 PTS `i/30`、自然 EOF、
实际 GOP 和全帧严格软解，Annex B SHA 与旧功能轮一致。Y/U/V 最坏单帧 MAE
**0.0932／0.3298／0.3233**，实际包净荷 **1.850072／2.065312 Mbps**。
三轮相同 Annex B 写入内存，实测 **59.789／59.684／60.605 fps**，中位／最慢
**59.789／59.684 fps**，均过该样片的 30 fps 目标。启动至退出包含原始文件读取、软件上传、
编码、排空及压缩输出写入；输入生成、散列及软解在窗外。与历史原生/PRIME2 记录的输入、
搬运和计时边界不等价；不算原厂差速，也不外推 1080p60 或 UHD。见
`.qa/avc-high-1080p-stock-throughput.54lHvpQS/verified.txt`。

### 原版 FFmpeg 软件上传：AVC High UHD L5.1

已验 3840×2160p30、GOP30、8-bit 4:2:0 单片 I/P。`-async_depth 1` 保持一个在途编码缓冲。
输入为紧密 3840×2160 NV12，CMA 上传面的 pitch 为 3840，存储 2176 行，VA 和 SPS 均为 2160 行。

```sh
ffmpeg -init_hw_device vaapi=va:/dev/dri/renderD128 -filter_hw_device va \
  -f rawvideo -pixel_format nv12 -video_size 3840x2160 -framerate 30 -i input.nv12 \
  -vf format=nv12,hwupload -c:v h264_vaapi -profile:v high -level:v 5.1 -async_depth 1 \
  -rc_mode CBR -b:v 8M -maxrate 8M -bufsize 8M -g 30 -bf 0 -refs 1 -slices 1 -sei 0 \
  -f h264 output.h264
```

原版 FFmpeg 7.1.5 实板 **60/60**，输入 PTS 及编码包 PTS/DTS 为 `i/30`，自然 EOF。
实读 High L5.1、CABAC、8×8、2 IDR＋58 P，严格软解 60/60。VCL 与同图案原生 CedarC
的 60 个包、逐帧软解 SHA 一致。整段 Annex B 净荷平均／1 秒峰值 **11.517528／14.074952 Mbps**。
三轮从启动计至退出，中位／最慢 **20.735／19.608 fps**，低于 30 fps。
历史原生对照使用预填输入，计时边界见下节。本轮回包见 `.qa/avc-high-stock-uhd.bh6JhIl3/verified.md`。

同一私有源的页驻留对照，完整编码热态 **2.692／2.739 s**，冷态 **8.384／8.362 s**，
四轮均与功能轮码流逐字节一致。该诊断与正式三轮成绩分列，后续比较固定并记录启动前的页驻留。
见 `.qa/avc-high-stock-uhd.bh6JhIl3/residency/accounted.txt`。

预热同源的异步深度 A/B 两组均交付 60 个相同包，原 PTS/DTS 与自然 EOF 通过。
深度 1 和 2 的中位／最慢为 **21.825／21.781** 与 **21.038／20.966 fps**。
深度 2 三对中两对更慢，正式路径保留 `-async_depth 1`。见
`.qa/avc-high-stock-uhd.bh6JhIl3/async2/hil/readback.wKOcZ9UG/`。

### 原装 OMX 同源功能预验：EOS 前仅交付 58 帧

`omxh264videoenc` 的输入 pad 实收同 SHA `4996d7af…` 的 60 帧紧密 NV12；日志逐帧见拷入
组件输入缓冲，不证明组件后段与 FFmpeg 软件上传等价。自然 EOS／NULL，但只交付 **58/60**：
原始 PTS 对应输入 0–57，缺末两帧（VE2 +60 不是输出数）。严格软解留存码流 **58/58**：
实际 High L4.2、编码 1920×1088 底裁到 1920×1080、单片、IDR 第 1／31 帧（56 P）。
交付前缀的 Y/U/V 最坏单帧 MAE **0.1144／0.8052／0.6889**；460,370 B，按 58/30 秒均值
**1.904979 Mbps**、名义 1 秒峰值 **2.064424 Mbps**（2 秒输入窗均值 **1.841480 Mbps**）。
这些是缺尾工况，不写成整片质量或 CBR 8 Mbps 达标。原 HOLD 保留，只复核留存流，未重跑。
帧数、搬运和消费边界不等价，未做交错测速。见 `.qa/avc-1080p-stock-omx-qual.lBHWRfZL/omx-hold.md`。

后续在新 boot 只补了一轮原版 `OMX_API_TRACE` 回调取证。末两帧都提交成功并归还输入
header；组件先发 port 1 EOS，随后才给这两帧 PTS 的非空 `FillBufferDone`。
第 59 帧仍被取出交付，第 60 帧的 1,661 B 回调在 Gst drain 返回、port 0 Flush 开始后
才到，未进入 appsink；本轮 **59/60**，不把 60 个非空回调记成全部交付。旧 58/60 批
没有回调明细，不能追溯补证；不跨 boot 或带探针比较，不做测速。见
`.qa/avc-1080p-stock-omx-eos.4HQCBTwv/verified.txt`。

离线复核同 SHA 插件：端口 EOS 已置且队列空时即结束编码 drain，不等在途 FBD。
内建 `signals-premature-eos` 在原装 AVC 配置未启用，且只给 33 ms 宽限，不核最后回调。
A733 厂商包的 `vencoderdemo` 对应源码按固定计数编码，短读回绕，末尾直接销毁，不是自然 EOF
排空。可核原装入口仍无合格候选，未重跑。见
`.qa/avc-1080p-stock-omx-eos.4HQCBTwv/drain-entry-offline.md`。

### 历史 UHD 与其他编码诊断

AVC 原文把 level 与最高速率写在同一条，但 **L4.2 合规与 UHD30 吞吐须分测**：
3840×2160p30 的每图 32,400 宏块与每秒 972,000 宏块均超过 L4.2 的
8,704 / 522,240 上限；按这两项至少需要 L5.1。实测读取实际 SPS，不改标签凑成合规。
64 MiB 启动已板验原厂 `c9e85387…` 与私有 VA `fe327ffb…` 两路。两路保持
同一可见图案、CBR 请求 8 Mbps、GOP30、双 DMA-BUF 直导，实际均为 **3840×2160
High L5.1 / 8-bit 4:2:0 / CABAC、60/60** 严格软解，AU1/31 为 IDR、58 P、无 B。
逐 AU VCL 和软件像素哈希全同：原厂把 24 B SDK 头单列，VA 在两张 IDR 前各附 24 B。
扣除 SPS/PPS 后两路平均/1 秒峰值均为 **11.517336 / 14.074760 Mbps**（按 30 fps 提交），
不能算 8 Mbps CBR 达标。无 trace 三轮最慢原厂 **28.440**、VA **26.325 fps**，均未达 30。
见 `.qa/encode-avc-64m-paired-hil.rBzTlw8J/verified.txt`；不扩大主线 caps。
原生另做同负荷单次分段，原包、头、包长三件 SHA 同独立严验：提交窗 **2020.388 ms**，
其中 60 次 SDK `VideoEncodeOneFrame` **1803.954 ms**，外围合计 **216.434 ms**。
Add/归还合计 **138.633 ms**（不是纯 IOMMU），取包/复制压缩字节/释放 **76.976 ms**。
这表明该轮仅编码调用低于两秒，不足以判定稳定瓶颈或替代正式 fps。
见 `.qa/encode-avc-uhd-native-phases-hil.4eCC2nPw/verified.txt`。
VA 同负荷诊断的整码流 SHA 也同旧严验：60 次提交累计 **1994.956 ms**，
其中 SDK encode **1812.532 ms**，外围 **182.424 ms**；显式 map **52.963 ms**、
归还/校验/unmap/关 fd **63.352 ms**，取包处理 **63.458 ms**。
FFmpeg encode/drain 外窗 **2040.779 ms**；提交之外约 **45.823 ms**，包括 VA 验证、
发布、调度等，不是纯 FFmpeg。不同窗口不相除、不用单轮诊断替代三轮。见
`.qa/encode-avc-uhd-va-phases-hil.8BgJDfkJ/verified.txt`。
固定源码确认驱动先复制 SDK 压缩包到临时包，再发布到 VA coded buffer；FFmpeg
走 coded buffer 池，不能按每帧重建一个大缓冲来算开销。取包合计还含 SDK 查询/
获取/释放，不能以 63.458 ms 作为复制耗时。窄分项实板同 60 包严验：
两段复制相关调用 **5.698 + 0.839 ms**，前置输入校验 **8.379 ms**、码流校验
**21.607 ms**。仅把 Annex B 等价搜索换为 `memchr` 后，相同单次诊断边界内码流校验
降至 **1.824 ms**，**60/60** 整码流字节不变。未删验证、不改缓冲区所有权或 IOVA；
仅合入这个 Rust 搜索优化，工作区 AArch64 构建、完整 `rust-check` 与边界等价测试通过。
单次外窗仍超过 2 s，不重算正式三轮或宣称 4K30。见
`.qa/encode-avc-uhd-packet-cost-hil.wKfzA4Jb/verified.txt` 与
`.qa/encode-avc-uhd-annexb-scan-hil.MWpQ28GI/verified.txt`。
HEVC 的目标是 Main，不以 Main10 或解码性能替代；JPEG 64 MP 不算连续 15 fps。

## 验收口径

通用[编码输入与输出合同](../AGENTS.md#编码与零拷贝)和[性能规则](../AGENTS.md#验收与性能)见 AGENTS.md。

历史双图 MJPEG 测点为 60 帧、标称 15 fps、4:2:0、Q50；两图在计时前直接生成到 DMA-BUF。
两路可见像素和 3840 字节 pitch 相同：已核原厂 `libvencoder.so`（`0a251db4…`）的
正 `nShareBufFd` 路径用 16 行对齐重算 UV，2160 存储行对应 **8,294,400**；
Rust VA 的 2176 行对应 **8,355,840**。原厂 2176 行对照在输入检查即停，未启动 VE。

已验低规格 [VE2 320×256 基线](HIL-MATRIX.md#ve2-编码基线320256不是-4k-性能验收)独立保留，不计 4K 通过。

**旧 16 MiB 启动的原厂 UHD MJPEG 输入阻断：** 使用正确的 2160 行布局后，`/dev/dma_heap/reserved` 分配目标
CMA 对象返回 `ENOMEM`，尚未填图或建立编码器，VE IRQ 未变。这不是厂商编码或 share-fd 拒绝，
也不能仅据此判定整个 CMA 区域容量或碎片情况。见 `.qa/encode-native-mjpeg-uhd/native-verified.txt`。
Rust VA 的 2176 行候选亦在 CMA 输入准备阶段返回 `ENOMEM`，未完成任何直接导入；两路均无编码输出、
SOF/DQT、码率或吞吐。板上只读全局 CMA 为 16,384/112 kB（总量/空闲），不能确认该 heap 的连续可用块。
见 `.qa/encode-va-mjpeg-uhd-hil.usWmwEIm/verified.txt`。
本地 BSP 的 `cma_heap.c:add_default_cma_heap()` 使用默认共享 CMA，不是编码专属池。
原厂与 Rust VA 的两幅输入分别需 24,883,200 和 25,067,520 字节，均超过板上 16 MiB 的全局 CMA 上界；
这不表示默认区域恰有 16 MiB 或一幅 UHD 能分配。只读复核同一 boot 未发现 CMA 启动参数，
没有可读的区域大小或最大连续块证据（`.qa/encode-cma-area.2xGA1OJA`）。无另一个已证可直导的
4K 分配源，不重复申请大块。
当前 BSP 的 `dma_contiguous_reserve()` 在启动期保留默认 CMA；没有可信的运行时扩容路径。
`cma=64M` 只作为待授权的下一次启动试验，不保证可分配或编码通过。须先确认实际生效的启动条目
与回退入口；新 boot 另核真实 CMA 和目标对象分配，不与旧 boot 混算。此前未由测试修改配置或重启。
板端只读核对发现 `/boot/extlinux/extlinux.conf` 的 `l0` 最符合当前内核，但完整 `APPEND`
与 live cmdline 不同、没有所选条目标记；备用恢复条目只确认文件存在，未验证能启动。
因此不据候选文件改 bootargs。见 `.qa/encode-boot-cma-preflight.8FiTeHRV/verified.txt`。
本机旧版 U-Boot 的 extlinux 路径会先展开 `APPEND` 中的变量，再把 bootargs 写入
DT `/chosen`；后者与 live cmdline 相同不能独立证明选中了 `l0`。
板端 U-Boot 版本不同，仍须只读核对失配是宏还是字面参数，并确认可操作的回退入口。
未执行任何启动变更；可见 `l0r/l1/l1r` 文件不等于可回退。
同 boot 的进一步只读对照：`l0` 与 live 各 21 项，19 项字面值和顺序完全相同，
只在同位置 `mac_addr` / `mac1_addr` 上分别为宏与字面值。`l0r` 另缺 `quiet`、多 `single`。
没有可信可读的 U-Boot 环境，未尝试展开或倒推宏值；`l0` 仍是更强候选而非已证实际条目。
见 `.qa/encode-boot-cma-append-diff.R8E8G6t5/verified.txt`。

**用户重启后只读复核：64 MiB 未生效。** 新 boot `aabe6a7d…` 仍为 16 MiB，
live DT 没有默认 CMA 节点，cmdline 无 `cma=`。当前版本所装的 A7A DTB 也只有
`bl31` 预留项。宿主 BSP 源已含修正节点，但未见于对应 `src/` 副本、板上 DTB 或 live DT。
该次未重试 UHD 分配或编码，见
`.qa/encode-cma-newboot.GzGkypt6/verified.txt`。

**后续 64 MiB 已生效。** 用户成功切换到新 boot `9737f7dd…`；live DT 为 64 MiB，
实际节点 `/dev/dma_heap/linux,cma`。锁内两种布局各双对象同时成功，逐个关闭，VE
IRQ 不变。原生的 12,441,600 B 请求按页返回 12,443,648 B，不改变 2160 行/UV 的有效
字节范围；VA 的 12,533,760 B 不变。见 `.qa/encode-cma-64m-hil.ljZaIBwu/verified.txt`。
在新 heap 上，Rust VA 两次均直导回同对象；原生使用正 `nShareBufFd` 并归还
60/60。同一可见图案下，两路均输出 **3840×2160 Baseline 4:2:0/Q50、60/60** 并严格
软解通过，实际 DQT 和全部码流字节一致；净荷 **90.713220/90.713584 Mbps**（按 15 fps，
平均/1 秒峰）。原生/VA 无 trace 各三轮中位 **26.941/26.023 fps**，最慢
**26.773/25.169 fps**，均过 15。只覆盖该两图交替工况；回收/排空的计时边界不同，
不算倍速。见 `.qa/encode-mjpeg-64m-paired-hil.uBc705La/verified.txt`。

**HEVC Main 编码证据边界：** 历史 `encode_prime`（链接 FFmpeg 7.1.5 libavcodec，
不是板上 `/usr/bin/ffmpeg`）的 320×256 Main L4 CBR VA trace 显示
`pic_init_qp=30`、`slice_qp_delta=0`，不符合当前前端的 `pic_init_qp=26` 限制；
`vaEndPicture` 返回错误 10，VE IRQ 不变、无有效码流或实际 PPS，未确定是否还有其他拒绝项。
见 `.qa/hevc-encode-request-hil.II4Bb67y/verified.txt`。另有 1920×1088 尺寸及 L5.0 准入限制，
小图诊断不能替代 4K。
FFmpeg 7.1.5 的公开 `qp` 选项不能在该 CBR 路径生成 `pic_init_qp=26`：显式 CBR
仍生成 30，单用 `-qp 26` 选择未开放的 CQP。现有 QP26 CBR host fixture 只验证前端；历史独立 VA 请求仅验证这一小图条件，
不改写原 FFmpeg 请求或厂商输出 PPS。
该独立 QP26 请求实板验证了 CMA PRIME2 回导同一对象；`vaEndPicture` 改为错误 24，
VE2 IRQ +1，但没有发布任何有效包，不能当成编码完成或判定某个实际 PPS 字段错误。
见 `.qa/hevc-encode-qp26-direct-hil.Kz7mgkoD/verified.txt`。
同请求的分层日志随后确认 SDK 提交/取包已返回成功，候选包 5294 字节；驱动在 PPS 的
开头七个标志位读到组合值 `1`（原 guard 要求 `0`）而拒绝发布，未读到输出 QP。
这不是已经通过严格软解的有效帧，不能放宽其它字段或改写原码流。见
`.qa/hevc-encode-qp26-diag-hil.96JumWvi/verified.txt`。
按 PPS 语法顺序，此游标的七位组合 `1` 是仅末位 `cabac_init_present_flag=1`；
I slice 不使用该位选择 CABAC 初始化。原请求实际声明 GOP30，仍拒绝，不用单个 IDR
冒充 GOP1。仅另在明确 GOP1、无客户端 packed headers 的私有路径验证，不推广到 P/B。
实际 GOP1 新请求为 `1/1/1`；原厂取到候选包 5228 字节，PPS `init_qp_minus26=0`，
但 Cb QP 偏移的 `code_num=8`（有符号值 −4，要求 0）被拒。此位影响解码色度，不放宽；
该轮未读出完整的活跃 PPS 或命中整个 AU 例外，没有有效输出。见
`.qa/hevc-encode-qp26-gop1-hil.INQ6sEzG/verified.txt`。
独立原厂 CedarC 的同规格 GOP1 单帧（非 VA 拒包）已严格软解 **1/1**：Main L4、320×256、
原 VPS/SPS/PPS 77 字节、原 IDR 5151 字节。实读活跃 PPS 为 `0/0/0/0/1`、初始 QP26、
Cb/Cr 均 −4、CU QP delta 启用且深度 1，IDR 的 `slice_qp_delta=0`。这是原厂实际参数，
不表示拒包和原厂包相同。后续仅测试**明确请求这组参数**的私有 GOP1 VA 路径，由输出校验
再核对请求；不把旧 0/0 请求默改为 −4/−4。见 `.qa/encode-native-hevc-main-gop1/verified.txt`。
显式匹配的 VA 请求实板通过，**输入 PRIME2 回导同一 DMA-BUF、320×256 Main L4、1 个 IDR**，
独立严格软解及活跃 PPS、实际 slice QP 核对通过；原始 5228 字节与原厂单帧拼接视图逐字节相同。
仍是私有、无吞吐、不推广到旧 FFmpeg 请求、P/B 或 UHD。见 `.qa/hevc-encode-matched-pps-hil.ZGgu0juK/verified.txt`。
原厂另测 **1920×1080 Main L4** 单 IDR，独立严格软解 1/1。同样的活跃 PPS 配置
（Cb/Cr −4/−4、CU delta 启用且深度 1），实读 `slice_qp_delta=14`（基础 SliceQpY 40），
与小图不同；SPS 直接声明可见 1080，1088 仅为输入存储。不能把小图 QP 或配置码率当成输出实测。
见 `.qa/encode-native-hevc-main-l4-1080p-hil.pWeXTSgg/verified.txt`。
私有 VA 1080p 请求也实板通过：只预填和直导一幅 CMA NV12，PRIME2 回导仍是原对象；
请求与实读均为 PPS QP26、Cb/Cr −4/−4、CU delta 启用且深度 1、`slice_qp_delta=14`。
实际输出 **1920×1080 Main L4、8-bit 4:2:0、1/1 IDR**，严格软件解码通过。
未改的 **57,802 字节**与同可见像素的原厂参考逐字节一致（SHA-256 `eb130d90…`）。
一次 IDR 只能确认该请求与输出匹配，不能证明连续帧 QP 恒定、CBR 达标、吞吐或通用 VA 支持。
见 `.qa/hevc-encode-matched-pps-1080p-hil.SIjC5YHC/verified.txt`。
原厂同一实例改为连续 60 次提交，仍只用一幅不可变 CMA 图。**输出和输入返还均 60/60**，
严格软件解码 60/60、尾队列空；逐个 AU 实读同一活动 PPS、IDR/I、`slice_qp_delta=14`
及基础 SliceQpY 40。60 个原始包共 3,704,809 字节，另有 78 字节原厂参数集。
按名义 30 fps 计，原始包净荷 **14.819236 / 14.835600 Mbps**（平均 / 30 包滑窗峰值），
远高于 **1 Mbps 请求值**。这只证明该固定单图、2 秒工况的原厂输出，不算 CBR 合规或吞吐。
见 `.qa/encode-native-hevc-main-l4-1080p-series/{verified.txt,access-units.tsv}`。
Rust VA 沿用同一个私有驱动 `fa594e76…`，在同一 context 连续提交 **60 次**，始终使用一个
预填且不再写入的 CMA 对象。**60/60 严格软解**，逐 AU 的活跃 PPS、IDR/I 和 delta14 与原厂一致。
未改的 VA 原流逐 AU 等于原厂 78 字节 VPS/SPS/PPS 加对应原包；唯一差异是 VA 在每张 IDR 前
重复这些头。含头的 VA 净荷为 **14.837956 / 14.854320 Mbps**（平均 / 1 秒峰值）。
两路固定单图的实际码率均远高于请求；不报 fps，不推广到其它内容、P/B、旧 FFmpeg 或 4K。
见 `.qa/hevc-encode-matched-pps-1080p-series/{verified.txt,access-units.tsv}`。

**原生 UHD 首个 IDR 已通过。** 64 MiB 启动上，正 fd 的单 CMA 输入实过 2160 行布局和
`c-y=8,294,400` 检查；`VideoEncInit` 成功，VE2 +1，原输入归还、尾空。SDK 原头
**78 B**、一个 **227,842 B** 的 NAL19 IDR，真实 Main/Main Tier L5.0、8-bit 4:2:0、
可见 **3840×2160** 无裁剪；独立严格软解 **1/1**。活动 PPS QP26、Cb/Cr −4/−4、
CU delta 启用/深度 1，实际 `slice_qp_delta=14`。见
`.qa/encode-native-hevc-main-l5-uhd-hil.09VJDkpS/verified.txt`。这是原生 GOP1 首门，
不是 CBR 或 4K30 成绩。

**原生 UHD 首个 P 也通过。** 同实例两正 fd，GOP30，只首图强制 IDR；活动 VPS/SPS/PPS
与上述单帧试验同 SHA。原包 **259,446 / 86,341 B**，实读 NAL19 IDR 后接 NAL1 P；
P 的 POC1 经 SPS 短期 RPS #0 仅引用 POC0（L0 一个）。I/P 的实际基础 SliceQpY
分别为 **40/48**，两帧严格软解、输入归还 **2/2**，VE2 +2。见
`.qa/encode-native-hevc-main-l5-uhd-ip-hil.NBkt9S7N/verified.txt`，该轮仅两帧，没有测完整
GOP、码率或吞吐。

**原生 UHD 两个 GOP30 正确性与实际净荷。** 同实例双 CMA 图交替，**60/60** 原样严格软解和归还，
AU1/31 为真 IDR、其余 58 张为 P，均只有一个活动 L0、指向前一 POC。实际 slice QpY 为
IDR40、P48（AU33 为 43），不能用首个 P 的 QP 推全程。原包合计 **3,448,422 B**，78 B
参数集单列；按名义 30 fps，净荷平均/1 秒峰为 **13.793688 / 14.103096 Mbps**，高于请求
1 Mbps；未证 CBR。见 `.qa/encode-native-hevc-main-l5-uhd-series-hil.v3l1dc7L/verified.txt`。
此轮只判正确性和净荷。另用同参数、无 trace 性能客户端三轮 **37.149 / 37.852 /
39.674 fps**，各 60 帧的原包、头和长度清单 SHA 均与独立正确性轮相同；原生最慢
**37.149 fps**，该双图工况过 30。只计提交/回收/取包/空尾，排除准备、落盘、软解和
最终销毁。见 `.qa/encode-native-hevc-main-l5-uhd-perf-hil.qouanCuu/verified.txt`。
这不是 VA 4K30 或 CBR 合规。

**普通 FFmpeg 的独立阻断。** 用未改主线和直接 libva 客户端板验，HEVC Main EncSlice
的 config/surface 上限均为 **1920×1088**，CBR、8-bit 4:2:0、无 packed headers。同一真 config
的无 target 1920×1088 context 成功，3840×2160 context 实回
`VA_STATUS_ERROR_RESOLUTION_NOT_SUPPORTED` (`0x13`)，无编码提交、IRQ 不变。这个测试没有
提交 seq/pic/slice，不是普通 FFmpeg 的 UHD 参数 trace 或编码失败；L5.0=150 在配置表中另缺。
见 `.qa/hevc-encode-uhd-caps-hil.d2XMRSmM/verified.txt`。
历史 320×256 CBR/GOP1 的 libavcodec 7.1.5 参数实测中，`pic_init_qp=30`（不同于 misc
`initial_qp=0`）；显式 QP26 的独立 GOP1 请求到达输出 PPS 校验。这些记录不与
另一次 GOP30/QP26 混成仅变 QP 的 A/B。源端无 packed headers 不等于允许忽略
`pic_init_qp`、Cb/Cr 偏移或 CU depth；实测原生 PPS 的 CABAC init 标志和非零色度
偏移也分别与现有输出门不符。不改写原头，不把普通客户端隐式改成私有请求。
固定版源码及匹配 `libvenc_codec.so`（`9b22f6db…`）表明，除基础 QP 外，**CU QP delta 深度
请求 0、原生实出 1**，现有公开 H.265 设置无可核控制入口。公开 `H265Trans` 有共享 Cb/Cr
偏移的静态路径（未板验），不改变深度。`cabac_init_present_flag` 不是 VA slice 的 CABAC
init 位，内构 PPS 也没有以 packed header 发给驱动。不能靠只修 QP 或改头达标。
未建候选，未重复实板。见 `.qa/hevc-main-pps-public-offline.hr8ZXwlw/pps-public-blocked.md`；
结论限此次核过的 SDK 与公开入口，不推断硅片上限。
1080p 私有验证的“匹配”限 PPS/基础 QP 等已验字段：在
`.qa/hevc-encode-matched-pps-1080p-series/hil/` 的 `encode.trace.*` 对
`series.hevc.headers.log` 可见，transform depth 请求 3/3、实出 1/1，AMP/SAO 请求 1/0、
实出 0/1，temporal MVP/strong smoothing 请求 0/0、实出 1/1，IDR slice SAO 请求 0/0、
实出 1/1。严格软解成功不等于全部 VA 请求匹配。

**原生 UHD 活动字段已补全。** 用同一已验二进制及配置仅补一次语法取证，原头、原包
和严格软解帧 SHA 均与首验相同。实读 UHD 的 SPS transform depth **1/1**、AMP/SAO **0/1**、
temporal MVP/strong smoothing **1/1**；IDR slice SAO Y/C **1/1**、跨 slice 滤波启用、delta14。
数值证据见 `.qa/hevc-encode-uhd-syntax-hil.Uwgqj27F/verified.txt`。

**私有显式匹配 UHD VA 单 IDR 已通过。** 首候选在首次输入 PRIME2 回导报 `INVALID_SURFACE`，
未创建 context，IRQ 不变。只补已导入的私有编码 backing 回导，不开启解码模式。原客户端
显式提交 UHD/Main Tier/150 与上述生效字段，无 packed；单 CMA 对象前后两次回导同 inode，
输入未变、归还/包释放/尾空通过。VA 仍走 **2176** 存储行/UV `8,355,840` 的显式 IOVA，
不套原生正 fd 的 **2160** 行布局。VE2 +1，独立严格软解 **1/1**，实际输出 **3840×2160**
Main/Main Tier L5.0，活动语法匹配；**78 B 原头、227,842 B 原 IDR 和软解帧的 SHA**
均与独立原生单帧相同。见 `.qa/hevc-encode-uhd-exact-export-hil.wOh8gyoS/verified.txt`。
主线尺寸和普通客户端请求合同不变；该单帧试验不证 P、CBR 或 4K30。

**私有 VA 同一 context 首 P 已通过。** 两张原位填充的独立 CMA 输入前后各回导同对象，
归还后内容未变；用前一独立 recon VA ID 做唯一 L0。实际出 **3840×2160 Main/Main
Tier L5.0** 的 IDR→P，P 为 POC1 只引用 POC0；原头 **78 B**、两个原包
**259,446 / 86,341 B** 及独立严格软解 **2/2** 的像素 SHA 分别与原生两帧相同。
VE2 +2、已同步、归还和清理；见 `.qa/hevc-encode-uhd-exact-ip-hil.joiXTrza/verified.txt`。
仅测试显式匹配的两次提交；原生完整 GOP 的 QP 并不恒定，不用首 P 固定值扩充 VA
连续帧或跑分，不声称普通 FFmpeg/CBR/4K30。

AVC High 的 1080p30/L4.2 独立子测点首次在板端暂存中断，runner 未启动，标未测而非编码失败。
改用严格主机钥 SSH 暂存后，两输入用例已证首个 3,133,440 字节的 1080p NV12 对象直接导入；
第二个尚未导入即在输入准备阶段返回 `ENOMEM`，没有编码提交或 fps。随后单输入用例只移除第二幅
不可变源图，不改变可见尺寸或编码配置；不能作为双图、动态负载或 4K30 成绩。见
`.qa/encode-h264-l42-1080p-hil.{oGhvvC5G,iQSFajO7}/verified.txt`。
单输入板验成功导入，而 `vaBeginPicture` 拒绝 1920×1080 的旧声明与 1920×1088 的编码 context；
未提交编码。存储本来有 1088 行，后续仅更正导入声明，仍用可见 1080 帧与实际 SPS 裁剪验收。
见 `.qa/encode-h264-l42-1080p-single-hil.MTubDKb0/verified.txt`。
正确声明 1088 行存储后，Rust VA **仅导入一个 CMA DMA-BUF** 即完整编码 **60/60** 并严格软解通过：
High L4.2、SPS 宏块栅格 120×68、裁剪后 **1920×1080**，2 IDR / 58 P、无 B、两个 GOP30；
VE2 IRQ +60。按提交时基计算，净荷平均 **7.248 Mbps**、1 秒峰值 **9.886 Mbps**；
输出 VUI 没有独立时序。原始带 trace 的单图诊断不作为无 trace 或同原厂的跑分。见
`.qa/encode-h264-l42-1080p-padded-hil.hdlKUWbA/verified.txt`。

**原厂 / Rust VA 同输入补测：** 同一幅不可变 CMA NV12，pitch 1920、1088 存储行，
两路输入 SHA 一致，实际输出均裁剪为 **1920×1080 High L4.2**、60/60 严格软解通过。
原厂使用正 `nShareBufFd`。对应的 60 个 AU 字节一致，差异仅是 Rust VA 在两个 IDR 前各加一次
原厂提供的 25 字节 SPS/PPS。按提交的 30 fps，原厂净荷 **7.248272 / 9.885432 Mbps**，
Rust VA **7.248472 / 9.885632 Mbps**（平均 / 1 秒峰值）。

| 路径 | 交错三轮无 trace fps | 中位 / 最慢 fps |
|---|---|---|
| 原生厂商 CedarC | 113.220 / 111.501 / 113.908 | **113.220 / 111.501** |
| Rust VA | 105.697 / 108.636 / 102.784 | **105.697 / 102.784** |

六轮均完整收 60 包、VE2 IRQ +60。计时均不含生成输入、落盘、严格软解和最终销毁；
原厂包含直接输入回收与包释放，VA 包含 FFmpeg flush 到 EOF，故不算倍速。
这里只是固定单图的 1080p L4.2 子测点，不是 4K、动态或原厂 OMX 成绩。
见 `.qa/encode-native-h264-l42-1080p/verified.txt`。

**原厂 Baseline / Main L4.2 单 IDR 对照：** 同一独立 1080p30 固定图测点，同
CMA NV12 布局和输入 SHA。两次实际 SPS 分别为 **66/0x80/42**（真 Baseline，
不是 CB）、**77/0x40/42**（Main），PPS 熵模式分别 CAVLC/CABAC、无 8×8。
实际收回原包 101,163 B / 75,088 B，各一个 IDR，输入归还和尾空均过。
原头加原包的只读视图分别严格软解，均在 MB (0,0) 拒绝，**0/1 有效帧**，
因此不做 I/P、不计 fps 或码率合规。此失败不是 UHD CMA 阻断，也未确定变换位根因。
没有运行 Rust VA 的 BP/MP。见 `.qa/encode-native-h264-l42-bp-mp-hil.kpVN10WE/verified.txt`。
