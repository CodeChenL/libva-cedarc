# A733 能力与验收口径

> [当前缺陷和验证缺口](CAPABILITY-GAPS.md)按 API、编解码和显示链分别列出。


下表记录开发范围和实证，不是 `vainfo` 广告清单。“匹配”指满足本路径需要的 ABI、依赖与接口；
SHA 标识板测样本和产物，不是能力开关。能力上报、缓冲区和验收的通用规则见 [AGENTS.md](../AGENTS.md)。

> 行内 2026-12-09 及以前的 fps 多为进程墙钟，只作历史证据。当前 VA／OMX
> 同源对照见[解码矩阵](OMX-DECODE-TARGETS.md)，v56 与 v57 的比较见[主树回归](HIL-MATRIX.md)。

| 方向 | 组合 | 当前证据或限制 |
|---|---|---|
| 解码 | H.264 Constrained Baseline | A733 已验证独立 IDR 走硬件，NV12 PRIME2 导入，像素与软解相同。2026-12-07 的 1280×720p30 L3.1 样片（`avc-baseline-720p30`，60 帧、单片 I/P）在矩阵下 **60/60** 可见像素与软件参考一致、READ 60/60、PTS 一致、自然 EOS。2026-12-09 起精确开放 3840×2160 和硬件最大值 4096×2304；原版 FFmpeg 对两个精确 CB 尺寸均为 30–72 帧全量硬软一致。纯 `VAProfileH264Baseline` 也由 stock GStreamer 在 3840×2160 72 帧和 4096×2304 30 帧完成全像素 SHA。原版 FFmpeg 7.1.5/mpv 在自身 `profile 66` hardware 白名单处拒绝，驱动不会收到该请求。 |
| 解码 | H.264 Main / High | 转译覆盖逐行 8-bit、I/P/B、POC 0/2。High L4.2 1080p60 单片样片用原版 FFmpeg 与原装 `omxh264dec` 各验 **150/150**，可见像素逐帧 SHA 与软解一致，核对原时间轴和自然结束。原版 FFmpeg NV12 `-f null` 中位／最慢 **73.316／73.222 fps**，原装 OMX YV12 `fakesink` **90.172／87.391 fps**。历史包 `0.1.0-16`（`7eeccbd9…`）在 GStreamer `vah264dec` + `filesink` 口径下逐轮交错为中位 **64.30 fps**（改前 `87f966dc…` 56.12），同批原装 OMX 约 109–113 fps；该行早期写的「`vaEndPicture` 归因 VE 等待 55.0%、IOVA `get`/`free` 12.3%、空轮询 6.8%、`mmap`/`munmap` 5.6%、未归因 4.5%」实为**编码**侧分账，已撤回；解码侧的逐帧分账（map 1.00／queue 0.33／decode 6.94／tail 0.91 ms，每帧映射操作 1.864 ms）与归因见 [解码分账](OMX-DECODE-TARGETS.md)。2026-12-07 当前树实测：原版 FFmpeg `-f null` 中位约 **85.2 fps**，矩阵 `vah264dec` 墙钟 **70.037 fps**、同批 OMX **79.571 fps**（decode 段为 VE 等待；合同要求 `vaEndPicture` 同步到当前 AU 的真实完成，无法跨帧流水）。2026-12-07 起新增 Main 1080p30（含 B 帧）与 High 1080p30 四片两个工况，均 **60/60** 可见像素与软件参考一致；2026-12-08 修复并验证 **单线程提交**（原版 FFmpeg `-threads 1`）——修复前稳定失败于 247/360 帧（MP4 length4 的 IDR 不满足 Annex B 自包含 IDR 兜底），修复后 `-threads 1` 与默认线程均 rc=0／360 帧，全 360 帧逐帧 MD5 与软件参考一致（驱动 `eae7eb1f2eb02a26`）；面积 ≤1920×1080 的提交默认使用四字节 NAL 长度（`LIBVA_CEDARC_H264_IP_LENGTH4=1/0` 可强制，UHD 仍为 Annex B）。[分账与对照](OMX-DECODE-TARGETS.md#avc-high-1080p60-当前默认包复测)。2026-12-09 同一 GStreamer `fakesink` 客户端按 native memory 协商，150 帧三轮 VA `VAMemory NV12` 为 **99.398／98.213／98.263 fps**，OMX `DMABuf YV12` 为 **100.775／102.654／97.747 fps**，历史进程墙钟 VA 中位差 **−2.49%**；尾速中位差为 **−10.31%**。`Reader::skip_plain` 的1080p `memchr(0x00)`试验当时组中位 **+3.84%**、逐对中位只 **+1.56%**、仅3/6对为正且instructions未下降，因而撤回；H.264 UHD profile后来证明同一函数占整轮20.22%，最终有界零搜索在8对4K尾速中把组中位／最慢提高 **3.19%／4.40%**，1080p三对未退化，故作为正式路径保留。最终包尾速阶段 trace 的相邻输出间隔为 9.415 ms，单 AU 驱动内中位 8.161 ms，其中 SDK `DecodeVideoStream` 7.579 ms、映射 0.024 ms、入队 0.410 ms、取图归还 0.018 ms。每帧首个空返回后的 25 µs 等待实测 0.131 ms。最后 Render 到 End 仅 0.026 ms，提前提交没有可重叠空间。历史 `sched_yield` 自旋尾速无收益，不重复。2026-12-09 另精确开放 Main／High 的 3840×2160 和 4096×2304；每个 profile 的 I/P 与 B 样片均硬软一致。UHD Main/High B2 重排和 High 每帧四切片已验；4096×2304 的 CB、Main B2、High B2各30/30，mpv保持全尺寸。未测其它4096宽高、更多 slice 数与 PRIME2 输入。 |
| 解码 | H.264 High 10 | 原样 FFmpeg 7.1.5 的 VA 参数经私有离线转译，60/60 VCL 和严格软解 10-bit 显示序 SHA 一致。原生单主确实接受 NV12 外池，但像素抽样与软件 `>>2` 不符，亮度样点与 YV12 的失配一致。主线未开放 VLD；此像素阻断与 [末帧 FIXME](OMX-DECODE-TARGETS.md) 分开。 |
| 解码 | HEVC Main10 | 匹配 anchor 与 CedarC 九库通过校验后支持已验 UHD I/P，以及 A1 单层单片 WPP、DPB minus1=4、重排深度至多 2 的 I/P/B 子集。length4 与空闲 IOVA 复用默认开启。I/P `0.1.0-13` 的 95.448/98.815 Mbps 样片 120/120 帧匹配软件 `>>2`，无读回三轮中位／最慢 **47.600／47.582 fps**。默认包对 A1 借用合格的首组切片缓冲，重排 P/B 入队后、SDK 首调前请求一次 125 µs 睡眠。十秒原片在 `hwperf2`、私有 tmpfs 工况以单对象只读 NV12 通过 600/600 帧高 8 位像素、源 PTS 和自然 EOF 验收。三轮无追迹第 300→600 帧中位／最慢 **60.690／60.282 fps**。[A1 默认包板测](OMX-DECODE-TARGETS.md#a1-默认包启用切片借用与首调等待)。2026-12-09 的 A1 4→11槽同 boot 三代交错按最后300帧计时，再由 **41.234／40.844 fps** 提高到 **53.050／52.839 fps（+28.66%／+29.37%）**，IOVA 由 `392/392/208` 降为 `41/41/559`，600/600高8位 NV12、PTS/DTS、自然 EOF和清理通过；HEVC批次正式包为 `4e78daea…`、驱动 `d5832781…`，因此重排路径也默认采用11槽。2026-12-10 的 quiescent old-GOP reset 归还修复进一步把同源600帧IOVA降到**`3/3/598`**，同boot三对尾速中位／最慢由**58.325／57.465**提高到**63.016／62.889 fps**，600帧framemd5一致。2026-12-08 起**标准客户端读回可用**：`vaGetImage` 支持 `hevc_main10_target`（只读可见矩形、要求解码已完成、复用 `split10()` 校验）；原版 FFmpeg `-hwaccel_output_format nv12 -f null` 全量解码 rc=0／frame=1797／`cedar_dev` IRQ +1797，前 2 帧主机 numpy 对软件 `>>2` **bit-exact**，前 8 帧 PTS 一致。2026-12-08 修复**首帧间歇性失败**（`decode failed token=1 rc=5`：流式路径等待预算实际仅 ≈1.6 ms，`DECODE_STEPS=64 < FAST_EMPTY_POLLS=80` 使 200 µs／2 ms 分支成为死代码；改为 `STREAM_DECODE_STEPS=400` 后同 boot 20 轮交错失败率由 **7/20 → 0/20**），并在该驱动 `76a73733f94056c4` 上复验全量读回与 `>>2` bit-exact。 |
| 解码 | HEVC Main（8-bit） | 匹配九库后自动开放 3840×2160 单片 IDR/I、P，输出单主线性 NV12，默认使用四字节 NAL 长度。Annex B 已用原版 FFmpeg 验 25 fps 短片 40/40、近百兆 UHD60 120/120。两种分帧均通过近百兆片 120/120 全帧像素、PTS 与自然 EOF。早期只读 VMA 复用 A/B 中位／最慢 **33.522／33.075 → 41.722／41.711 fps**。baseline 包 `0d746bad…`（驱动 `fb92eee0…`）的正常入口 600 帧为 **49.393 fps**。同 boot 三对交错中，FFmpeg `-threads:v 1` 为 **66.089／66.005／66.478 fps**，默认线程为 **49.750／48.849／49.091 fps**，单线程配对提升 **32.84%～35.42%**，120 帧逐帧 NV12 哈希相同。同一 GStreamer `fakesink` 客户端的 native-memory 600 帧三对中，标准 VA `VAMemory NV12` 为 **53.682／54.028／55.211 fps**，原装 OMX `DMABuf YV12` 为 **50.867／49.363／49.370 fps**，历史进程墙钟下 VA 中位／最慢领先 **9.43%／8.75%**；旧4槽尾速结果为 VA 落后 **4.12%／3.65%**，正式11槽结果见本节末。VA 三轮 VE0 各 `+600`，OMX 各 `+601`，均在受控 `eos-after=600` 处结束。若只协商普通 `video/x-raw`，stock GstVA 会落入 system-memory 下载，VA 仅 **42.519～43.459 fps**，该口径不能用于 native-memory 比较。[同客户端对照](../.qa/main8-gst-omx-pair-20261209/remote/results.tsv)。2026-12-09 新内核 boot `78bfebe9…` 同管线复核为 VA **54.994／53.968／53.785 fps**、OMX **46.942／50.610／50.098 fps**，历史进程墙钟下 VA 中位／最慢领先 **7.72%／14.58%**；该旧4槽批次在同内核仍为 VA 落后 **4.12%／3.65%**，新内核没有抬高约 54 fps 上限；正式11槽结果见本节末。[新内核对账](../.qa/kernel-main8-gst-omx-pair-20261209/remote/results.tsv)。2026-12-09 native-memory perf 的首要驱动热点仍是 `hevc::has_start_prefix`（2.08%）。`memmem` 候选虽在快慢相位下显示墙钟中位 +2.69%，但 instructions 中位由 **395.2M 增至 623.3M**，已撤回。纯 DMA-BUF 输出 120 帧未执行输出对象 `DMA_BUF_IOCTL_SYNC`，同源 `hwdownload` 正对照执行 60 次。稳态未发现项目驱动对输出对象做整帧 CPU 复制或同步。旧4槽包的目标 mpv `dmabuf-wayland` 路径 600 帧默认／单线程显示侧掉帧为 `473／443／421` 对 `391／407／488`，真实与 `--untimed` 均约 **49～53 fps**，两臂 decoder drop 均为 0。公共 libva 调用 trace 中，601 次 `vaEndPicture` 合计 9.622 s，`vaSyncSurface` 只有 3 次且合计 3.708 µs，`vaQuerySurfaceStatus` 为 0 次，export 中位 18.333 µs。VA 调用之间另有约 1.696 s 落在 600 帧时间线中。该旧4槽批次因此把实时 UHD60 尾差归到 Wayland/KWin 的 DMA-BUF 呈现消费链，详见 [mpv 记录](../../linux-aw2511/mpv.md)。2026-12-08 起**标准客户端读回可用**（`vaGetImage` 支持 `hevc_main8_target`，只读可见矩形）。历史驱动全量解码 rc=0／frame=1797／IRQ +1797，前 8 帧逐帧 MD5 与软件参考 **MATCH**。第二个独立 IDR 忙碌目标的延后绑定也已验证。同片（`4d1d5870…`，`-threads:v 1 -extra_hw_frames 1`）由 `rc=251`／`ve0=60` 变为 `rc=0`／`ve0=+120`，像素门 **120/120**。最终包的 120 AU 尾速阶段 trace 中，SDK `DecodeVideoStream` 中位 **11.414 ms**、SBM 入队 0.451 ms。映射与 `reap` 呈双峰，60 帧中 33 帧新映射，映射中位 **4.409 ms**、均值 2.386 ms，命中帧约 0.02 ms；`reap` 中位 **2.310 ms**、均值 1.716 ms。整轮 `MAIN8_IOVA get=69/free=69/hits=51/free_errors=0`。Main8 现默认保留11个已归还映射。槽位曲线中4、6、8、9、10、11槽三轮尾速中位依次为 **54.105／61.662／70.740／69.852／69.543／69.656 fps**，GStreamer native-memory 在8槽饱和，FFmpeg hwdownload 继续受益到11槽。正式11槽包与同boot OMX 交错三对为 VA **69.610／69.481 fps**、OMX **56.455／56.288 fps**，VA 领先 **23.30%／23.44%**。120帧与600帧旧4槽/11槽 `framehash` 分别完全相同 `f9b96ffe…`、`61982ad3…`，PTS一致，零释放错误。 |
| 解码 | JPEG Baseline | 已板验小图 320×256 及 1920×1080 的逐行 4:2:0 单扫描 MJPEG。1080p60 同片原版 FFmpeg 与原装 OMX 各 300/300，可见像素 SHA 逐帧相同，均自然结束。`0.1.0-9` 在匹配的八个实载库下默认复用三个已归还映射。原版 FFmpeg `wrapped_avframe -f null`（硬件帧口径 `-hwaccel_output_format vaapi`）三轮中位／最慢 **88.028／87.527 fps**；2026-12-08 在驱动 `76a73733f94056c4` 上 7 轮交错复测为 **88.548／84.483 fps**（+0.6%／−3.5%）。缺省转移口径（不加 `-hwaccel_output_format`，ffmpeg 每帧 `av_hwframe_transfer_data`）约 56–60 fps，**不可用于与吞吐基线比较**。原装 OMX YV12 `fakesink` 同片为 **88.781／88.773 fps**。2026-12-09 同一 GStreamer `fakesink` 客户端按 native memory 协商，baseline 的 300 帧三轮 VA `VAMemory NV12` 为 **68.442／68.296／68.168 fps**，OMX `DMABuf YV12` 为 **88.666／90.254／87.850 fps**，历史进程墙钟 VA 中位差 **−22.97%**。随后把 JPEG marker 扫描从逐字节改为 libc `memchr`，候选驱动 `867f965e…` 在 baseline/candidate 两批共 12 对中把组中位从 **61.241** 提高到 **71.051 fps**（**+16.02%**），逐对提升中位 **+16.32%**，最慢轮 **+5.64%**；FFmpeg 主口径中位 **62.260 → 65.647 fps**（**+5.44%**，5/6 对为正）。候选 `vaEndPicture` 线程 CPU 由 **2.302 → 1.334 ms/帧**，instructions 中位降低 **22.2%**，`perf` 中 `scan_size` 从首要热点降到约 0.8%，300 帧像素哈希完全相同。候选同批 VA 稳定约 **72.5–72.7 fps**、OMX 中位 **88.651 fps**，尾速下 VA 仍落后 OMX **24.14%／24.50%**。最终包尾速阶段 trace 的单 AU 中位为 8.748 ms，其中 SDK `DecodeVideoStream` 为 **8.156 ms**，映射 0.029 ms、入队 0.504 ms、取图归还 0.025 ms，空读和显式休眠均为 0。相邻输出间隔中位 14.206 ms，扣除驱动内阶段后约 **5.46 ms** 位于公共 VA 调用之外，主要是 GstVA JPEG parser 与管线侧。`LIBVA_CEDARC_DEC_FINE_POLL=1` 累计九对尾速 A/B 为组中位 **+0.50%**、逐对中位 **+0.45%**、7/9 为正，收益不足，继续默认关闭。原厂 JPEG VConfig 实测为 `display=4/smooth=3`，但 VA 的 `4/3` A/B 没有改变约 73 fps 快档上限，两臂都出现约 63／73 fps 双档，且 IOVA 均 `get=2/free=2/hits=298`，故保持 `2/2`。mpv 0.40 默认 `hwdec-codecs` 不含 MJPEG，目标命令会软件解码并在上传阶段失败；进程私有加 `--hwdec-codecs=mjpeg` 后 120 帧 rc=0，保持 `hwdec-current=vaapi`、`VO: [dmabuf-wayland] ... vaapi[nv12]`、decoder drop 0、VE0 `+122`。 |
| 解码 | MPEG‑2 Simple / Main | 2026-12-10 起 `VAProfileMPEG2Simple` 默认上报。已验证范围是 32 对齐、逐行 4:2:0、≤704×576 的连续 I/P：首个 I 建立 sequence/closed GOP，P 核对上一参考 surface token、成功结果和 backing，保持同一解码器实例；v57 在完整 VA AU 后只重复当前序列头及扩展，`DecodeVideoStream(eos=0)` 在本次提交中完成。两条原片和 600 帧连续压力片见[实板回归](HIL-MATRIX.md#mpeg-2-simple-单帧完成)。原版 FFmpeg 对 704×576、5 I＋55 P、60 帧片源为 rc=0／60/60，VE0 `+125`、VE2 0、`CmaFree` 回差 0；原始 NV12 对软件参考共 60 帧，Y 与 UV 最大绝对差均为 2，不声明 bit-exact。B、场图、repeat-first-field、未验证 sequence/picture 扩展和 Main profile 仍拒绝。历史 320×256 全 I 与 704×576 全 I 门仍保留；2026-12-09 的 320×256 96 帧 mpv `dmabuf-wayland` 门为实时/`--untimed` 两腿 rc=0、drop 0。**MPEG‑2 Main 维持负结果**：`VAPictureParameterBufferMPEG2` 无 `temporal_reference`、FFmpeg 只传 slice、含 B 帧时锚点显示位置不可知 ⇒ 标准 VA-API 内不可关闭。证据在 `.qa/mpeg2-simple-ip-20261210/`。 |
| 解码 | VP9 Profile 0 | 已覆盖 1920×1080p60 和精确 3840×2160 两档，限于 8-bit、单 tile、非 frame-parallel，并保持单主线性 NV12。精确 UHD60 的 600 帧完整硬软 `framemd5` 相同，映射复用默认开启后的最后 300 帧尾速为 **77.533／77.084 fps**。620 个 AU 的 IOVA 账本为 `get=26/free=26/hits=594/free_errors=0`，缓存上限为 12，复用只接受已完成、同 FBM 池、同 backing 且 SDK 与显示队列均已归还的映射。同源 stock `omxvp9videodec` 在 AFBC=1 下输出全尺寸 YV12，绝对尾速为 **59.913／59.779 fps**。两条客户端路径不同，不计算严格同客户端倍速。目标 mpv 保持 `3840x2160 vaapi[nv12]`，untimed frame/decoder drop 为 0，实时 decoder drop 为 0、显示侧 drop 112。stock `vavp9dec` 对 IVF 在 `ivfparse` 阶段仍 not-negotiated。证据在 [VP9 P0 UHD 复用](../.qa/vp9-p0-iova-reuse-final-20261209/README.md)、[同包 A/B](../.qa/vp9-p0-iova-reuse-ab-20261209/README.md)、[OMX 参考](../.qa/vp9-p0-omx-reference-20261209/README.md) 与 [1080p 长流](../.qa/vp9-p0-long-20261209/README.md)。 |
| 解码 | VP8 Version0_3 | 匹配厂商插件时默认启用，仍只接受版本 0 码流。隐藏 alt-ref 样片 72 个可见帧逐帧匹配软解。另用 libvpx 实际编码的 v0/v1/v2/v3 各自板测：v0 为 60/60；v1–3 首帧均被拒绝，0 个 VE 中断。`VAProfileVP8Version0_3` 是一个 VA 枚举，并非四个版本都已支持。2026-12-09 最终包在同一 GStreamer `fakesink` native-memory 客户端上以8槽三轮验证，VA `VAMemory NV12` 为 **118.394／118.936／118.533 fps**，OMX `DMABuf YV12` 为 **121.637／112.789／121.880 fps**；VA 组中位／最慢差为 **−2.55%／+4.97%**，后一数字来自 OMX 第二轮偏低。8槽对旧4槽的三轮交错中位由 **108.217** 提高到 **118.401 fps（+9.41%）**，最慢由 **107.830** 提高到 **118.364 fps（+9.77%）**；GStreamer IOVA 由 `204/204/396` 降为 `7/7/593`。4、8、12、16、20、24槽诊断在8槽后均约117–119 fps，8槽是边际点。600 帧 `hwdownload,format=nv12` 的4槽/8槽 framehash 完全相同 `364dd0ce…`，PTS一致，FFmpeg IOVA 由 `468/468/132` 降为 `337/337/263`。最终包 Build ID 为 `7e2f4f12…`。8槽改动前 perf 包 Build ID `1067edff…` 的短采样有 349 个样本、238.174M cycles，27 个顶层驱动样本合计 **17.681M cycles**，占整轮 **7.42%**。最大单点 `vpx::vp8_control` 占整轮 **2.03%**，其余分散在提交、取图和归还路径。尾速阶段 trace 显示单 AU 中位 7.230 ms，其中 SDK `DecodeVideoStream` 为 **6.567 ms**，FBM 映射 0.028 ms、SBM 入队 0.457 ms、取图归还 0.022 ms，空读和显式休眠均为 0。`LIBVA_CEDARC_DEC_FINE_POLL=1` 三对没有收益。剩余差距主要受同步 SDK 解码调用限制，局部 parser 重写不在可减省区间。证据在 `.qa/tail-speed-20261209/remote-vp8-idle4-vs8/`、`.qa/tail-speed-20261209/remote-vp8-final-va-omx/`、`.qa/tail-speed-20261209/remote-vp8-idle4-vs8-pixels/`、`.qa/tail-speed-20261209/remote-vp8-final-mpv/`、`.qa/tail-speed-20261209/remote-vp8-perf/`、`.qa/tail-speed-20261209/remote-vp8-stream-trace/` 与 `.qa/tail-speed-20261209/remote-vp8-pacing/`。 |
| 解码 | VP9 Profile 2 | 限真 10-bit 4:2:0 的 3840×2160 子集，核对实际 split‑10 布局后输出单对象只读高 8 位 NV12。`0.1.0-11` 的原版 FFmpeg 对固定 UHD60 IVF 在 `-i` 前加 `-nofind_stream_info -threads:v 1`，**120/120** 帧与软件 `>>2` 一致，原 PTS/DTS 和自然 EOF 通过。三轮 `-f null` 中位／最慢 **60.800／60.572 fps**。见[提交分段及线程对照](OMX-DECODE-HISTORY.md#vp9-p2-的实际提交与输入解码线程)。2026-12-08 起**标准客户端读回可用**（`vaGetImage` 支持 `vp9_p2_target`）：主机 libvpx 生成的 Profile 2 UHD60 IVF （`-nofind_stream_info -threads:v 1`）rc=0／frame=120／IRQ +120，前 2 帧对软件 `>>2` **bit-exact**、前 8 帧 PTS 一致。 |
| 解码 | MPEG‑4 Part 2 Simple | 流式路径限精确 176×144、720×576、1920×1080，走 XVID `0x10a`，输入为 8-bit 逐行单包 I/P 且无 resync。`0.1.0-16` 用原版 FFmpeg 从同一解码表面只读映射线性 NV12。576p25 和 1080p60 压力流分别与原装 OMX **150/150**、**300/300** 可见像素一致，均自然结束。 |
| 解码 | MPEG‑4 Part 2 Advanced Simple | 同命名空间五库匹配才自动上报，限 1920×1080 单包 I/P。`0.1.0-16` 用原版 FFmpeg 只读直映，压力片 **300/300** 可见 NV12 SHA 与同流原装通用 OMX 一致，原包 PTS 全缺，解码自然 EOF。历史 `-f null` 中位／最慢 **86.240／84.991 fps**，适用于该压力工况。2026-12-08：**已默认启用**已归还 IOVA 映射复用＋四槽历史间隔预测（`LIBVA_CEDARC_MPEG4_ASP_IOVA_REUSE=0`／`_PREDICT=0` 可关，`_AUDIT=1` 逐事件审计；仅在 1920×1080 ASP＋单线性 NV12＋运行库就绪＋跨度校验通过时生效，其余配置不启用）。同 boot 配对实测：默认线程 **+7.8%**、单输入线程 **+15.5%**；`reuse=1 get=171 free=171 hits=129`、`fallback=none`、错误 0，像素 **300/300** 与参考一致、异常事件 0。2026-12-09 在 boot `59db682d…` 上用最终包复核，`vainfo` 仍上报 `VAProfileMPEG4AdvancedSimple`，同一 300 帧源自然 EOF、300/300、0 解码错误，`ASP_IOVA reuse=1 get=4/free=4/hits=296`、`fallback=none`、错误 0；四槽上限继续保留。 |
| 解码 | H.263 Baseline | 普通短头的 QCIF/CIF I/P 子集仅在调用方提供原始头的前 7 字节时验证通过，不广告。标准接口内无法取得所需输入：FFmpeg `h263dec.c` 的 `decode_slice` 以 `gb.buffer + get_bits_count(&s->gb) / 8` 起提交，原始头的 PSC/TR/PTYPE/PQUANT 前 6 字节不进入任何 VA 缓冲；`vaapi_mpeg4.c` 提交的 `VASliceParameterBufferMPEG4` 与 `VAPictureParameterBufferMPEG4` 也没有 TR 与 UMV 字段，而 `cc_h263_au` 的 `source` 与 `tr` 只能由这两处提供，且 UMV 位会改变 P 帧像素。对照矩阵的 H.263 目标（1080p60）本身也超出 Baseline 短头尺寸表。 |
| 处理 | VideoProc crop / scale / transform / SDR CSC | 默认上报 `VAProfileNone / VAEntrypointVideoProc`，范围至 4096×3840。全局 NV12 surface 在 16×16–4096×3840、宽高偶数时可创建，decode/encode context 仍按各自已验证尺寸拒绝错误绑定。Identity 仍使用已验精确 CPU surface copy。非 identity 使用 `/dev/g2d` 的线性 NV12 DMA-BUF `G2D_CMD_BITBLT_H`，源 clip 可取偶数对齐区域，C ABI 覆盖非零 x/y origin 的四象限源。`32×32+16,16` 源再叠加90度与H mirror、写入32×64目标的顶部32行时，可见Y/UV正确且底部padding保持0。输出必须从目标左上角开始并保持目标宽度，只允许高度小于目标，用于 1920×1080 写入 1920×1088 类池对象；更窄输出会触发 G2D UV 横向 padding 写入，因此拒绝。实际 backing 的 pitch、UV offset 和范围逐项校验，不要求等于软件上传对齐布局。`DEFAULT`／`FAST`／`HQ`／`NL_ANAMORPHIC` 和 `INTERPOLATION_DEFAULT`／`NEAREST_NEIGHBOR`／`BILINEAR`／`ADVANCED` 都映射到同一 G2D scaler，当前不声明独立质量或插值差异。Pipeline caps 广告 NV12、14 个标准 color-standard、四个 rotation bit 和 H/V mirror，并允许四个独立 VideoProc context 并存；90/270 要求 source region 宽高交换，180 与镜像保持尺寸。Rotate+scale 在 post-rotate尺寸不同时使用精确等于最终输出尺寸的缓存system DMA-BUF：先缩放再旋转/镜像，两次G2D ioctl均同步，CPU不做整帧像素拷贝；VideoProc context销毁时归还临时backing。C ABI以四象限源验证`32×32+16,16 → 16×32 scale → 32×16 rot90+H`，输出象限`32/96/160/224`且UV为128。板端stock GStreamer `vapostproc`没有`video-direction`属性，单元素rotate+scale客户端门暂缺，驱动组合路径由C ABI独立覆盖。显式 SDR CSC 支持 H.273 matrix 1（BT.709）、5/6（BT.601）与 9（BT.2020 non-constant）之间的 matrix/range 转换，使用缓存的精确输出尺寸 ARGB8888 system DMA-BUF 做 NV12→RGB→NV12 两次 G2D pass；primaries、transfer、chroma sample location 必须相同，PQ/HLG tone mapping、HDR metadata 和真 10-bit CSC 明确拒绝。Rotation/mirror+CSC 先转到轴交换后的缓存 NV12，再由 G2D rotate engine 输出，共三次同步 pass。当前 KMD 把 crossing range 的 YUV2RGB 系数表存反，驱动在 limited→full 第一 pass 交换 selector range 后选择正确系数。成功的 VPP upload 输出允许精确布局的只读 PRIME2 导出，供 `dmabuf-wayland` 使用。无显式 filter、像素格式转换、去交错、合成、HDR metadata 或第二输出；拒绝 pipeline 或 G2D 后端失败会输出一次状态、几何和颜色属性诊断，VPP begin 失败另有一次 target 所有权诊断。2026-12-10 的 stock FFmpeg 以 HQ/FAST 各完成 Main8 UHD 600/600，Main10 与 HDR10 各完成 HQ 120/120；stock FFmpeg 的 BT.601 limited→BT.709 limited 四象限单帧输出为 `Y=16/234/62/31`，并明确记录两次 G2D；C ABI 的 rot90、rot180、V mirror、rot90+H 和 64×64→16×32→32×16 组合均按预期象限与颜色通过；stock FFmpeg 连续串接 `scale_vaapi,transpose_vaapi` 现已成功，四个 context 各自拥有 buffer 与临时 backing，第五个 context 返回 `MAX_NUM_EXCEEDED`；三份 Jellyfin 新片源复核中，8bit Main 与 10bit Main10 high-8 的 bt709/tv 输入各完成2/2两-pass CSC；HDR10 的 bt2020nc/PQ/bt2020 输入可用 matrix 9 转到 BT.601/709，C ABI 硬件输出与标准 BT.2020 推导仅有 ±1 量化差，stock FFmpeg/mpv 实际路径出现 `gamut=2`，mpv 保持 `dmabuf-wayland 1920x1080 vaapi[nv12]`、decoder/frame drop 0；真实输出 signalstats 非黑屏，首帧对软件 bicubic 的 PSNR 为 37.46–40.03 dB、SSIM 为 0.99137–0.99389。stock GStreamer `vah264dec → vapostproc` 完成128×96→96×72 30 帧，G2D IRQ `+30`；stock `videocrop → vapostproc` 的 320×180→160×90 五帧与软件参考为 PSNR 36.793 dB、SSIM 0.994780。stock mpv 显式 `lavfi=[scale_vaapi=...]` 以 `dmabuf-wayland 1920x1080 vaapi[nv12]` 完成 untimed 30 帧和实时 120 帧。`transpose_vaapi` 七方向各在 1080p 120/120；UHD七方向也各120/120，90/270输出2160×3840。两档首帧均与同源硬件解码后的软件旋转/翻转逐字节相同。直接system DMA-BUF UHD旋转为8.35 ms且零mismatch，证明此前2304高度限制是VA策略边界。当前 4K→1080p BITBLT 为30.5–36.3 ms，1080p rotate/flip 约3.1–6.3 ms，UHD rotate/flip约9–18 ms。显式 CSC 的 4K→1080p FAST 路径最后300帧三轮尾速中位／最慢为 `15.775／15.720 fps`，同输入 FAST scale 为 `20.502／20.365 fps`，CSC 各慢23.06%／22.81%；仅解码为 `69.153／68.546 fps`。rotation/mirror+CSC 的4K链最后300帧三轮尾速中位／最慢为 `14.997／14.925 fps`，比 no-transform CSC 低4.93%／5.06%。v28 内核启用 `CONFIG_G2D_BUF_CACHED=y`；HDR10 单线程 600 帧最后300帧为仅解码 `63.086 fps`、4K→1080p scale `22.574 fps`、scale+BT.2020→BT.709 `19.377 fps`。默认 stock mpv 的窗口缩放由 KWin/libplacebo 完成，不会自动使用 `scale_vaapi`；显式 VA filter 使用固定尺寸，因此窗口化或非点对点显示不属于当前可优化范围，详见缺口文档。证据在 `.qa/g2d-csc-20261210/`、`.qa/g2d-csc-transform-20261210/`、`.qa/vpp-multi-context-20261210/`、`.qa/vpp-four-context-20261210/`、`.qa/g2d-scale-candidate-20261210/`、`.qa/g2d-transform-candidate-20261210/`、`.qa/vpp-identity-20261210/` 与 `.qa/vpp-uhd-identity-20261210/`。 |
| 编码 | H.264 High `EncSlice` | 原版 FFmpeg `hwupload` 已验 **1280×720 High L4、1920×1080 High L4.2**，各 60/60、单片 I/P、GOP30、自然 EOF、严格软解。1080p 软件上传接受写入完成的自有 DMA-BUF，1088 行编码 context 须实际裁剪到 1080。非 UHD imported PRIME2 现按精确布局准入并在 surface 生命周期复用 IOVA。请求 CBR 8 Mbps，实测 1.850072/2.065312 Mbps；`0.1.0-7` 同片三轮中位／最慢 **59.789/59.684 fps**，仅验证该 1080p30 软件上传工况，不计 UHD 或原厂差速。 |
| 编码 | H.264 High UHD `EncSlice` | 3840×2160p30 High L5.1 软件上传与 imported PRIME/PRIME2 子集无需 UHD 开关。原版 FFmpeg `-async_depth 1` 通过 GOP30、自然 EOF、严格软解和逐包对照。VE2 存在 IOMMU 时，自有上传默认用 system DMA-BUF，imported UHD 精确布局默认开放；`LIBVA_CEDARC_ENC_UHD_IMPORTED=0` 仅作诊断关闭。stock FFmpeg 显式通过 `renderD128` 完成 `VAAPI→DRM_PRIME→VAAPI`，未设置 UHD 开关的最终包通过 **65/65** 与 **600/600**，码流 SHA-256 分别为 `4253391c…`、`29d03b2c…`，VE2 `+65/+600` 且 `CmaFree` 不变。VE2 encode/fetch 隔离默认启用；600 帧串行/隔离尾速中位／最慢为 **20.140／19.951** 对 **28.536／27.741 fps**，最终默认臂 **29.290 fps**。`LIBVA_CEDARC_ENC_UHD_FORCE_PRIME1=1` 另验 ABH/PRIME 1 fallback，PRIME1/PRIME2 120 帧输出相同且严格软解 120/120。历史 CMA-only imported `18.513–18.738 fps` 与隔离失败只作为旧构建证据。该批次 `make rust-check-submit` 79/79。证据在 `.qa/render-dmabuf-default-20261210/` 与 `.qa/system-imported-uhd-isolate-20261210/`。 |
| 编码 | HEVC Main | **默认上报** `VAEntrypointEncSlice`。`0.1.0-56` 用未修改的 stock FFmpeg 7.1.x 编码 1920×1080、30 fps、60 帧，rc=0、输出 238986 B、SHA-256 `eaa90ef8…`，`ffprobe` 为 Main 1920×1080 L4，严格软解 **60/60**；码流含 2 组 VPS/SPS/PPS、2 IDR、58 P，VE2 `+60`，每 GOP 参数集完整。生成文件再由 stock mpv 软件解码、`VO: [gpu] 1920x1080 yuv420p` 实际播放 60 帧，rc=0。**已知 SDK 缺陷**：stock 请求 strong-intra 0，实际码流为1；请求 picture QP 30，PPS 仍为 `init_qp_minus26=0`，即 QP26；请求 CU-QP-depth 2，实际为1。当前以可播放为发布门限，接受这组明确的 SDK 替换并输出一次 warning，其他 QP、slice 和工具组合仍拒绝。loop-filter 请求和实际输出均为1，并由 packet gate 强制相等。最终包 SHA-256 `8c6eff4e…`、驱动 `f5aefa86…`。内部 exact QP26 子集另通过 30/30 帧、输出 SHA-256 `537d99f4…`。证据在 `.qa/hevc-playable-default-v56-20261212/`、`.qa/hevc-accepted-subset-v49-20261211/` 与 `.qa/hevc-feature-caps-probe-20261210/`。 |
| 编码 | JPEG Baseline `EncPicture` | 原版 FFmpeg `hwupload` 已验 320×256 NV12 的 60/60 帧，严格软解 Y/U/V 最大误差各 1。`0.1.0-11` 另验证 3840×2160p15 Q50，60/60 同原生整流、自然 EOF、严格软解。同步预热文件中位／最慢 **19.942／19.543 fps**，密封内存输入 **20.431／19.532 fps**。2026-12-10 的显式 `renderD128` pipeline 再验 imported MJPEG：3帧、三对60帧、以及修复后 imported 120帧3/3与普通120帧1/1均与对应普通路径逐字节一致，全部严格软解通过。120帧四轮均为15,627,120 B、SHA-256 `cdccd50a…`。imported尾速约16.5–17.7fps，普通臂出现已知MJPEG慢档，短窗不作稳定A/B收益结论。证据在 `.qa/renderd128-imported-uhd-20261210/jpeg/` 与 `.qa/imported-transient-binding-20261210/`。 |
| 编码 | H.264 Baseline / CB / Main | 默认上报标准 `EncSlice`。`0.1.0-17` 用未修改的 FFmpeg 7.1.5 在 1920×1088 context、1920×1080 completed upload 上验证三个 profile 各 **60/60** 帧、level 4.2、严格软解通过，VE2 `+180`、`CmaFree` 不变。`h264_vaapi` 的 Baseline 请求使用数值 `66`，当前 SDK 输出 Constrained Baseline profile_idc 66 码流，仍满足 Baseline 请求。结构包校验继续执行，`cc_va_enc_set_h264_verifier()` 仅为内部诊断的可选钩子。证据在 `.qa/h264-standard-profiles-20261210/`。 |

**HEVC Main10 4K60+10% 与 CPU 6/7（2026-12-11）**。A733 的 CPU
6/7 最大 2.002 GHz，CPU 0–5 最大 1.794 GHz。Jellyfin Main10/HDR10
在默认调度下约 63–65 fps；`taskset -c 6-7` 后，v43 三对中位／最慢为
Main10 `67.758/67.576 fps`、HDR10 `68.197/68.107 fps`。最终
`0.1.0-44` 的 A1 参数集缓存把默认调度下驱动自占用从
`10.57%/8.95%` 降到 `5.97%/5.15%`，最终包 CPU 6/7 单轮为
Main10 **69.451 fps**、HDR10 **67.830 fps**，均超过 66 fps。
Main10/HDR10 120 帧原始 NV12 framemd5 与 v43 逐字节相同，Main8
120 帧回归通过。stock mpv 保持
`taskset -c 6-7 mpv --profile=fast --hwdec=vaapi --vo=dmabuf-wayland`，
无 `vaapi-copy`，untimed decoder/frame drop 为 0；实时显示 drop
仍需结合 VA 表面归还、mpv 排队和 KWin/PVR 呈现时序分析。证据在
[`.qa/hevc-main10-cache-affinity-ab-20261211/`](../.qa/hevc-main10-cache-affinity-ab-20261211/README.md)
与 [`../.qa/hevc-ps-cache-final-gate-20261211/`](../.qa/hevc-ps-cache-final-gate-20261211/README.md)。

**HEVC Main10 Jellyfin UHD60 复核（2026-12-10）**。板上同族 BT.709
Main10 文件在旧 reset 策略下的 FFmpeg 600 帧尾速为
**57.996／57.578 fps**，BT.709 Main
8-bit 为 **69.348／69.345 fps**，BT.2020/PQ HDR10 Main10 为
**58.023／58.001 fps**。mpv 实时显示侧 drop 分别为 474／228／483，
三路 `decoder-frame-drop-count` 均为 0，`--untimed` 的 frame/decoder
drop 均为 0，输出保持 `dmabuf-wayland vaapi[nv12]`。因此 10-bit I/P
相对源60 fps仍低约3%，但同源原装OMX AFBC的10bit/HDR10尾速只有
`58.180／57.078`与`57.015／56.502 fps`，VA已持平或略快；8-bit Main
 VA相对OMX领先约17.9%。实时播放还叠加呈现侧成本。旧 10-bit perf 的
IOVA 为 `100/100/501`，smooth=2/3 不扩大有效池，
尾速中位／最慢只提高 **0.17%／0.64%**，该候选已撤回。
后续 quiescent old-GOP reset 归还修复把同一 600 帧文件的 IOVA 降为
**`3/3/598`**。同 boot 三对尾速中位／最慢由
**58.325／57.465** 提高到 **63.016／62.889 fps**，提升
**8.04%／9.44%**，600 帧 framemd5 与基线完全一致。证据在
`.qa/hevc-jellyfin-sdr-mpv-20261210/`、
`.qa/hevc-jellyfin-sdr-ffmpeg-tail-20261210/`、
`.qa/hevc-hdr10-mpv-20261210/`、
`.qa/hevc-hdr10-ffmpeg-tail-20261210/` 与
`.qa/hevc-main10-profile-20261210/`、`../.qa/hevc-main10-smooth3-ab-20261210/`、
`../.qa/hevc-jellyfin-omx-tail-20261210/` 与
`.qa/hevc-main10-reset-return-20261210/`。
reset-return 修复前的 H.264 显示归还最终包在 boot `caeaf310…`
的同 boot OMX 对照中，
Main10 VA 为 **57.091／56.877 fps**、OMX为
**57.258／56.962 fps**，VA低 **0.29%／0.15%**；Main8 VA为
**69.000／68.880 fps**、OMX为 **58.489／58.318 fps**，VA高
**17.97%／18.11%**。两条 `--untimed` frame/decoder drop均为0；实时三轮
显示侧drop为Main10 `442／372／348`、Main8 `12／10／10`，decoder drop
全为0。证据在 `.qa/hevc-jellyfin-final-20261210/` 与
`.qa/hevc-jellyfin-realtime-repeat-20261210/`。
同包随后在一个批次内复测HDR10、BT.709 Main10和BT.709 Main8三条UHD60
文件，FFmpeg/OMX各9个正式600帧尾窗、mpv 3个untimed和9个实时600帧：

| 文件 | VA中位／最慢 | OMX中位／最慢 | VA差 |
| --- | ---: | ---: | ---: |
| HDR10 Main10 | **57.567／57.223 fps** | **56.747／56.458 fps** | **+1.44%／+1.35%** |
| Main10 | **57.252／57.206 fps** | **57.465／57.315 fps** | **−0.37%／−0.19%** |
| Main8 | **69.508／69.244 fps** | **58.658／58.504 fps** | **+18.50%／+18.36%** |

实时三轮显示侧drop依次为`488／482／468`、`479／413／467`、
`207／245／212`，所有mpv腿decoder drop为0并保持
`dmabuf-wayland 3840x2160 vaapi[nv12]`。HDR10的
`bt.2020-ncl/bt.2020/pq/limited`与compositor color-surface设置通过。
三条untimed虽无frame/decoder drop，但首画面到成功结束只有
`40.609／49.579／57.061 fps`。Main8的服务端VA尾速为69.508 fps，
因此其零drop播放仍低于60 fps不能由解码块解释。HDR10 untimed的IOVA
为`502/502/99`，Main10为`105/105/496`，表明呈现侧归还节奏会限制映射
复用。当前能确定的边界是VA表面归还与dmabuf-wayland/KWin/PVR呈现消费，
尚不能单独归责VA export或GPU。当前板端stock GStreamer没有注册
`vah265dec`，不能补同客户端VAMemory隔离；`--vo=null`会回退软件解码，
已作为无效探针剔除。证据在
`.qa/hevc-jellyfin-threeway-current-20261210/`与
`.qa/hevc-jellyfin-boundary-isolation-current-20261210/`。
原装 OMX 对同一 HDR10 文件只读审计为 `display=4/smooth=3`、AFBC10bit。
按当前线性 NV12 合同只改 FBM 为 `4/3` 时，IOVA 仍为 `100/100/501`，
三对尾速全部变慢，组中位／最慢 **−1.05%／−0.69%**，因此 VA 保持
`display=2/smooth=2`，不把 AFBC 引入主输出。

**H.264 length4 CABAC 熵尾优化（2026-12-09）**。显式 NAL 长度、slice
header 和 `slice_data_bit_offset` 仍由驱动校验，CABAC 熵尾交给 VE；
Annex B 与 CAVLC 保留完整 RBSP 扫描。旧包到新包的 6 对长片尾速全部
为正，逐对中位约 **+2.69%**、最慢轮约 **+2.27%**。600/600 帧 NV12/PTS
`framemd5` 与旧包完全相同，驱动 self 由 **10.93%** 降至 **2.52%**。
150 帧短片旧候选与 OMX 差距为 **3.28%／1.87%**，最终8槽同boot六对为
VA **122.055／120.897 fps**、OMX **121.999／121.373 fps**，VA中位高
**0.046%**、最慢只低**0.392%**。600 帧三帧重排
长片由基线 `93.214／92.801` 提升到 `104.488／104.294 fps`，对OMX差距
缩小到 **7.81%／7.82%**。2026-12-10 默认采集 quiescent 显示归还证据后，
同一长片4→8槽由 `107.565／106.792` 提高到
`115.249／114.822 fps`，IOVA 由 `144/144/456` 降为 `8/8/592`；
8/11/12/16/32槽不再改善，最终默认8槽。机制是精确标记所有成功从SDK
显示队列归还的重排picture，同时保留selected回退；仅用于
≤1920×1088 H.264 的 selected 额外匹配，quiescent归还证据同时覆盖
已验证 exact UHD。
目标 mpv 的 `profile=fast + hwdec=vaapi +
dmabuf-wayland` 120 帧两腿 decoder drop 均为 0，`--untimed` frame
drop 为 0，实时播放仍记录到显示侧丢帧。证据在
[AVC CABAC tail](../.qa/avc-cabac-tail-20261209/README.md)、
[8槽边际曲线](../.qa/h264-idle-slot-curve-20261210/)与
[最终8槽门禁](../.qa/h264-idle8-final-gate-20261210/)。

**H.264 8-bit UHD30（2026-12-09）**。解码 caps 对 Baseline／Constrained
Baseline／Main／High 开放两个精确 context：3840×2160（内部表面池另对
3840×2176）和硬件最大值4096×2304。大尺寸表面保持VA-owned，不开放
PRIME2 import。原版 FFmpeg
的原始 CB 与生成 Main／High 样片均为 **72/72**，硬软逐帧 hash 与
`framemd5` 完全相同。最终包再用同一批回归同时验证 4K CB **72/72** 和
1080p High **150/150**，硬软 hash 分别完全相同，VE0 总增量为 `+222`、
VE2 `+0`。精确 UHD 已默认复用已归还 IOVA 映射，最终采用 8 槽。
300 帧 4K30 CB 的同包 A/B 由 `38.712／38.463 fps` 提高到
`55.434／52.970 fps`，中位为关闭时的 **143.19%**；软件、关闭和开启
三份 `framemd5` 相同，开启臂 IOVA 为 `get=2/free=2/hits=298` 且零错误。
最终同客户端交错三轮为 CB VA `52.411／51.141 fps` 对 OMX
`43.724／43.419 fps`，VA 领先 **19.87%／17.79%**；4096 High I/P
VA `48.326／46.758 fps` 对 OMX `39.439／39.101 fps`，VA 领先
**22.53%／19.58%**。原版 FFmpeg 单解码线程最后150帧为 CB
`54.978／54.911 fps`、4096 High I/P `46.928／46.908 fps`。Annex B 的
`Reader::skip_plain` 已改为有边界的 libc `memchr(0x00)` 零搜索；8 对同
boot 尾速相对改前包把组中位／最慢提高 **3.19%／4.40%**，逐对中位
**+2.29%**、6/8 对为正；1080p 三对组中位／最慢为
**+0.76%／+0.27%**。4K profile 中项目驱动 self 由 **28.80%** 降到
**4.40%**，`skip_plain` 由 **20.22%** 降到 **1.40%**。字节级等价测试已
加入 `make rust-check`。目标 mpv 的
`--profile=fast --hwdec=vaapi --vo=dmabuf-wayland` 在最终包 120 帧
3840 CB 两腿和 4096 untimed 腿均 frame/decoder drop 0；4096 实时腿
decoder drop 0、仅显示侧 drop 1，四腿均保持 `vaapi[nv12]`。UHD length4
也在 CB/Main/High 功能通过，但 CB 三对
组中位／最慢只提高 **0.76%/+1.11%**，Main/High 五对为
**0.36%/0.61%**，instructions 未下降，因此默认继续 Annex B。当前
1080p 短路和 600 帧重排 profile 的 driver self 分别为 **2.35%/3.78%**，
最大单节点 0.53%/0.64%。证据在
[UHD CB](../.qa/avc-uhd-cb-20261209/README.md)、
[profile matrix](../.qa/avc-uhd-profiles-20261209/remote/)、
[VA/OMX 尾速](../.qa/avc-uhd-cb-long-va-omx-20261209/remote/) 与
[最终包回归](../.qa/avc-uhd-cb-final-regression-20261209/remote/)、
[zero-search A/B](../.qa/h264-uhd-memchr-ab-20261209/README.md)、
[IOVA 复用最终验收](../.qa/avc-uhd-iova-reuse-final-20261209/README.md)
与[最终默认门禁](../.qa/avc-uhd-final-default-gate-20261209/README.md)。

Pure Baseline 的 72 帧全像素证据在
[H.264 Baseline UHD](../.qa/avc-pure-baseline-uhd-20261209/README.md)。
原版 FFmpeg/mpv 受客户端 profile 66 hardware 表限制，只有 stock
GStreamer `vah264dec` 能实际到达该路径。

4096×2304@30在关闭4K自动缩放时全尺寸通过。CB、Main B2、High B2各
30/30，完整硬软`framemd5`与PTS相同；最终包同组默认复用IOVA分别为
CB`4/4/26`、Main B2`21/21/9`、High B2`20/20/10`且错误0。目标mpv
保持4096×2304`vaapi[nv12]`，untimed frame/decoder drop为0；最终包
实时decoder drop为0、显示侧drop为1，旧批显示侧14只作历史。
pure Baseline最大值另由stock GStreamer在
`6.6.98-26+pllclear1-aw2511`上通过30帧全像素SHA。
该尺寸最终包profile的driver self只有2.30%，最大驱动节点0.42%；
stock parser占6.39%、libc占25.68%，没有超过1%的驱动热点。
[4096×2304证据](../.qa/avc-4096x2304-20261209/README.md)。

**VP8 当前相位复核（2026-12-09）**。旧 8 槽批为
VA `118.533／118.394 fps`、OMX `121.637／112.789 fps`，按旧口径显示
VA 中位低 2.55%。当前正式包同 boot 为 VA `118.062／117.940 fps`、
OMX `112.597／112.578 fps`，VA 中位／最慢领先
**4.85%／4.76%**。OMX 存在约 112.6 与 121–125 fps 两个相位。
当前驱动 self 约 3.1%，`vp8_control` 与 `Vp8Bits::uint` 合计约 1.36%。
VA VP8 参数不提供 refresh/copy 字段，control partition 必须继续解析以维护
last/golden/alt 表面。证据在
[VP8 当前复核](../.qa/vp8-current-20261209/README.md)。

**HEVC Main10 I/P 当前尾速**。上一正式包
`65e0f51d…`／驱动 `398fd5c0…` 把普通、非重排 Main10 I/P 的已归还映射
上限从4提高到11。同一 boot `59db682d…` 的
95.448／98.815 Mbps UHD60 I/P（120帧样片，取最后60个输出间隔）三轮尾速由 **48.095／47.071 fps**
提高到 **64.348／63.374 fps**，中位／最慢提升 **33.79%／34.64%**。
IOVA 从 `80/80/40` 降为 `11/11/109`。独立读回120/120高8位 NV12
与参考逐帧相同、PTS为 `1/60`、自然 EOF；目标 mpv 120帧保持
`dmabuf-wayland vaapi[nv12]`，decoder/frame drop均为0。证据在
`.qa/main10-idle11-final-20261209/`。

A1 重排随后用HEVC批次正式包 `4e78daea…`／驱动 `d5832781…` 对上一包
完成600帧同 boot 三代交错，最后300帧尾速中位／最慢由
**41.234／40.844 fps** 提高到 **53.050／52.839 fps**，提升
**28.66%／29.37%**。IOVA 由 `392/392/208` 降为 `41/41/559`；
600/600像素、PTS/DTS、自然 EOF、VE0/VE2 `+600/+0` 和清理均通过。
目标 mpv 的 `--untimed` 120帧无 drop，实时腿 decoder drop为0、
显示侧 drop为85，均保持 `dmabuf-wayland vaapi[nv12]` 且无 copy。
标准 FFmpeg 加 `-extra_hw_frames 4/8/16` 各两轮后，IOVA 全部保持
`41/41/559`，尾速变化低于2%，说明该客户端没有暴露超过11个有效表面。
正式包相位诊断中，VE等待占尾窗70.52%、SDK占73.53%，IOVA GET/FREE
合计仅1.32%，11槽已基本消除映射瓶颈。
证据在 `.qa/hevc-reordered-idle11-ab-20261209/` 与
`.qa/hevc-reordered-idle11-mpv-20261209/`、
`.qa/hevc-reordered-pool-probe-20261209/`、
`.qa/hevc-reordered-idle11-phases-20261209/`。

VP8 行中的 Build ID `7e2f4f12…` 指当时的8槽验证包。最新 H.264 8槽
正式包 Build ID 为 `27745f32b3c28fdcddadfa3feb6f869b115b4449`；
上一显示归还包 Build ID 为 `74e3f6056ebc536656c63cde72530c06ae52118b`；
上一 exact UHD 映射复用包为 `a1657eae5f130cf3384c993dbcaf7f326347f77e`；
上一 VP9 P0 UHD 映射复用包为
`680521da7c701864a0c79d03cd5ccff98328632c`。

### VA 与 OMX 尾速对照（2026-12-09）

上表中的旧 2026-12-09 fps 是进程
墙钟，保留作历史追溯。GStreamer 尾速取首个输出后的固定最后窗口，
FFmpeg 尾速取 `-progress` 的最后 300 帧窗口，初始化与 teardown 不入分母。

| codec | VA `VAMemory NV12` 中位／最慢 | OMX `DMABuf YV12` 中位／最慢 | VA 差 |
| --- | ---: | ---: | ---: |
| AVC High 1080p60 当前8槽 | `122.055／120.897 fps` | `121.999／121.373 fps` | **+0.046%／−0.392%** |
| AVC CB UHD30（300 帧） | `52.411／51.141 fps` | `43.724／43.419 fps` | **+19.87%／+17.79%** |
| AVC High 4096×2304@30（300 帧） | `48.326／46.758 fps` | `39.439／39.101 fps` | **+22.53%／+19.58%** |
| HEVC Main8 UHD60 | `69.610／69.481 fps` | `56.455／56.288 fps` | **+23.30%／+23.44%** |
| VP8 v0 1080p60 | `118.062／117.940 fps` | `112.597／112.578 fps` | **+4.85%／+4.76%** |
| MJPEG 1080p60 | `89.848／89.278 fps` | `99.897／98.099 fps` | **−11.89%／−9.88%** |

VP9 P0 没有 stock GStreamer 的同客户端行。原版 FFmpeg 精确 UHD60
600帧在映射复用默认开启后，最后300帧尾速为**77.533／77.084 fps**，
620个AU的IOVA为`26/26/594`且错误0。目标mpv的untimed frame/decoder
drop为0，实时decoder drop为0、显示侧drop为112。
同源原装OMX AFBC YV12的绝对尾速为**59.913／59.779 fps**；客户端不同，
不报告严格同客户端倍速。

HEVC Main8 取 boot `c800398e…` 的11槽交错三对，VP8 当前包取
boot `e068dcb9…`，AVC 1080p 取 boot `5153d07e…`。H.264 exact UHD
最终性能与最终包默认门禁分别取 boot `ccc078c3…`、`74b507b4…`。
完全 stock MJPEG 取 boot `08c5fde8…`。

HEVC Main8 已默认保留11个已归还映射。4、6、8、9、10、11槽三轮尾速
中位依次为 `54.105／61.662／70.740／69.852／69.543／69.656 fps`。
GStreamer native-memory 在8槽已经饱和为 `get/free/hit=9/9/591`，
FFmpeg hwdownload 仍从11槽获益，因此覆盖完整11表面池。
正式11槽包对旧4槽包的逐对提升为
`+30.04%／+28.19%／+29.05%`。正式包与同boot OMX 交错三对的 VA
中位／最慢为 **69.610／69.481 fps**，OMX 为
**56.455／56.288 fps**，VA 领先 **23.30%／23.44%**。
120帧和600帧旧4槽/11槽 framehash 分别完全相同
`f9b96ffe…`、`61982ad3…`，PTS 一致。
目标 mpv 路径也用
`--profile=fast --hwdec=vaapi --vo=dmabuf-wayland --untimed --frames=120`
跑通，rc=0，保持 `hwdec-current=vaapi`、`current-vo=dmabuf-wayland`、
`VO: ... vaapi[nv12]`，decoder drop 和 frame drop 均为0。

H.264 1080p 的多 picture 显示归还标记把 selected 原回退与额外重排
picture 同时保留。旧候选150帧短片由 `108.228` 提高到 `118.135 fps`，IOVA
`56/56/94→9/9/141`；600帧三B长片由 `93.214／92.801` 提高到
`104.488／104.294 fps`，IOVA `474/474/126→173/173/427`。短片对OMX
低 **3.28%／1.87%**，长片旧候选低 **7.81%／7.82%**。2026-12-10 把
quiescent显示归还证据从verbose审计中解耦，在`display=0`且vendor
decoder持有数与本地未归还mapping数一致时，为从未进入显示队列的picture
补齐归还证据。600帧三B长片4→8槽尾速中位／最慢由
**107.565／106.792**提高到**115.249／114.822 fps**
（+7.14%／+7.52%），IOVA由`144/144/456`降为`8/8/592`；
8/11/12/16/32槽均为`8/8/592`，因此最终默认8槽。最终同boot三对VA为
**114.624／114.566 fps**、OMX为**115.656／110.795 fps**，VA中位只低
**0.89%**、最慢轮高**3.40%**。最终150帧短片六对为VA
**122.055／120.897 fps**、OMX **121.999／121.373 fps**，VA中位高
**0.046%**、最慢只低**0.392%**。150帧短片三对的
默认臂最慢轮提高**0.16%**；600帧长片与3840×2160 High B2的默认、
4槽和软件`framemd5`分别完全相同。exact UHD不启用按selected的额外
重排标记，但使用同一quiescent归还证据。最终包perf的驱动self约2.18%、
最大单点0.31%，新增picture→slot查找没有形成新热点。VP8 的4→8槽
尾速中位／最慢提升
**9.41%／9.77%**，GStreamer IOVA 从 `204/204/396` 降为 `7/7/593`，
12–24槽不再增长，因此默认8槽。Main8 的11是当前客户端的实际表面池大小，
内部槽位扫描上限仍为32。H.264的
`LIBVA_CEDARC_H264_IDLE_SLOTS=1..=32`只用于诊断覆盖，非法值回落默认8。
证据在[8槽边际曲线](../.qa/h264-idle-slot-curve-20261210/)与
[最终8槽门禁](../.qa/h264-idle8-final-gate-20261210/)。

JPEG `memchr` 的尾速 A/B 为 baseline 中位 **63.177 fps**、候选
**73.231 fps**，组中位 **+15.91%**，逐对提升中位 **+10.30%**，
最慢轮 **+6.01%**。候选仍比 OMX 低 **24.14%**。

HEVC Main8 的原版 FFmpeg 尾速为默认线程中位／最慢
**52.562／52.519 fps**、`-threads:v 1` **71.541／69.862 fps**，
逐对提升 **30.84%～37.10%**，120 帧 NV12 哈希相同（`fcb11f86…`）。

尾速证据在
[`../.qa/tail-speed-20261209/remote-gst/`](../.qa/tail-speed-20261209/remote-gst/)、
[`../.qa/tail-speed-20261209/remote-gst-avc-vp8/`](../.qa/tail-speed-20261209/remote-gst-avc-vp8/)、
[`../.qa/tail-speed-20261209/remote-jpeg-ab/`](../.qa/tail-speed-20261209/remote-jpeg-ab/)
与
[`../.qa/tail-speed-20261209/remote-ffmpeg/`](../.qa/tail-speed-20261209/remote-ffmpeg/)。

**GStreamer 读回。** AVC High、JPEG Baseline、VP8 v0、VP9 P0 和 MPEG‑2 Simple
的已完成解码表面可以通过
`vaDeriveImage` 和 `vaMapBuffer2(READ)` 映射原线性 NV12。GstVA 接收端接受平面元数据时，
实板三个工况的 **1050/1050** 帧与参考一致。H.264 Main／Baseline／Constrained Baseline 的只读回读
于 2026-12-07 扩展并验证：`avc-main-1080p30` 与 `avc-baseline-720p30` 各 READ 60/60、
可见像素 60/60 与软件参考一致。UHD Main8 的已完成表面也支持同对象只读映射，
GStreamer 原管线已完整消费同源 UHD60 的 120 帧。
[Main8 实板记录](OMX-DECODE-TARGETS.md#main8-普通包的只读映射与尾速)
Main10 I/P 和 VP9 P2 的高 8 位以同一方式只读派生，
VAImage 在低两位尾区起点结束。GstVA 1.26.2 需要输出格式选择补丁，复测入口见
[OMX 与 GStreamer VA-API 对比](OMX-DECODE-TARGETS.md)。
2026-12-09 起 VP9 P0／MPEG‑2 Simple 也进入同一只读派生准入；离线门禁通过，
板端 FFmpeg 初始化探测已见 derive 成功，但其通用 `hwmap` direct 路径返回
`ENOSYS`，当前标准客户端不能执行逐帧 derive 读回。MPEG-2 Simple 的
`vaGetImage` 路径已在板上复验 1/1 帧、PTS 一致，Y/UV 最大绝对差均 1。

经 `vaCreateSurfaces` 导入的单对象线性 NV12 PRIME2 表面现可对原
DMA-BUF 建立同步 `vaDeriveImage` lease。`vaMapBuffer2` 的 READ、
WRITE 和 READ|WRITE 都使用 descriptor 中的实际 pitch/UV offset，
unmap 完成 DMA END 后才重新允许 VE 读取。释放 image 不会分配、
替换或关闭导入 backing。
import 校验要求原对象为 `O_RDWR`，因此同一表面可按
`READ_ONLY`／`WRITE_ONLY`／`READ_WRITE` 导回原对象的独立 fd，
composed 与 separate-layer descriptor 均保持原布局。64×32、
pitch 128、UV offset 4096 的 C ABI 门逐字节核对完整 8192 B 对象，
并写入可见 Y 首字节和末尾 padding，由外部 fd 读回后恢复原值。
`vaCreateImage`／`vaGetImage` 另从 imported source 逐行读回可见 Y/UV。
`vaPutImage` 也可把 `vaCreateImage` 的小矩形直接写到 imported
destination，保留请求范围外像素和 padding。
旧式 `vaLockSurface`／`vaUnlockSurface` 对 imported surface 返回同一
linear NV12 映射，实际 pitch/UV offset 与 descriptor 一致，unlock 后
恢复正常 surface 所有权。
external surface copy 对 active VideoProc source 或 target 返回 `BUSY`，
避免与 G2D 并发读写同一对象。VPP 自身的 identity copy 走受控内部路径。
imported source→destination 的 identity 与 G2D 180° rotation 均已通过，
覆盖 Y/UV 坐标和 padding。
`vaQueryImageFormats` 和 `vaQueryDisplayAttributes` 的计数按 libva 2.22
头文件作为纯输出。调用方按 `vaMaxNumImageFormats()` 和
`vaMaxNumDisplayAttributes()` 提供数组。surface attributes 的计数是
输入输出参数，容量不足时返回所需数量，不写目标数组。
subpicture／VPP filter 的零项查询要求有效 display／context；非空 VPP
filter 列表缺少数组时返回 `INVALID_PARAMETER`。
`vaQueryVideoProcPipelineCaps` 保留 stock FFmpeg 兼容路径：调用方传入
未初始化结构时，驱动先清空整个结构，再给出驱动持有的色彩标准与 NV12
列表。VA 头文件把这些字段描述为调用方数组，严格实现会破坏未修改的
FFmpeg。
真 10-bit import 和需要所有权转换的 surface 仍明确拒绝，不做复制兜底。
实板证据在
[`../.qa/imported-derive-20261211/`](../.qa/imported-derive-20261211/)
与
[`../.qa/query-semantics-20261211-v42/`](../.qa/query-semantics-20261211-v42/)。

发行版 GstVA 默认按厂商字符串筛选驱动，CedarC 不在其默认白名单中。设置进程私有
`GST_VA_ALL_DRIVERS=1` 后，板上 GStreamer 1.26.2 注册 **9 features**。2026-12-08
用性能包 `8513be08…` 验证 AVC High、MJPEG、VP8 的同源矩阵分别为 **150/150、300/300、600/600**，
自然 EOS、可用源 PTS、可见像素和 VE IRQ 均通过；HEVC Main8 UHD60 另通过 **120/120**。
这取代了历史“GstVA 0 features”的环境结论。Main10／VP9 P2 仍受当前 8-bit RT format
策略限制，标准 CPU 读回由 FFmpeg／`vaGetImage` 验证。

标准 `VAConfigAttribEncJPEG` 现已按 Baseline 3 components、1 scan、2 Huffman tables 和
2 quantization tables 上报；FFmpeg JPEG 60 帧回归仍与长期基线逐字节一致。发行版
`vah264enc`／`vajpegenc` 暂不能完成默认编码：前者请求 SDK 无旋钮的 slice deblocking
alpha/beta offset `2/2`，后者请求 `VAEncPackedHeaderRawData`。两者均在 VE2 提交前失败，
不把 FFmpeg 编码成功外推为 GstVA 编码成功。

硬件解码配置已改为独立属性校验，不再套用编码 rate-control 规则。原版 FFmpeg 的
AVC High、HEVC Main8、HEVC Main10、VP9 P2 播放路径均复验退出 0，VE0 中断分别增加
150／120／120／120。真 10-bit RT format 请求当前会打印一次性 warning，客户端应选择
高 8 位 NV12 的 8-bit VA config。

直接桌面播放的目标命令是 mpv `--hwdec=vaapi --vo=dmabuf-wayland --profile=fast`。
当前物理 KWin Wayland 会话已经接受该路径。AVC 1080p60、HEVC Main8 UHD60 与
HEVC Main10 UHD60 各播放 120 帧，日志均为 `Using hardware decoding (vaapi)` 和
`VO: [dmabuf-wayland] ... vaapi[nv12]`，没有 Wayland 协议 7、没有
`vaapi-copy` 回退，退出码均为 0。VA surface 在 `vaDestroyContext` 后仍保留已完成
画面状态，可继续由 `vaExportSurfaceHandle()` 导出。较早 KWin 会话的
external-only 拆分失败保存在 `.qa/playback-dmabuf-fast-20261208/`，不代表当前会话。
mpv `--hwdec=vaapi-copy --vo=gpu --gpu-context=wayland` 作为次要兼容路径保留，
同样先由 VE0 完成硬件解码。
原版 GstVA Main10 请求真 10-bit RT format 时只打印一次明确 warning，并安全拒绝，
不进入软件解码或 VE。

2026-12-09 当时最终包 `40da7beb…`／驱动 `867f965e…` 的 mpv 100 帧矩阵中，
AVC、HEVC、VP8、VP9 使用默认 codec 白名单，MJPEG 使用进程私有
`--hwdec-codecs=mjpeg`，五项均 rc=0，保持 `hwdec-current=vaapi`、
`VO: [dmabuf-wayland] ... vaapi[nv12]`、decoder drop 0，VE0 按帧增长。
MPEG‑4 Simple Profile 的原始 MP4 默认因客户端以 `coded_width=0`
创建 VA config 而失败。加入进程私有
`--demuxer-lavf-probe-info=yes` 后，1080p 原始 MP4 的实时 300 帧仅
显示侧掉 9 帧，`--untimed` 为 0，两腿 `decoder-frame-drop-count=0`、
`hwdec-current=vaapi`、`dmabuf-wayland vaapi[nv12]`、VE0/VE2 `+300/+0`。
同一压缩码流无转码 remux 为 AVI 或 MKV 后，两者均通过 100 帧
`dmabuf-wayland vaapi[nv12]`，VE0 各 `+102`；1080p MPEG‑4 ASP AVI
也通过 100 帧、VE0 `+103`。同一包的 FFmpeg CLI MP4 300 帧 rc=0。
因此当前边界是 mpv/FFmpeg 对 MP4 中 Simple Profile 的初始化时序，
不是 VA 解码或零拷贝缺失。证据在
`.qa/mpeg4-mpv-samples-20261209/remote/` 与
`.qa/mpeg4-container-probe-20261209/remote/`。
最终包的 100 帧统一矩阵覆盖 AVC、HEVC Main8/Main10、VP8、VP9 P2、
MJPEG、MPEG‑4 Simple MP4 和 MPEG‑4 ASP，八项均为 `rc=0`、
`hwdec-current=vaapi`、`dmabuf-wayland vaapi[nv12]`、
`decoder-frame-drop-count=0`，VE0 各 `+100` 或 VP8 `+200`。证据在
`.qa/standard-mpv-final-matrix-20261209/remote/`。

**HEVC Main10 与原版 GstVA（已知限制，2026-12-07 决定维持）。** 驱动对所有 profile 只上报
`RT_FORMAT = YUV420`，解码配置对其它 RT format 返回
`VA_STATUS_ERROR_UNSUPPORTED_RT_FORMAT` 并打印一次 warning。原版 FFmpeg 会协商到 NV12（8-bit）因此可用；
**原版 GstVA 的 `vah265dec` 对 Main10 请求 10-bit RT format，`vaCreateConfig` 即被拒，
0/120 帧**（`.qa/avc-high-1080p60-remeasure/matrix-4/`）。已决定维持拒绝并记为已知限制：
不接受 10-bit RT format 却交付 8-bit NV12 表面（与客户端格式预期不符）；实现真 10-bit 表面
属新能力，需另行完整验证。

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
见[同片取栈与容量核对](OMX-DECODE-HISTORY.md#hevc-main10-元数据-abi)。

**板端状态。** 历史内核 `6.6.98-16+edid1-aw2511` 下 VE0 和 VE2 均绑定 `sunxi-cedar`，
`/dev/cedar_dev_ve2` 已出现。v57 使用的内核、可用设备、实发码流和严格软解结果
见 [HIL 矩阵](HIL-MATRIX.md)。

**编码输入：** 当前合同见[编码与零拷贝](../AGENTS.md#编码与零拷贝)。
VE2 有 IOMMU 时接受通用单对象线性 NV12 DMA-BUF，自有上传默认使用
system heap；system 分配失败或无 IOMMU 时回退 CMA。对象身份、实际大小、
pitch/offset、writer fence 和输入归还仍逐项核验。未列名 exporter 首次使用
会输出一次运行时 warning，便于定位 producer。

**MPEG‑2 解码的历史边界（2026-12-07）。** 用板上未修改的 FFmpeg 7.1.5
（`-hwaccel vaapi -hwaccel_device /dev/dri/renderD128`，输出转系统内存）在
`LIBVA_CEDARC_MPEG2=1` 下实测 704×576 样片（软件编码，I/P、无 B 帧），**Main 与 Simple
表现一致，均不可用**：

| 样片 | 结果 |
| --- | --- |
| Main / Simple，50 帧（GOP 25） | rc=251、0 帧；`vaEndPicture` → `18 (invalid parameter)` |
| Main / Simple，单 I 帧 | rc=251、0 帧；`vaCreateImage` for surface → `20 (not implemented)`，转系统内存失败 |

历史上曾尝试在 `LIBVA_CEDARC_MPEG2=1` 门控内额外上报 `VAProfileMPEG2Main`（`src/mpeg2.rs` 的转译与
`codec()` 映射本已支持 Main，尺寸沿用已验的 704×576 上限），板测证明该路径对标准客户端不通，
**已回退**（`PROFILES` 仍只含 `MPEG2_SIMPLE`，`CC_CAP_MAX_PROFILES` 回到 13）。
2026-12-10 的 I/P 连续路径改变了 Simple 部分：`MPEG2_SIMPLE` 现默认上报，
但仍只承诺上述逐行、尺寸和语法子集。OMX 对照矩阵的 MPEG‑2 VA 行另有
`vampeg2dec` 未注册的客户端侧缺口。

**H.264 High 10 不开放 VLD 的实测依据（2026-12-07）。** 用 OMX 路径取到真实输出样点并与软件
`>>2` 参考比对：OMX 解出 **59** 个 3840×2176 YV12 缓冲（与历史 59/60 一致），但
`H264CheckNewFrame: first slice of the frame is not 0` 出现 **38 次**，输出 Y 前 64 行
**255 饱和占比 94.7%（第 0 帧）／90.8%（第 30 帧）**，对 `hi8`／`hi8_round`／`low8`／`full255`
四种变换的匹配率均为 **0.000**、平均绝对差约 124–133（≈全量程一半，即与参考无关）；
16-bit 解释与 V/U 平面（YV12 与 NV12 两种顺序）同样 0 匹配。结合原生主路四种配置全部 0 图，
可判定**本 SDK 在本板上对 High10 的解码输出本身无效**——历史「两路像素抽样均失败」由此解释。
因此 High10 的 split‑10／高 8 位布局不再是可推进项，也不存在可据以实现「同对象高 8 位只读
视图」的有效输出；VLD 维持不开放。证据见 `.qa/avc-high10-omx-layout-20261207/` 与
`.qa/avc-high10-packetized-hil.20261207/`。

## H.264 Baseline / Constrained Baseline / Main（标准 EncSlice）

本节保留 2026-12-08 使用合规 `libvenc_codec.so` 的扩展板测证据。
2026-12-10 的 `0.1.0-17` 已把三个 profile 接入标准 `EncSlice`，结构包校验保持启用，
独立验证器改为可选诊断。

| 方向 | 组合 | 当前证据或限制 |
|---|---|---|
| 编码 | H.264 Baseline `EncSlice` | 默认开放 1080p 标准上传形状。实板 1920×1080／30 帧／GOP 30：严格软解 ok、I + 29 P、IDR 帧带 SPS+PPS、其余为纯 slice；`profile_idc=66`、`constraint_set0=1`、CAVLC、`frame_crop_bottom_offset=4`、`max_num_ref_frames=1`。当前 SDK 对数值 profile 66 会附加 Constrained Baseline 约束。 |
| 编码 | H.264 Constrained Baseline `EncSlice` | 同上；`profile_idc=66`、`constraint_set0=1`+`constraint_set1=1`、CAVLC。 |
| 编码 | H.264 Main `EncSlice` | 同上；`profile_idc=77`、`constraint_set1=1`、**CABAC**。 |

**码流合规性依赖板端厂商编码库**：本项目**不做**驱动内 MB 层守卫。实测手写「首 MB Intra_4x4 模式 × 邻块可用性」
规则会**拒绝真实解码器接受的合规码流**，见 [ENCODE-TARGETS](ENCODE-TARGETS.md)。标准路径依赖已验厂商库，
并保留 SPS/PPS/slice 结构校验。板端当前库为
`libvenc_codec.so` SHA `b533fd8428db5c63`
（511,992 B，SONAME `libvenc_codec.so`）；旧库 `9b22f6db1f55b645` 会在首图 MB(0,0) 产出不合规码流
（`left block unavailable for requested intra4x4 mode -1`）。外部客户端仍可注册不了内部验证器，
正式路径只依赖标准结构检查和已验厂商库。

### H.264 Baseline/CB/Main 编码的已验证工况（2026-12-08，板端 `libvenc_codec.so` `b533fd8428db5c63`）

| profile | 尺寸 | 帧数／GOP | 严格软解 | 帧型 | 参数集 |
| --- | --- | --- | --- | --- | --- |
| Baseline | 1920×1080 | 30／30 | ok | I + 29 P | IDR 带 SPS+PPS |
| Constrained Baseline | 1920×1080 | 30／30 | ok | I + 29 P | 同上 |
| Main | 1920×1080 | 30／30 | ok | I + 29 P | 同上 |
| Baseline / CB / Main | 1280×720 | 30／30 | ok | I + 29 P | 同上 |
| Baseline / CB / Main | 1920×1080 | 30／**8** | ok | 4×IDR + P | **每个 IDR 带 SPS+PPS** |
| Baseline / Main | 3840×2160 | — | — | — | `vaCreateContext` = 19 `RESOLUTION_NOT_SUPPORTED`（**不声明 UHD**，边界生效） |

头部逐项核对：`66`+`constraint_set0=1`+CAVLC（Baseline）、`66`+`cs0=1`+`cs1=1`+CAVLC（CB）、
`77`+`constraint_set1=1`+**CABAC**（Main），均 `level_idc=42`、`frame_crop_bottom_offset=4`、`max_num_ref_frames=1`。
