# A733 VA-API 实现与最新板测

`libva-cedarc` 是 A733 的 Rust VA-API 后端。原版 FFmpeg 通过标准 VA-API 调用驱动，驱动使用系统 CedarC 用户态 SDK，通过 VE0 解码、VE2 编码。

现行 HIL 规则只持控制机 `/tmp/opencode/remote-<IP>` 锁。下文历史记录中的“双锁”保留为当时证据。

本次[主树版本间回归测试](HIL-MATRIX.md)使用原版 FFmpeg 比较 v56 与 v57。
下文 VA／OMX 表保留各自的客户端、启动环境和计时窗口。

> 当前性能判断只使用尾速。下文未明确标为尾速的进程墙钟数均保留为历史证据，
> 不用于当前 VA／OMX 比较。

## 当前 VA／OMX 尾速

下表各 codec 使用各自同 boot 的正式包。所需包包括
`4e78daea…`／驱动 `d5832781…`、内核
`6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511`、boot
`e068dcb9…`（VP8）、`c800398e…`（HEVC Main8）、`c73c2a39…`
（AVC 1080p）、`5153d07e…`（AVC zero-search历史）、
`ccc078c3…`（AVC exact UHD最终性能）、`74b507b4…`（最终默认门禁）、`08c5fde8…`
（stock MJPEG）与 `59db682d…`
（Main10 I/P／A1）的同客户端尾速如下。
最新 H.264 8槽正式包为 `1c14d4be…`／DBG `51fd5fb7…`，
驱动 `69cbee1b…`，Build ID `27745f32…`。上一显示归还包为
`af91b44e…`／驱动 `097ea8c0…`，Build ID `74e3f605…`；
上一 exact UHD 映射复用包为 `af1af989…`／
驱动 `8793379f…`，Build ID `a1657eae…`；VP9 P0 UHD 复用包为 `4e4b0feb…`／
驱动 `9f92e50c…`，Build ID `680521da…`。stock `vavp9dec` 尚未建立该
IVF 的解码器，所以下方
没有 VP9 P0 的 VA／OMX 同客户端行，VP9 只报告原版 FFmpeg 绝对尾速。
AVC 正式包在上一 UHD-caps 包上把 H.264 Annex B 零搜索改为有界
`memchr(0x00)`；AVC 1080p 与 UHD 使用同一 boot，其他行保留各自
同 boot 的最终交错结果。
每个 codec 先预热，再用固定最后
窗口计算，初始化和 teardown 不进入分母。

| codec | VA `VAMemory NV12` 中位／最慢 | OMX `DMABuf YV12` 中位／最慢 | VA 差 |
| --- | ---: | ---: | ---: |
| AVC High 1080p60 当前8槽 | 122.055／120.897 fps | 121.999／121.373 fps | +0.046%／-0.392% |
| AVC CB UHD30（300帧） | 52.411／51.141 fps | 43.724／43.419 fps | +19.87%／+17.79% |
| AVC High 4096×2304@30（300帧） | 48.326／46.758 fps | 39.439／39.101 fps | +22.53%／+19.58% |
| HEVC Main8 UHD60 | 69.610／69.481 fps | 56.455／56.288 fps | +23.30%／+23.44% |
| VP8 v0 1080p60（当前正式包） | 118.195／117.484 fps | 112.523／110.884 fps | +5.04%／+5.95% |
| MJPEG 1080p60（当前最终包） | 72.699／72.380 fps | 95.346／95.041 fps | -23.75%／-23.84% |

AVC 1080p 的新显示归还标记逐个匹配 SDK 队列返回的重排 picture，同时保留
selected 回退。短片 baseline `108.228` → candidate `118.135 fps`，
中位／最慢 **+9.15%／+8.83%**；600帧三B长片
`93.214／92.801` → `104.488／104.294 fps`，**+12.10%／+12.39%**。
上一批同boot短片为`119.349／119.242`对OMX`123.393／121.507 fps`，
旧候选长片为`105.737／104.527`对OMX`114.698／113.393 fps`。最终perf中
项目驱动self约2.18%、最大单点0.31%，新增查找没有形成热点。
8槽最终包在boot `fbd3aa60…` 的150帧六对为VA
`122.055／120.897 fps`、OMX`121.999／121.373 fps`，VA中位高
`0.046%`、最慢只低`0.392%`，此前短片的稳定差距消失。
随后把quiescent显示归还证据从verbose审计解耦。600帧三B长片的
4→8槽同boot三轮为 `107.565／106.792` 提高到
`115.249／114.822 fps`，IOVA从`144/144/456`降为`8/8/592`；
11/12/16/32槽仍为`8/8/592`，因此H.264最终默认8槽。
最终与原装OMX同boot三对为VA`114.624／114.566 fps`、
OMX`115.656／110.795 fps`，VA中位只低`0.89%`、最慢轮高`3.40%`。
600帧与4K High B2的默认帧哈希均与软件参考相同。

AVC UHD 的 H.264 profile 中 `Reader::skip_plain` 原占整轮20.22%。
有界`memchr(0x00)`把8对尾速的组中位／最慢提高3.19%／4.40%，
1080p三对为+0.76%／+0.27%；driver self由28.80%降到4.40%。
当前正式包 VP8 VA 为 `118.195／118.227／117.484 fps`，OMX 为
`110.884／126.111／112.523 fps`，VA 中位／最慢领先
**5.04%／5.95%**。旧 OMX `121.637／112.789／121.880 fps`
批次只保留为快慢相位历史。
精确UHD的已归还IOVA映射复用默认启用，最终采用8槽。300帧CB同包A/B中位由
38.712提高到**55.434 fps（143.19%）**，软件与两臂framemd5相同。最终
同客户端VA在CB领先OMX **19.87%／17.79%**，在4096 High I/P领先
**22.53%／19.58%**。证据在
`.qa/avc-uhd-iova-reuse-final-20261209/`、
`.qa/avc-uhd-iova-reuse-ab-20261209/` 与
`.qa/avc-uhd-final-default-gate-20261209/`。

VP9 P0 已覆盖 1920×1080p60 和精确 3840×2160 两档。600 帧 UHD60
映射复用路径的最后 300 帧尾速为 **77.533／77.084 fps**，完整硬软
`framemd5` 相同。620 个 AU 的 IOVA 为
`get=26/free=26/hits=594/free_errors=0`。目标 mpv 的 UHD60 untimed
为零 drop，实时 decoder drop 为 0、显示侧 drop 为 112。剩余显示侧成本
位于 KWin/PVR DMA-BUF 呈现链。证据在
`.qa/vp9-p0-iova-reuse-final-20261209/` 与
`.qa/vp9-p0-iova-reuse-ab-20261209/`。

同源原装 `omxvp9videodec` 在 AFBC=1 下保持全尺寸 3840×2160 YV12，
最后300间隔三轮为`61.457／59.779／59.913 fps`，中位／最慢
**59.913／59.779 fps**。VA 与 OMX 的客户端路径不同，只作绝对尾速参考，
不计算严格同客户端倍速。证据在
`.qa/vp9-p0-omx-reference-20261209/`。

JPEG `memchr` 的尾速 A/B 为 baseline 中位 63.177 fps、候选 73.231 fps，
组中位 +15.91%，逐对提升中位 +10.30%，最慢轮 +6.01%。HEVC Main8 的
原版 FFmpeg 尾速为默认线程中位／最慢 52.562／52.519 fps，
`-threads:v 1` 为 71.541／69.862 fps。证据在
`.qa/tail-speed-20261209/`。

**用户已明确禁止修改 VA 客户端。** GstVA marker/tag/NEON 的进程私有实验
只作热点诊断，不形成可交付补丁。当前正式口径使用完全 stock 客户端：
当前最终包在 boot `caeaf310…` 上 VA `72.699／72.380 fps` 对 OMX
`95.346／95.041 fps`，VA 低 **23.75%／23.84%**。同 boot 旧包/当前包
三对的逐对中位为 **−0.25%**、最慢轮为 **+0.37%**，没有当前包回归。
boot `08c5fde8…` 的同源码历史结果为 VA `89.848／89.278 fps` 对 OMX
`99.897／98.099 fps`，VA 低 **11.89%／9.88%**。诊断预加载曾把差缩到
`6.37%／6.06%`，但不计入实现。

当前 final 包完全 stock 的999 Hz profile 为1554样本、丢失0。
`gst_jpeg_parse` self 占 **55.65%**，项目驱动全部 self 样本仅
**1.63%**，最大驱动单点0.16%，instructions 513.63M 与旧 boot 513.39M
基本相同。主要剩余成本位于禁止修改的客户端 parser 和同步等待。证据在
`.qa/mjpeg-current-final-20261210/`、
`.qa/mjpeg-package-ab-20261210/` 与 `.qa/mjpeg-current-perf-20261210/`。

驱动侧 999 Hz、746样本 profile 的稳定顶层是 libc `memcpy`／`memchr`。
缓存 picture/IQ/Huffman 三类不变 buffer 的逐对中位为 `−0.30%`、最慢轮
`−1.41%`；JPEG slice pin 为约 `−9.3%／−9.3%`；assembler 直写最终 C
缓冲为 `+1.74%／+1.74%`，第三对 `−8.40%`。三项均未保留。

AVC、VP8、MJPEG、HEVC Main8 和 Main10 I/P 的 VA 尾速均超过 60 fps。HEVC Main8
正式11槽包在严格交错三对中最慢 VA 轮为69.095 fps，原装OMX最慢轮为
55.974 fps。FFmpeg 单线程尾速仍为71.541 fps。

AVC 尾速阶段 trace 的相邻输出间隔为 9.415 ms，单 AU 驱动内中位
8.161 ms，其中 SDK `DecodeVideoStream` 为 **7.579 ms**，FBM 映射
0.024 ms、SBM 入队 0.410 ms、取图归还 0.018 ms。每帧固定一次
`NO_BITSTREAM`，随后 25 µs `nanosleep` 实测 0.131 ms，第二次解码调用
阻塞到完成。驱动程序外约 1.25 ms。历史 `sched_yield` 自旋尾速没有收益，
可用上限不足噪声，不重复。证据在
`.qa/tail-speed-20261209/remote-avc-stream-trace/`。

8槽改动前 perf 包 Build ID `1067edff…` 的 VP8 短采样共 349 个样本、
238.174M cycles。顶层驱动样本 27 个，合计 17.681M cycles，占整轮
**7.42%**。最大单点 `vpx::vp8_control` 占整轮 **2.03%**，
`stream_submit_spans` 占 1.16%，`vpx::vp8_frame_from_va` 占 0.94%，
`render_picture` 占 0.84%。其余提交、取图和归还路径分散，当前证据不支持
直接重写某个局部解析函数。该短采样只用于 CPU 归因，不替代尾速 A/B。
最新 H.264 8槽正式包 Build ID 为 `27745f32…`；上一显示归还包为
`74e3f605…`；exact UHD 映射复用包为
`a1657eae…`；VP9 P0 UHD
映射复用包 Build ID 为 `680521da…`。
VP8 的 600 帧阶段 trace 中，单 AU 中位 7.230 ms，其中 SDK
`DecodeVideoStream` 为 **6.567 ms**，FBM 映射 0.028 ms、SBM 入队
0.457 ms、取图归还 0.022 ms，空读和显式休眠均为 0。现有
`LIBVA_CEDARC_DEC_FINE_POLL=1` 三对没有收益。VP8 自身尾速超过 60 fps。
最终8槽相对旧4槽的中位／最慢提升为 **9.41%／9.77%**，GStreamer IOVA
由 `204/204/396` 降为 `7/7/593`。4、8、12、16、20、24槽诊断显示8槽后
不再增长。最后 Render 到 End 只有 0.026 ms，End 返回到下一次 Begin 为
1.814 ms。证据在
`.qa/tail-speed-20261209/remote-vp8-perf/`、
`.qa/tail-speed-20261209/remote-vp8-pacing/` 与
`.qa/tail-speed-20261209/remote-vp8-stream-trace/`、
`.qa/tail-speed-20261209/remote-vp8-idle4-vs8/` 与
`.qa/tail-speed-20261209/remote-vp8-final-va-omx/`。

MJPEG 的 300 帧阶段 trace 中，单 AU 中位 8.748 ms，其中 SDK
`DecodeVideoStream` 为 **8.156 ms**，映射 0.029 ms、入队 0.504 ms、
取图归还 0.025 ms，空读和显式休眠均为 0。相邻输出间隔中位 14.206 ms，
扣除驱动内阶段后约 **5.46 ms** 位于公共 VA 调用之外，主要是 GstVA JPEG
parser 与管线侧。公共 timeline 中最后 Render 到 End 为 0.035 ms，
End 返回到下一次 Begin 为 4.572 ms。`LIBVA_CEDARC_DEC_FINE_POLL=1`
累计九对尾速 A/B 为
组中位 **+0.50%**、逐对中位 **+0.45%**、7/9 为正，收益不足，继续默认
关闭。证据在 `.qa/tail-speed-20261209/remote-mjpeg-stream-trace/`、
`.qa/tail-speed-20261209/remote-mjpeg-fine-poll-ab6/` 与
`.qa/mjpeg-decode-pacing-20261209/remote/`。

HEVC Main8 的 120 AU 阶段 trace 中，尾窗输出间隔中位 18.512 ms。
SDK `DecodeVideoStream` 中位 **11.414 ms**、SBM 入队 0.451 ms。映射和
`reap` 呈双峰，60 帧中 33 帧新映射，映射中位 **4.409 ms**、均值
2.386 ms，命中帧约 0.02 ms；`reap` 中位 **2.310 ms**、均值 1.716 ms。
整轮 `MAIN8_IOVA get=69/free=69/hits=51/free_errors=0`。FBM 池有
11 个表面。4、6、8、9、10、11槽三轮尾速中位依次为
`54.105／61.662／70.740／69.852／69.543／69.656 fps`。GStreamer
native-memory 在8槽已经达到 `get/free/hit=9/9/591`，继续增加到11只余噪声。
FFmpeg hwdownload 仍从11槽获益，所以正式默认保留完整11表面池。

正式11槽默认包对旧4槽包的三对600帧为
`54.091／54.201／53.916` 对 `70.341／69.481／69.580 fps`。
正式包与同boot原装OMX交错三对的 VA 中位／最慢为
**69.610／69.481 fps**，OMX 为 **56.455／56.288 fps**，VA 领先
**23.30%／23.44%**。120帧和600帧旧4槽/11槽
`framehash` 分别完全相同 `f9b96ffe…`、`61982ad3…`，PTS一致，
零释放错误。目标 mpv 路径以
`--profile=fast --hwdec=vaapi --vo=dmabuf-wayland --untimed --frames=120`
跑通，rc=0，保持 `hwdec-current=vaapi`、`current-vo=dmabuf-wayland`、
`VO: ... vaapi[nv12]`，decoder/frame drop 均为0。证据在
`.qa/tail-speed-20261209/remote-hevc-stream-trace/`、
`.qa/tail-speed-20261209/remote-main8-idle11-ab/` 与
`.qa/tail-speed-20261209/remote-main8-idle11-pixels/`、
`.qa/tail-speed-20261209/remote-main8-idle11-pixels600/`，
`.qa/tail-speed-20261209/remote-main8-slot-curve/`、
`.qa/tail-speed-20261209/remote-main8-default4-vs11/`、
`.qa/tail-speed-20261209/remote-main8-default4-vs11-pixels/`、
`.qa/tail-speed-20261209/remote-main8-slot11-final-mpv/` 与
`.qa/tail-speed-20261209/remote-main8-final-va-omx/`。

HEVC Main10 I/P 的普通构建空闲映射上限从4提高到11。上一正式包
`65e0f51d…`／驱动 `398fd5c0…` 对基线 `96d164fa…`／驱动 `5c2ffced…`
在同一 boot `59db682d…`、同一95.448／98.815 Mbps UHD60 I/P上交错三对。
最后一帧前60个输出间隔的尾速为：

| 臂 | 三轮 fps | 中位／最慢 |
| --- | --- | ---: |
| 4槽基线 | `48.632／47.071／48.095` | **48.095／47.071** |
| 11槽最终包 | `67.410／64.348／63.374` | **64.348／63.374** |

中位提升 **33.79%**，最慢提升 **34.64%**。每轮 IOVA 从
`80/80/40` 降为 `11/11/109`，均零释放错误；独立读回
120/120 高8位 NV12 与参考逐帧相同、PTS `1/60`、自然 EOF。
目标 mpv 120帧也保持 `dmabuf-wayland vaapi[nv12]`，
decoder/frame drop 均为0，VE0/VE2 `+120/+0`。重排 Main10 A1
继续保留4槽。证据在 `.qa/main10-idle11-final-20261209/`、首轮宽范围候选在
`.qa/main10-idle11-normal-ab-20261209/`。

2026-12-10 的同族 Jellyfin UHD60 40M 文件补出了更严格的600帧结果：
BT.709 10bit Main10 的 FFmpeg 尾速为 **57.996／57.578 fps**，同参数
8bit Main 为 **69.348／69.345 fps**，HDR10 Main10 为
**58.023／58.001 fps**。mpv 实时显示侧 drop 分别为 474／228／483，
decoder drop 均为0；`--untimed` 三路 frame/decoder drop 均为0。
旧策略的 10bit perf IOVA 为 `100/100/501`，smooth=2/3 不扩大有效池，
尾速中位／最慢只提高 **0.17%／0.64%**，该候选已撤回。
quiescent old-GOP reset 归还修复把同源600帧 IOVA 降为 `3/3/598`，
同 boot 三对尾速中位／最慢由 **58.325／57.465** 提高到
**63.016／62.889 fps（+8.04%／+9.44%）**，600帧 framemd5 一致。
因此 Main10 旧实现约有3%
源帧率缺口，但同源原装OMX AFBC的10bit/HDR10只有
`58.180／57.078`和`57.015／56.502 fps`，VA已持平或略快；8bit路径
相对OMX领先约17.9%。实时播放还叠加 dmabuf-wayland 呈现成本。
原装 OMX 的 `display=4/smooth=3`、AFBC10bit 配置中，线性 NV12 合同下只
对齐 FBM `4/3` 会使三对尾速全部变慢，组中位／最慢
**−1.05%／−0.69%**，VA 继续使用 `2/2`。
证据在 `.qa/hevc-jellyfin-sdr-ffmpeg-tail-20261210/`、
`.qa/hevc-hdr10-ffmpeg-tail-20261210/`、
`.qa/hevc-jellyfin-sdr-mpv-20261210/` 与
`.qa/hevc-main10-profile-20261210/`。

## HEVC Main10 参数集缓存与 CPU 6/7 最终吞吐（2026-12-11）

Jellyfin Main10/HDR10 的 A1 重排路径原先每帧重建相同的
VPS/SPS/PPS。`perf` 中 `scaling_matrix`、`has_start_prefix` 和
`parameter_sets` 是主要项目热点，驱动自占用为 Main10 **10.57%**、
HDR10 **8.95%**。`0.1.0-44` 按影响序列化的字段缓存最近一次成功提交
的参数集前缀；每帧仍重新校验 VA 图片、slice、RPS、引用和 VCL，
命中时只更新 VCL 长度。缓存后驱动自占用降为 **5.97%/5.15%**，
120 帧统计为 `hits=120/misses=1`，Main10/HDR10 原始 NV12
framemd5 与 v43 完全相同。

A733 CPU 6/7 最大 2.002 GHz，CPU 0–5 最大 1.794 GHz。同 boot
三对 CPU 6–7 测试中，v43 中位／最慢为 Main10
**67.758/67.576 fps**、HDR10 **68.197/68.107 fps**；v44 候选为
Main10 **68.059/68.058 fps**、HDR10 **68.478/67.742 fps**。
最终包 CPU 6–7 单轮复验为 Main10 **69.451 fps**、HDR10
**67.830 fps**，均超过 `60 × 1.10 = 66 fps`。

最终 stock mpv 命令：

```sh
taskset -c 6-7 mpv --profile=fast --hwdec=vaapi --vo=dmabuf-wayland INPUT
```

600 帧 Main10/HDR10 untimed 均为 decoder/frame drop 0、无
`vaapi-copy`；实时 decoder drop 均为 0，显示侧 drop 为 129/414，
继续归入 KWin/PVR 呈现链。证据在
`.qa/hevc-main10-cache-affinity-ab-20261211/`、
`.qa/hevc-main10-affinity-mpv-20261211/` 与
`.qa/hevc-ps-cache-final-gate-20261211/`。

reset-return 修复前的 H.264 显示归还最终包在 boot `caeaf310…`
复核的同 boot 尾速为：
Main10 VA **57.091／56.877 fps** 对 OMX **57.258／56.962 fps**，
Main VA **69.000／68.880 fps** 对 OMX **58.489／58.318 fps**。VA
相对 OMX 为 **−0.29%／−0.15%** 与 **+17.97%／+18.11%**。mpv
`--untimed` 两路 frame/decoder drop 均为0，首画面到EOF约57.1／63.0
fps；实时交错三轮显示侧 drop 为 Main10 `442／372／348`、Main
`12／10／10`，decoder drop全为0。六腿都保持
`dmabuf-wayland 3840x2160 vaapi[nv12]`。证据在
`.qa/hevc-jellyfin-final-20261210/` 与
`.qa/hevc-jellyfin-realtime-repeat-20261210/`。
2026-12-10 又在同一boot把三条Jellyfin UHD60文件放进一个正式批次。
FFmpeg/OMX各做9个600帧尾窗，mpv做3个untimed和9个实时600帧：

| 文件 | VA中位／最慢 | OMX中位／最慢 | VA差 |
| --- | ---: | ---: | ---: |
| HDR10 Main10 | **57.567／57.223 fps** | **56.747／56.458 fps** | **+1.44%／+1.35%** |
| BT.709 Main10 | **57.252／57.206 fps** | **57.465／57.315 fps** | **−0.37%／−0.19%** |
| BT.709 Main8 | **69.508／69.244 fps** | **58.658／58.504 fps** | **+18.50%／+18.36%** |

实时三轮显示侧drop为HDR10 `488／482／468`、Main10 `479／413／467`、
Main8 `207／245／212`，所有mpv腿decoder drop为0并保持
`dmabuf-wayland 3840x2160 vaapi[nv12]`。三条untimed也无
frame/decoder drop，但首画面到成功结束只有`40.609／49.579／57.061 fps`。
Main8的服务端VA尾速为69.508 fps，说明其零drop播放仍低于60 fps的
损失不在解码块。HDR10 untimed IOVA为`502/502/99`，Main10为
`105/105/496`，呈现侧归还节奏会反过来限制映射复用。目前能确定的边界是
VA表面归还与dmabuf-wayland/KWin/PVR呈现消费，尚不能单独归责VA export
或GPU。板上stock GStreamer没有`vah265dec`，无法补同客户端VAMemory
隔离；`--vo=null`会回退软件解码，已剔除。证据在
`.qa/hevc-jellyfin-threeway-current-20261210/`与
`.qa/hevc-jellyfin-boundary-isolation-current-20261210/`。
历史 Main10 I/P 的100次IOVA重建审计如下。空闲映射上限
11/12/16/32的600帧账本全部为 `100/100/501`，尾速在
`56.8–57.2 fps`。98次拒绝缺少display-return，2次来自失败/丢弃状态，
因此扩容不是有效杠杆。补充HEVC display-slot标记的候选没有产生新证据，
IOVA和600帧framemd5不变，已撤回。`ReturnPicture()`期间回调审计同样为
`display_put_returns=0`，IOVA保持`100/100/501`。后续 quiescent reset
证明从未进入显示队列的参考 picture 可由 reset 后空队列 ledger 安全归还，
当前正式路径因此降为 `3/3/598`。证据在
`.qa/hevc-main10-reset-return-20261210/`。
HEVC Main8 的第二个独立 IDR 忙碌目标延后绑定也由当前正式包复验。
120 帧 `-threads:v 1 -extra_hw_frames 1` 路线为 **69.342 fps**，
VE0/VE2 `+120/+0`，Main8 IOVA `4/4/116`，120/120 可见 NV12
SHA-256 与软件及原装 OMX 参考完全一致。证据在
`.qa/hevc-main8-p1-current-20261210/`。
当前正式包的七码流功能矩阵覆盖 AVC、HEVC Main8、HEVC Main10 I/P、VP8、
MJPEG、VP9 P2 和 MPEG-4，合计 **840/840** 帧参考哈希匹配，最终
`refcnt=0`、两引擎 suspended。证据在
`.qa/current-codec-matrix-final-20261210/`。
八条标准 mpv 零拷贝播放路径也为 `PASS`。AVC、HEVC Main8/Main10、VP8、
VP9 P2、MJPEG、MPEG-4 Simple/ASP 均保持 `hwdec-current=vaapi`、
`current-vo=dmabuf-wayland` 和 `vaapi[nv12]`，decoder drop 全为0。
证据在 `.qa/standard-mpv-final-current-20261210/`。

A1 重排随后用该批次包 `4e78daea…`／驱动 `d5832781…` 对上一包
完成600帧同 boot 三代交错。按最后300帧计时，4槽三轮为
`42.288／40.844／41.234 fps`，11槽为
`53.050／53.070／52.839 fps`；中位／最慢提升
**28.66%／29.37%**，三代配对全为正。IOVA 由 `392/392/208`
降为 `41/41/559`。`hwdownload,format=nv12` 600/600、
PTS/DTS `0…599`、自然 EOF、VE0/VE2 `+600/+0` 和清理均通过。
目标 mpv 120帧的 `--untimed` 两路 drop均为0；实时腿 decoder drop为0、
显示侧 drop为85。两腿保持 `dmabuf-wayland vaapi[nv12]` 且无 copy。
在同一正式包上，新 boot `f669b99e…` 的实时复跑为 decoder drop 0、
显示侧 drop 87，`--untimed` 的 frame/decoder drop 仍均为0。两腿 VE IRQ
分别为 `+124/+0` 与 `+123/+0`，仍无 copy、无协议错误，证据在
`.qa/hevc-reordered-idle11-mpv-f669-20261209/`。
该 boot 的标准 FFmpeg 七码流功能矩阵另取得 **840/840** 帧参考哈希匹配，
覆盖 AVC、HEVC Main8、HEVC Main10 I/P、VP8、MJPEG、VP9 P2 和 MPEG‑4。
七轮 rc=0、VE2 不变，退出后 `refcnt=0`，证据在
`.qa/current-boot-codec-smoke-f669-20261209/`。
`-extra_hw_frames 4/8/16` 各两轮的 IOVA 均为 `41/41/559`，尾速变化
低于2%，没有扩大有效表面池。证据在
`.qa/hevc-reordered-idle11-ab-20261209/`、
`.qa/hevc-reordered-idle11-mpv-20261209/` 与
`.qa/hevc-reordered-pool-probe-20261209/`。

SDK 的 `nDecodeSmoothFrameBufferNum` 是独立于标准 VA 表面池的旋钮。
新 boot `f669b99e…` 上把它从2提高到3后，`FbmCreateBuffer` 从11面增至12面，
额外占用 `15,644,160 B`。120帧双包短测的 `framehash` 完全相同，
VE0/VE2 均为 `+139/+0`，退出后 `refcnt=0`。600帧尾窗三对中，
11面为 `53.705／53.338／53.364 fps`，12面为
`54.549／53.575／55.928 fps`，IOVA 从 `41/41/559` 降为
`32/32/568`。12面的组中位提高 `2.22%`，但逐对中位仅 `1.57%`、
最慢轮仅 `0.45%`，三对为 `+1.57%／+0.45%／+4.80%`，提升主要来自
一轮离群值。源码和正式包继续采用11面。证据在
`.qa/hevc-a1-smooth3-pool-20261209/` 与
`.qa/hevc-a1-smooth3-idle12-ab-20261209/`。

正式包相位诊断的300帧尾窗中，VE等待占70.52%、SDK占73.53%，
IOVA GET/FREE合计1.32%。11槽后映射已不是主瓶颈，剩余主要位于同步VE
等待、End内非SDK工作和End间隙。诊断不计正式性能分，证据在
`.qa/hevc-reordered-idle11-phases-20261209/`。

对板上实际 SDK 的异步接口审核显示，`libvdecoder.so` 与构建环境 SHA
同为 `ec47b638…`，`libvideoengine.so` 同为 `abfea1fa…`。公开入口只有同步
`DecodeVideoStream`，内部 `waitInterrupt` 没有公开的 kick/complete 拆分，
SBM/FBM 计数也不能证明当前 AU 完成。该结论覆盖当前头文件和运行库，
不能外推到未来 SDK。证据在 `.qa/sdk-async-api-audit-20261209/`。

boot `7385b406…` 的 frame-pointer callgraph 在最后300帧取得197个样本、
丢失0。驱动 self 热点为 `has_start_prefix` **7.41%**、
`reordered_mapping` **2.18%**、`parameter_sets` **1.20%**，
其余单点均低于0.5%。libc 内存/分配例程没有暴露新的大块项目专用像素复制，
主要落在项目外、SDK/SBM handoff 和小型参数/AU 构造。
证据在 `.qa/hevc-a1-fp-perf-20261209/`。

映射验证缓存候选将每帧重复的 descriptor size/identity/IOVA 校验改为一次验证，
在重新绑定和 reset 时失效。600/600像素与清理通过，但同boot三轮尾速中位仅
`+0.27%`、最慢 `+0.37%`，逐对为 `+0.27%／-2.20%／+0.74%`。候选已撤回，
证据在 `.qa/hevc-reordered-mapping-verified-ab-20261209/`。

`has_start_prefix` 的128-byte双向量展开同样通过600/600像素，但尾速中位仅
`+0.22%`、最慢 `+0.40%`，逐对为 `+0.40%／+0.22%／-2.23%`，候选已撤回。
证据在 `.qa/hevc-prefix128-ab-20261209/`。

尾窗343个`perf`样本中，`hevc::has_start_prefix` 占6.81%，
MutexGuard析构3.54%，参数集0.64%，slice span校验0.34%；
高占比libc地址对应memcpy/memmove。全切片 `memchr(1)`
替换的三对尾速中位仅 `+0.095%`、逐对中位 `+0.074%`，最慢轮
`+0.134%`。候选功能和600/600像素通过，仍因收益不足撤回，证据在
`.qa/hevc-prefix-memchr-ab-20261209/`。

上一正式包的10秒600帧播放仍出现呈现侧掉帧。实时腿 rc=0、
`decoder-frame-drop-count=0`、`frame-drop-count=485`，VE0/VE2
`+600/+0`，IOVA `66/66/534`；`--untimed` 腿两种 drop 均为0，
IOVA `11/11/589`。两腿均保持 `dmabuf-wayland vaapi[nv12]`。
这确认11槽已消除服务端吞吐不足，实时丢帧留在 KWin/PVR 呈现消费链，
只记录在 `../linux-aw2511/mpv.md`。证据在
`.qa/main10-idle11-final-playback-20261209/remote/`。

## 当前实现

- HEVC Main10 解码开放已验证的 UHD I/P 与 A1 重排子集。驱动根据 VA 图像参数和切片数据组装访问单元（AU），默认按四字节 NAL 长度提交。两条已验路径默认都保留11个已归还映射。驱动在 CedarC 帧缓冲管理器（FBM）的取图回调中绑定 VA 表面。`vaEndPicture` 确认当前 AU 实际解码完成并核对绑定后才返回成功。
- 解码直接写入单个主输出 DMA-BUF。驱动将 Main10 对象中的高 8 位 Y 和交错 UV 作为全尺寸线性 NV12 通过 PRIME2 只读导出，低 2 位保留给参考图。驱动核对实际裁剪、步长和偏移，并在 SDK 和显示侧均归还表面后复用同一对象的 IOVA 映射。
- 编码开放 AVC High 和 JPEG Baseline 的已验子集。外部线性 NV12 DMA-BUF
  经 PRIME2 直接导入，VE2 读取同一个对象。VE2 有 IOMMU 时接受通用单对象
  exporter，自有软件输入默认写入 system DMA-BUF；无 IOMMU 时只接受 CMA
  或其他可证明连续的对象。system 分配失败回退 CMA 并输出一次 warning。

## 最新板测

HEVC Main 8-bit I/P 对照使用 3840×2160p60、95.634 Mbps 平均净荷、99.146 Mbps 一秒峰值的样片。
同一 boot 上，`0.1.0-16` 配原版 FFmpeg 7.1.5 与原装 `omxhevcvideodec` 的 **120/120**
帧可见像素和 PTS 一致。采用默认输入线程及 `-extra_hw_frames 1` 后，VA 和 OMX 各交错三轮，
按实际交付帧数除以进程墙钟，最慢分别为 **49.811 fps** 和 **36.145 fps**。VA 高 **37.81%**，
两路均低于此次 UHD60 测点的目标。[同源像素和吞吐记录](OMX-DECODE-TARGETS.md#hevc-main-8-bit-uhd60-同源对照)

同片随后采用 GStreamer 1.26.2 的同一解复用、解析和 `fpsdisplaysink/filesink` 管线，分别运行
`vah265dec` 和原装 `omxhevcvideodec`。`0.1.0-16~main8-idr2` 的两路可见像素及源 PTS
均通过 120/120。三对交错的中位／最慢吞吐为 VA **50.890／48.728 fps**、OMX
**36.344／36.298 fps**。第二个 IDR 也在原版 FFmpeg 上验证了 AU59 在两侧归还后，
AU61 于同一次解码调用绑定同一 DMA-BUF。[GStreamer 同管线实测](OMX-DECODE-TARGETS.md#gstreamer-main8-同管线的像素与吞吐)

同一 `vah265dec` 管线用 GStreamer C 和 Python 客户端交错复测，两路各 120/120 帧可见像素、
原 PTS 和自然 EOS 一致。进程墙钟吞吐的中位／最慢为 Python **51.078／49.377 fps**、
C **56.643／52.951 fps**。另采一对 VA 审计，启动和收尾合计缩短 249.644 ms。
C 客户端的最慢轮距 60 fps 的两秒预算还差 266.241 ms。
[客户端计时对照](OMX-DECODE-TARGETS.md#main8-的-gstreamer-c-与-python-客户端对照)

同一 GStreamer C 客户端在默认 CPU 0–7 掩码下对照 `vah265dec` 与原装 `omxhevcvideodec`。
两路各通过 120/120 帧可见像素、源 PTS 和自然 EOS。三对交错进程墙钟的中位／最慢吞吐为
VA **54.336／52.746 fps**、OMX **39.245／38.948 fps**，最慢轮分别超出两秒预算
275.041 ms 和 1,081.036 ms。[默认掩码同管线实测](OMX-DECODE-TARGETS.md#main8-默认-cpu-掩码下的-va-与原装-omx-吞吐)

Main8 同管线另测第 60 至第 120 张交付帧的尾速，按三轮最慢值，VA 为 **57.070 fps**，
原装 OMX 为 **70.058 fps**。原装 OMX 的尾速达到 60 fps。
[默认掩码尾速](OMX-DECODE-TARGETS.md#main8-默认-cpu-掩码下的尾速)

两路限定在共同的 CPU 6、7 掩码后，各通过 120/120 帧可见像素、源 PTS 和自然 EOS。
三对的中位／最慢尾速为 VA **66.434／63.889 fps**、原装 OMX **72.363／72.143 fps**，
两路最慢轮均过 60 fps。[共同 CPU 掩码尾速](OMX-DECODE-TARGETS.md#main8-共同-cpu-67-掩码下的尾速)

同掩码补采的尾窗差为 **57.751 ms**，其中常规重试实际等待差 **54.061 ms**。
另一次 VA 回放捕获 27 次 P 帧重试。空读返回且有效发布时，其后续绑定的 DMA-BUF
均已完成上一图的 SDK 和显示侧归还。Main8 提前调用仍需确认 `eos=0` 下的失败回退合同。
`NO_FRAME_BUFFER` 可在取走当前 `FramePic` 后返回，部分 `OK` 分支会释放 SBM 条目或清 DPB。
[尾窗分账](OMX-DECODE-TARGETS.md#main8-共同-cpu-掩码下的-vaomx-尾窗分账) ·
[取帧与归还](OMX-DECODE-TARGETS.md#main8-共同-cpu-掩码下的取帧与-fbm-归还)

一次同片回放配对了 **40 个 P 帧**在有效发布返回和常规解码入口的状态。两个时点的
SBM 游标、FBM 空闲数和 DPB 引用均一致。随后 38 个 P 帧在申请当前缓冲前归还了一张旧图。
匹配 SDK 的稳态 `NO_FRAME_BUFFER` 保留已取出的 `FramePic`，再调用会重读该 AU。
[SDK 状态与失败分支](OMX-DECODE-TARGETS.md#main8-发布返回与常规解码入口的-sdk-状态)

隔离功能试验在稳态 P 帧 AU64 的提前解码中使主 FBM 取槽失败一次。SDK 返回
`NO_FRAME_BUFFER` 时距原截止至少还有 **1.845499 ms**。到期后的首个常规调用以
`eos=0` 从同一 `FramePic` 完成本图，随后才提交 AU65。整片 **120/120** 帧的像素、
源 PTS 和双侧归还通过。
[单次取槽失败试验](OMX-DECODE-TARGETS.md#main8-提前返回-rc4-后的同-au-恢复)

同片另测了两条 `OK (0)` 清理分支。AU64 的 RPS 处理完成后分别注入内部返回值
`0x22`、`0x23`，SDK 都释放了当前 `FramePic`。`0x22` 清空全部三个 DPB 引用，
`0x23` 保留两个。两次公开调用均早于原截止返回，剩余 63 次常规调用全部空读，
均在前 63 帧像素和源 PTS 匹配后报错退出。若 SDK 支持在 `eos=0` 下安全恢复的
`OK` 路径，请提供调用方可识别的条件或接口。[零返回恢复试验](OMX-DECODE-TARGETS.md#main8-提前返回-rc0-后的同-au-恢复)

匹配版 CedarC 的压缩队列、显示队列和 FBM 查询分别提供局部状态。`VideoStreamDataInfoPointer`
返回未读队首的输入元数据。实际检查参考图集的 `HevcConstuctFrameRps` 会改动 DPB 和 FBM，
同片调用成功返回前即归还过旧参考图。性能 A/B 仍缺可按当前 AU 判断就绪且排除清理分支的
前置接口。请提供同版 arm64 SDK 的相关接口、返回约定和最小示例。
[解码前检查](OMX-DECODE-TARGETS.md#main8-匹配-cedarc-的解码前检查)

隔离包 `0.1.0-16~main8-disperror1` 将 Main8 的 `bDispErrorFrame` 设为 1，板上 SDK 实际
读回为 1。完整流的 **120/120** 帧像素、源 PTS 和 FBM 两侧归还通过。匹配 ELF 中的
缺参考 `0x23` 路径独立于此配置。AU64 注入 `0x23` 后仍释放当前帧，剩余 63 次调用
均为空读，已交付的 63 帧像素、源 PTS 和两侧归还通过。
[配置与清理试验](OMX-DECODE-TARGETS.md#main8-bdisperrorframe1-的同片功能与-0x23)

默认 CPU 0–7 下，Main8 只读 DMA-BUF 映射复用包通过原版 FFmpeg 的 **120/120** 帧
像素和源 PTS 验收。原 GStreamer 读回验证了 240 对 READ 同步、111 次跨帧映射复用
及 120 个 AU 的两侧归还。原管线交错三对的最慢尾速为 VA **59.111 fps**、
原装 OMX **68.730 fps**。VA 最慢尾窗比一秒预算多 **15.046 ms**。
[只读映射复用试验](OMX-DECODE-TARGETS.md#main8-默认掩码下的只读-dma-buf-映射复用)

同一 Main8 包按默认掩码交错关闭／开启映射复用，三对的开启尾窗分别短
54.647、90.836、36.254 ms，开启最慢尾速 **59.234 fps**。补采窗口中最接近原测的是
1,015.326 ms 的开启轮。与同一 SDDM 实例的配对关闭轮相比，READ 同步多 **30.642 ms**，
映射少 12.950 ms，60 次 SBM 休眠多 0.545 ms。EndPicture 内和已记录调用区间外的
剩余耗时增量各约 22 ms。[开关与尾窗分账](OMX-DECODE-TARGETS.md#main8-同包开关只读映射与尾窗分账)

同包开启复用，在默认 CPU 0–7 下采集八轮线程调度。最快窗为 64.214 fps（CPU 7→6），
最慢窗为 59.136 fps（CPU 3）。慢窗墙钟多 80.230 ms，在核时间多 81.844 ms、离核时间少
1.614 ms。两轮 READ 同步和扣除 SBM／VE 等待后的 `vaEndPicture` 余段均无离核，两段
在慢窗分别增加 **31.183 ms** 和 **23.222 ms**。
[线程调度分账](OMX-DECODE-TARGETS.md#main8-开启复用后的线程调度分账)

用上述快慢窗的 60 个 AU 复算，慢窗 `vaEndPicture` 在核增量中 **14.576 ms** 在首次
`VideoEngineDecode` 前，其中 `FlushSbmData` 入口前 **10.881 ms**、该调用内 **3.198 ms**。
慢轮实见 FBM 调用合计 0.854 ms。驱动可验证的优化点是移除单片 P 的临时完整 AU 拷贝，
直接把前缀和原 VCL 写入 SBM。现有尾窗 59 个 P AU 对应 **11,216,928 B** 的一次拷贝。
[送包开销分账](OMX-DECODE-TARGETS.md#main8-送入-sbm-前的码流组装开销)

Main8 UHD60 的单片 P 分段提交通过离线入环字节对比和回绕检查，原版 FFmpeg 的
**120/120** 帧可见像素、源 PTS 及自然 EOF 均通过。默认 CPU 0–7 下，原 GStreamer
管线同批三组最慢尾速为 VA 开启 **60.040 fps**、同包关闭 **58.861 fps**、原装 OMX
**69.637 fps**。开启的最慢尾窗距 60 fps 预算线还有 **0.6605 ms**，同批距 OMX 最慢
尾速差 **9.597 fps**。
[分段提交验收](OMX-DECODE-TARGETS.md#main8-单片-p-分段提交到-sbm)

同包六对诊断按同序号 P AU 和实际驻留 CPU 对齐。CPU 7 的 59 个 P AU 中，分段提交把
组装在核时间从 3.226 ms 降到 **2.499 ms**，SBM 拷贝从 1.123 ms 降到 **0.990 ms**。
开启后仍有 59 次重试休眠，121.750 ms 中 **117.221 ms** 位于同一 `FramePic` 发布返回后。
同片主机 VA 捕获中，118 个 P AU 每次都生成相同的 72 B length4 VPS／SPS／PPS，可用于
验证缓存参数集的收益。[同核分账](OMX-DECODE-TARGETS.md#main8-分段提交开关的同核分账)

Main8 的 VPS／SPS／PPS 缓存按影响序列化的参数匹配，逐 AU 校验 slice 并写入当前
VCL 长度。离线入环字节和回绕检查通过，原版 FFmpeg 开启缓存后通过 **120/120**
帧像素、源 PTS 和自然 EOF。在同一 SDDM 实例下，同核对齐 CPU 0 的 59 个 P AU，
开启后的组装在核时间由 7.609 降到 **6.581 ms**，少 **1.028 ms**。六个开启轮各
117 次命中。[参数集缓存对照](OMX-DECODE-TARGETS.md#main8-单片-p-参数集缓存)

同包在默认 CPU 0–7 和同一 SDDM 实例下交错复测，三路各三轮无探针计时的最慢尾速为
VA 缓存开启 **59.707 fps**、同包关闭 **59.441 fps**、原装 OMX **69.458 fps**。
开启的最慢尾窗超一秒预算 **4.902 ms**，距同批原装 OMX 最慢尾速 **9.751 fps**。
[无探针三路复测](OMX-DECODE-TARGETS.md#main8-参数集缓存三路无探针计时)

Main8 原管线的 READ START／END 实见由 `system_heap` 经 IOMMU SG 执行，每次 30 段、
维护完整 **12,533,760 B**。CPU 0 慢尾窗中，60 对同步在核合计 **69.444 ms**，
其中 `arch_sync_dma_for_*` 为 **64.055 ms**。Linux 7.1 已合入 DMA 屏障批处理。
[READ 同步内核分账](OMX-DECODE-TARGETS.md#main8-read-同步的-exporter-缓存维护)

163 启动回移上游补丁的 `dmabatch1` 后，原版 FFmpeg 通过 **120/120** 帧 NV12
像素、源 PTS 和自然 EOF。同次启动、默认 CPU 0–7 下，原 GStreamer 管线交错三对
测得 VA／原装 OMX 最慢尾速 **58.898／62.423 fps**。VA 最慢尾窗超预算 **18.714 ms**。
[候选内核同管线复测](OMX-DECODE-TARGETS.md#main8-在-dmabatch1-上的同管线复测)

在同一内核上，隔离包借用 `vaRenderPicture` 已持有的压缩切片数据。原版 FFmpeg
开关两组各通过 **120/120** 帧像素、源 PTS 和自然 EOF。原管线交错三组的最慢尾速为
VA 开启 **52.519 fps**、同包关闭 **57.916 fps**、原装 OMX **62.782 fps**。
开启组最慢尾窗超预算 **142.442 ms**，候选保留为隔离实验。
[切片数据借用复测](OMX-DECODE-TARGETS.md#main8-切片数据缓冲借用)

同包配对诊断按同序号 AU 和实际驻留 CPU 匹配。CPU 6、7 各 60 个 AU 的
`vaRenderPicture` 在核时间分别少 **2.510／2.291 ms**。本批开启端最慢差为
**60.149 ms**，主要增加在 DMA-BUF READ（**31.978 ms**）、扣除空读、重试休眠和 VE 等待的
`vaEndPicture`（**21.397 ms**）及其它管线区间（**20.477 ms**）。
该对开启端有 **155.770 ms** 在 CPU 0–5，关闭端在 CPU 6、7。原无探针慢轮的阶段归因
仍待同类事件覆盖。[同核分账](OMX-DECODE-TARGETS.md#main8-切片借用的同核分账)

沿用同包和原管线，将 VA 开关两组固定在 CPU 6 做三对诊断。尾窗开减关为
−16.970、−57.553、**+38.079 ms**。第三对 SBM 重试休眠从 5 次增至 25 次，累计多
**42.096 ms**。同窗 READ 在核多 **0.514 ms**，`vaEndPicture` 余段在核少 **2.615 ms**。
[固定 CPU 6 配对诊断](OMX-DECODE-TARGETS.md#main8-固定-cpu-6-的切片借用配对诊断)

第三对逐 AU 对齐 `FlushSbmData`、`addFramePic` 和实际取帧。25 个新增重试中，
相对 flush 返回，首次取帧入口配对中位提前 **55.583 µs**，`addFramePic` 返回中位
推后 **14.333 µs**。关闭端这 25 个 AU 都在首读前被抢占，开启端首读前连续在核。
[发布与首读对齐](OMX-DECODE-TARGETS.md#第三对的-sbm-发布与首读)

18 轮旧记录中的 **2,124** 次 Main8 length4 单末片 P 有效发布均早于原首调位置起
**2 ms**，最晚为 **1.301 ms**。宿主模型把首读放在同 AU 发布后或同一截止，保留
64 次常规调用及当前图同步完成条件。
[有效发布后首读的离线验证](OMX-DECODE-TARGETS.md#main8-有效发布后首读的离线验证)

`firstread1` 隔离包在 163 实见两个 SDK 发布相关符号绑定到同一私有命名空间的唤醒
anchor。118 个 Main8 单末片 P 都在领到通知后的首次常规调用完成。板上原版 FFmpeg
的 **120/120** 帧在同次 `vaEndPicture` 完成，可见 NV12 像素、源 PTS 和自然 EOF 通过。
发布早于登记的两种顺序通过宿主 wrapper 竞态测试。
[同 AU 发布通知的隔离板测](OMX-DECODE-TARGETS.md#main8-同-au-发布通知的隔离板测)

`firstread1` 在同一 `dmabatch1` 启动、同一 SDDM 实例和默认 CPU 0–7 下沿用原
GStreamer 管线，三路各跑三轮无探针计时。最慢尾速为 VA 开启 **58.130 fps**、
同包关闭 **49.250 fps**、原装 OMX **61.008 fps**。开启比关闭快 **8.880 fps**，
最慢尾窗超出 60 fps 预算 **32.171 ms**。
[默认掩码三路计时](OMX-DECODE-TARGETS.md#main8-firstread1-默认掩码无探针三路计时)

同包开启组六轮补采有三轮超一秒。最慢诊断尾窗为 **1,064.985 ms**。相对最快轮，
在核时间增加 **147.695 ms**。DMA-BUF READ、VA Begin 至 End 余段及其余管线
分别增加 **70.351／46.531／39.724 ms**，VE 等待增加 **8.946 ms**。最慢窗
59 个 P 的发布到首读延迟合计为 **5.872–6.951 ms**，均在首次 SDK 调用完成。
[开启组慢尾窗分账](OMX-DECODE-TARGETS.md#main8-firstread1-慢尾窗分账)

复算同批 360 个 AU，最慢轮 VA Begin 至 End 余段在核多 **38.358 ms**。
其中码流组装多 **7.623 ms**，SBM 申请、入环拷贝及提交多 **8.926 ms**，
FBM 调用多 **0.477 ms**。最快与最慢轮同驻 CPU 6 的 19 个同序号 P，
余段合计差 **0.689 ms**。[VA 余段分账](OMX-DECODE-TARGETS.md#main8-va-余段在核分账)

同包定点采集的六轮均交付 120 帧，最慢尾窗为 **1,080.708 ms**。相对最快轮，
End 余段在核多 **11.188 ms**，布局复核、映射回收和提交清理分别占
**1.170／1.999／0.395 ms**。剩余 **7.624 ms** 中，**5.080 ms** 在映射回收返回
至提交清理入口之间，含 SDK 作用域解除和诊断日志写出。同一对尾窗的 DMA-BUF
READ 同步在核多 **74.561 ms**。这些阶段占时来自启用探针和日志的诊断轮。
[EndPicture 定点分账](OMX-DECODE-TARGETS.md#main8-firstread1-endpicture-定点分账)

同一尾窗逐 AU 配对后，READ START 在核多 **38.591 ms**，READ END 在核多
**35.970 ms**。45 个同序号 AU 在快轮驻 CPU 6／7、慢轮驻 CPU 0／2，合计
多 **67.275 ms**，占 READ 在核增量的 **90.23%**。时戳覆盖整个
`DMA_BUF_IOCTL_SYNC` 调用。
[DMA-BUF READ 驻留分账](OMX-DECODE-TARGETS.md#main8-dma-buf-read-驻留分账)

板上 `firstread1` 的六轮默认掩码诊断中，READ 线程尾窗从 A76 迁往 A55 共 18 次。
17 次由 `CedarcSbmThread` 在发布同一个 AU 的 `FramePic` 时用 futex 唤醒，
1 次来自 VE IRQ。18 次都在内核 `try_to_wake_up` 的选核阶段发生。最慢诊断轮
在 A55 执行 READ 的在核时间为 **106.588 ms**。
[唤醒和迁核原始证据](OMX-DECODE-TARGETS.md#main8-默认掩码下的-read-唤醒与迁核)

隔离包在 A76 上为同 AU 的 SBM 发布增加最长 300 µs 的轮询。原版 FFmpeg 通过
**120/120** 帧可见 NV12、源 PTS、自然 EOF 和当前 AU 完成。默认 CPU 0–7 下与原装 OMX
无探针交错三对，最慢尾速为 **59.355／57.925 fps**。VA 两轮达到 60 fps，最慢尾窗
超出预算 **10.871 ms**。
[首读轮询候选的功能和尾速](OMX-DECODE-TARGETS.md#main8-首读-300-µs-轮询候选)

同包开关诊断各跑三轮。开启后尾窗 A76→A55 从 **7 次降至 0 次**，三轮合计 A55
上的 READ 在核时间从 **211.633 ms 降至 0 ms**。六轮逐帧核对 READ START／END
均配对到该帧同一完整 **12,533,760 B** 对象。轮询保留为隔离实验。

轮询开启的历史两轮超预算诊断中，`WAIT_VE_DE` 是最大单项增量，比同批快轮多
**11.192／15.262 ms**，其中解码线程离核多 **11.107／15.411 ms**，READ
START／END 合计多 **1.763／4.132 ms**。原无探针最慢轮的 **10.871 ms** 缺口
由端到端时戳测得。补采的三个无探针对照最慢为 **61.121 fps**。补采诊断快慢轮的
VE 等待差为 **2.222 ms**，READ START／END 合计差为 **13.304 ms**。
[逐 AU 时间分账](OMX-DECODE-TARGETS.md#main8-轮询开启后的尾窗分账)

随后补采了 VE0 中断处理入口、`WAIT_VE_DE`、唤醒及实际切入。轮询开启且默认 CPU 0–7
下，五个超过一秒的诊断轮相比同批快轮，WAIT 进入至 VE0 handler 入口增加
**50.319–71.421 ms**，唤醒至实际切入缩短 **4.747–9.565 ms**。其中尾窗
**1,009.808 ms** 的一轮，中断入口前增加 **71.421 ms**，线程唤醒至切入缩短
**7.597 ms**。该批三个无探针对照最慢为 **56.675 fps**。
[VE0 中断和线程恢复分账](OMX-DECODE-TARGETS.md#main8-ve0-中断与解码线程恢复)

VA 与原装 OMX 用同源 Main8 UHD60、默认 CPU 0–7 交错三对。两路实见同一 HEVC
slice 启动指令。按 AU 61–120 对齐，VA 减 OMX 的启动至 VE0 IRQ 入口差分别为
**+33.127／−14.364／−17.012 ms**。VA 慢轮比同批快轮多 **46.755 ms**，其中
启动至 WAIT 入口多 **0.093 ms**。六轮 WAIT 入口和中断处理内的 PLL／分频回读
均给出 **624 MHz**，与 CCF 一致。
[VE 启动、工作频率和中断对照](OMX-DECODE-TARGETS.md#main8-va-与-omx-的-ve-启动和工作频率)

随后以 GIC 调入 `generic_handle_domain_irq` 的入口作为软件分发测点。VA 与
原装 OMX 交错三对，实见 INTID 81 进入同一 CPU 上的 `cedar_dev` IRQ 479 handler。
每轮 60 个 AU 的分发至 handler 累计 **0.169–0.288 ms**。VA 最慢轮比最快轮的
启动至 handler 多 **1.392 ms**，其中域分发之后的名义增量为 **0.047 ms**，
1 µs 时戳的量化范围为 **−0.073 至 +0.167 ms**。
[GIC 域分发分账](OMX-DECODE-TARGETS.md#main8-gic-域分发至-ve0-中断处理入口)

用同源片、默认 CPU 掩码和原管线采集的六轮 VA 诊断均复现了超过一秒的尾窗。
其中三轮用 SDK 的原映射取得 **360/360** 个 HEVC `0x538` 成功位区间。VE TOP
`0x008` 在 WAIT 内按约 **624 MHz** 增长，成功位置位后的 **331/331** 组独立
读数仍增长。

三轮各 60 个尾窗 AU 的成功位至 `generic_handle_domain_irq` 累计上界分别为
**2.371／3.425／1.615 ms**。带完成位采样的最慢轮比最快轮多 **19.584 ms**，
启动至 GIC 域入口缩短 **10.263 ms**，其余窗内时间增加 **29.847 ms**。
请说明 `0x008` 的复位条件，并提供能锁存 VE 完成或 IRQ 发出时刻的寄存器或 SDK
调试接口，以便在复现早批 **46.755 ms** 中断前增量时进一步定位。
[VE0 完成位与 GIC 域入口](OMX-DECODE-TARGETS.md#main8-ve0-完成位与-gic-域入口)

同源 Main8 UHD60 在默认 CPU 0–7 下，六轮逐 AU 诊断的最快与最慢尾窗为
**898.747／1,038.665 ms**。慢轮增加 **139.918 ms**，其中两次完整 NV12
DMA-BUF READ 同步增加 **63.984 ms**，READ END 至下一次 VE 启动增加
**62.087 ms**。READ 同步的增量中 **63.888 ms** 在核。单独的 GIC 域入口至
WAIT 返回增加 **4.241 ms**，VE 启动至 GIC 域入口缩短 **0.566 ms**。三个
同批无探针对照最慢 **66.724 fps**。
[同轮逐帧交付与时间分账](OMX-DECODE-TARGETS.md#main8-慢尾窗的-gic-至下一次-ve-启动分账)

细分上述慢轮的同 AU 提交路径后，`vaBeginPicture` 至 VE 启动共增加
**31.299 ms**。AU 组包增加 **8.843 ms**，SDK 成功调用入口至硬件触发增加
**8.354 ms**，SBM 提交增加 **6.930 ms**。最慢轮在 AU 76 的 VE WAIT 返回前
从 CPU 6 迁到 CPU 0，后续 44 个 AU 占该段增量的 **98.3%**。

隔离候选把提交前的 HEVC VCL 起始码检查改成 AArch64 分块向量扫描。板上
原版 FFmpeg 验收 **120/120** 张可见 NV12、源 PTS、自然 EOF 和当前 AU
完成。默认 CPU 0–7、同片和原管线无探针交错三对，VA 中位／最慢为
**65.903／61.249 fps**，原装 OMX 为 **62.782／60.168 fps**。
[提交分账与三对复测](OMX-DECODE-TARGETS.md#main8-提交分账与-vcl-扫描候选)

只合入共用 VCL 扫描的普通 arm64 包经原版 FFmpeg 验证 **120/120** 个当前
AU 完成、可见 NV12、源 PTS 和自然 EOF。其单输入线程无下载路径在第二个
IDR 返回 23。原 GStreamer 管线在首轮 VA 收到 120 buffers，`filesink`
写入 **0 B**。该包的只读 `vaDeriveImage` 路径排除了 Main8，有效尾速
配对为 **0/3**。[扫描包复测](OMX-DECODE-TARGETS.md#main8-默认包的-vcl-扫描)

普通包接入 Main8 的同对象只读 NV12 映射后，`filesink` 完整消费 120 帧，
实写 **1,504,051,200 B**。原版 FFmpeg 的当前 AU 完成、逐帧像素、源 PTS
和自然 EOF 通过。原管线新测三对的 VA 中位／最慢尾速为 **51.879／44.629 fps**，
原装 OMX 为 **63.278／62.987 fps**。
[只读映射与三对复测](OMX-DECODE-TARGETS.md#main8-普通包的只读映射与尾速)

同一只读普通包三轮诊断的快慢尾窗相差 **169.016 ms**。完整对象的
DMA-BUF READ START／END 合计增加 **66.069 ms**，为最大已归因项。
READ END 至下一 `vaBeginPicture` 增加 **45.435 ms**，`FlushSbmData`
调用增加 **7.210 ms**，有效发布返回至成功 SDK 调用入口减少 **16.175 ms**。
同批无探针三对的 VA 中位／最慢尾速 **52.794／51.323 fps**，原装 OMX
为 **62.962／62.492 fps**。
[尾窗分账与三对复测](OMX-DECODE-TARGETS.md#main8-普通包尾窗分账)

同一普通包六轮自然调度的快慢尾窗差 **135.295 ms**。READ 墙钟增加
**52.353 ms**，其中 **52.122 ms** 在核。READ END 至下一 Begin 的
墙钟增加 **32.092 ms**，其中 **31.374 ms** 在核。17 个同序号 AU
在单核且无离核时，READ 在 CPU 6／7 和 CPU 0 分别平均 **1.284／3.615 ms**。
间隔内 `munmap` 在核增加 **8.489 ms**，图像销毁返回至下一 Begin 的在核
时间增加 **22.649 ms**。
[READ 调度分账](OMX-DECODE-TARGETS.md#main8-普通包-read-调度分账)

在普通只读包基础上隔离复测 VMA 复用。两臂 120 帧像素和源 PTS 通过，
各有 240 对整对象 READ。开启臂经双侧归还和实际重新绑定复用 **111** 次，
两臂 `mmap64`／`munmap` 各为 **240／129** 次。无探针三对的关闭和开启
中位／最慢尾速分别为 **52.185／52.027** 和 **53.995／49.439 fps**。
[VMA 复用 A/B](OMX-DECODE-TARGETS.md#main8-在普通包上的只读-vma-复用-ab)

同一隔离包的三对调度回包中，开启臂最慢尾窗多 **58.752 ms**，其中
在核多 **55.598 ms**。READ 增加 **40.744 ms**，开启臂在 CPU 0／1／2／5
的 READ 在核时间为 **71.672 ms**。两臂同在 CPU 7 的 16 个同序号 AU，
READ 在核合计减少 **2.004 ms**。尾窗内映射调用从 60／60 减至 2／2，
合计节省 **36.853 ms**。扣除 VMA 调用后，READ END 至下一 Begin 增加
**20.630 ms**，`vaEndPicture` 其余段增加 **18.442 ms**。
[VMA 开关调度分账](OMX-DECODE-TARGETS.md#main8-vma-复用两臂的同-au-调度分账)

两臂从 AU60 起将解码线程固定在同一个 A76 核 CPU 6。三对诊断中，
开启复用的尾窗缩短 **74.214／48.932／68.438 ms**。`mmap64`／`munmap`
由 60／60 次降至 2／2 次，合计缩短 **40.267／36.673／43.432 ms**。
完整 READ 每轮仍为 60 对，READ END 至下一 Begin 的总段缩短
**15.431／8.394／11.126 ms**。
[CPU 6 复用配对](OMX-DECODE-TARGETS.md#main8-固定-cpu-6-的-vma-复用-ab)

同一隔离包和管线仅加载 AU 60 绑核包装器，再交错测三对。开启复用后三对
尾窗分别缩短 **49.636／116.453／31.912 ms**。关闭和开启的中位／最慢尾速
分别为 **55.477／54.124** 和 **58.145／57.697 fps**，分别有 0/3 和 1/3
轮达到 UHD60。六轮均完整消费 120 帧并自然 EOS。
[仅固定 CPU 6 的复用尾速](OMX-DECODE-TARGETS.md#main8-仅固定-cpu-6-的-vma-复用尾速)

固定 CPU 6 的复用开启臂逐 AU 复算显示，慢减快尾窗为 **+17.297 ms**，
其中 `NO_BITSTREAM` 后的实际重试休眠 **+14.680 ms**，VE WAIT **−4.893 ms**。
READ END 至下一 Begin 多 **3.006 ms**，其中图像销毁返回后占 **2.947 ms**。
三轮各 59 个 P 帧的有效发布最慢在 `FlushSbmData` 返回后 **321.834 µs**。
[复用开启臂快慢轮分账](OMX-DECODE-TARGETS.md#main8-固定-cpu-6-的复用开启臂快慢轮分账)

10 秒 Main8 UHD60 样片由原片压缩流无损拼接五遍。完整消费 600 帧，
以第 300 至 600 张交付间隔计尾速。两臂从 AU 300 起将解码线程绑在 CPU 6，
启用 VMA 复用和单末片 P 分段送包。试加首调前 350 µs 休眠后三对尾窗分别
缩短 **463.056／515.272／502.443 ms**。关闭的中位／最慢尾速为
**58.557／58.283 fps**，开启为 **64.587／64.418 fps**，开启三轮均过 60 fps。
原版 FFmpeg 验证开启臂 600/600 帧像素、PTS、自然 EOF、当前 AU 完成和双侧
归还。590 个 P 各实见一次休眠，首次 SDK 均完成当前图。
[十秒首调延时 A/B](OMX-DECODE-TARGETS.md#main8-十秒素材的首调延时-ab)

同一十秒素材和 `filesink` 路径下，候选 VA 与原装 OMX 交错测三对。VA 从
AU 300 起仅将解码线程固定在 CPU 6，原装 OMX 由系统在 CPU 0–7 调度。
三对 VA 尾窗分别短 **106.527／40.293／55.255 ms**。后五秒的中位／最慢
尾速为 VA **64.923／64.555 fps**、原装 OMX **63.796／63.493 fps**。
两路各 3/3 轮达 UHD60，均交付 600 帧、逐帧源 PTS 一致并自然 EOS。
原装 OMX 功能轮通过 600/600 帧可见像素，VA 复用同片原版 FFmpeg 的
600/600 帧功能凭证。
[候选 VA 与原装 OMX 十秒配对](OMX-DECODE-TARGETS.md#main8-候选-va-与原装-omx-的十秒配对)

两路以 CPU 0–7 默认调度用同一片源和管线再交错三对，逐轮核对 600 帧
源 PTS 和自然 EOS。后五秒的中位／最慢尾速为 VA **62.062／60.314 fps**、
原装 OMX **63.344／62.322 fps**，两路各 3/3 达 UHD60。VA 最慢轮比
原装 OMX 最慢轮低 **2.007 fps**。
[默认调度十秒配对](OMX-DECODE-TARGETS.md#main8-默认调度的十秒-va-与-omx-配对)

默认调度三轮追迹中，VA 快慢尾窗相差 **495.302 ms**，在核多
**449.751 ms**。慢轮解码线程的 A55 在核占比从 47.4% 升至 90.1%。
整对象 READ 增加 **200.888 ms**，其中 153 个同序号样本从 A76 移到
A55 且两轮均无离核，合计增加 **188.733 ms**。`vaDestroyImage` 返回
到下一次 Begin 增加 **113.508 ms**。End 内 VE WAIT 增加 **35.597 ms**，
首调前休眠增加 **12.034 ms**，空读后重试休眠减少 **4.161 ms**。
[默认调度快慢轮分账](OMX-DECODE-TARGETS.md#main8-默认调度十秒快慢轮分账)

163 的运行内核配置关闭 `CONFIG_UCLAMP_TASK`。双锁内以 UID 1000
临时线程测试，保持策略和参数的 `sched_setattr` 控制调用返回 0，
附带 `SCHED_FLAG_UTIL_CLAMP_MIN` 请求最小利用率 512 时返回 `errno=95`。
`dmabatch1+uclamp1` 在 163 启动后，普通线程同样请求返回 0，
`sched_getattr` 和 `/proc/thread-self/sched` 均读回 512。两簇 governor
为 `ondemand`。
[uclamp.min 准入](OMX-DECODE-TARGETS.md#main8-uclampmin-准入)

在 `uclamp1` 同一 boot 中为 VA 解码线程从 AU 300 起设置 `uclamp.min=512`。
与 `min=0` 交错三对，A55 在核占比从 **39.797%–81.091%** 降至
**0%–0.089%**，每轮 300 对整对象 READ 的墙钟分别缩短
**320.348／150.910／110.094 ms**。同一十秒素材与原装 OMX 交错计时，
后五秒中位／最慢尾速为 VA **64.994／64.881 fps**、OMX
**64.287／64.039 fps**。两路各 3/3 达 UHD60，VA 最慢轮高 **0.842 fps**。
[uclamp.min 十秒复测](OMX-DECODE-TARGETS.md#main8-uclampmin-的十秒复测)

同片、同包在 163 将 VA 解码线程从 AU 60 起固定在 CPU 2 或 CPU 6，交错三对。
CPU 2 的三对尾窗均更长，墙钟差为 **153.626／207.902／175.416 ms**。READ START
和 END 均复现增量，两项合计在核差为 **72.243／83.737／74.657 ms**。CPU 2／6
的带审计最慢尾速为 **54.030／64.041 fps**，六轮各交付 120 帧。
[CPU 2／6 固定解码线程复测](OMX-DECODE-TARGETS.md#main8-cpu-2-与-cpu-6-固定解码线程复测)

同包、同片和原管线关闭 READ 与调度审计，在 163 固定解码线程再交错三对。
CPU 6 三轮均超过 60 fps，最慢 **67.269 fps**，尾窗 **891.938 ms**。CPU 2 最慢
**55.832 fps**。六轮各交付 120 帧，并核对了 AU 60 和 AU 120 的线程亲和性。
[关闭审计后的固定线程尾速](OMX-DECODE-TARGETS.md#main8-cpu-2-与-cpu-6-关闭审计后的尾速)

逐 AU 细分三对审计回包，最大的非 READ 在核差落在 `vaDestroyImage` 返回至下次
`vaBeginPicture` 入口，为 **40.899／42.168／37.811 ms**。默认掩码诊断快慢轮
在这一段相差 **34.402 ms**。驱动提交标记中 AU 组装的在核增量最大，默认掩码
慢轮多 **8.709 ms**。
[非 READ 逐 AU 分账](OMX-DECODE-TARGETS.md#main8-cpu-2-与-cpu-6-的非-read-分账)

默认掩码的管线定点补采覆盖原 `--tail` 六轮。本批 `vaDestroyImage` 至下一次
`vaBeginPicture` 的慢减快在核差为 **12.498 ms**。其中解码器输入至 VA Begin
多 **5.308 ms**，两次解析链之间多 **3.462 ms**，解析链入口至输出多 **2.712 ms**。
720 次 `writev` 均在各自图像销毁入口前完成。
[默认掩码下的管线定点计时](OMX-DECODE-TARGETS.md#main8-默认掩码下销毁至下一次-va-begin-的定点计时)

用同 SHA 的 GstVA 插件补采默认掩码六轮。`vah265dec` 输入至 `vaBeginPicture`
入口的慢减快在核差为 **15.301 ms**。表面获取、VA 参考帧填充及切片参数组装
分别多 **0.864／0.283／0.273 ms**，切片数据暂存多 **2.741 ms**。对应的取面前
区间多 **7.442 ms**，是本批最大的细分增量。
[vah265dec 提交前定点计时](OMX-DECODE-TARGETS.md#main8-vah265dec-提交前的定点计时)

用同 SHA 的 `libgstcodecs` 和 GstVA 补采六轮。按同序号 AU，取面前在核慢减快
为 **20.285 ms**，其中 NAL 识别多 **13.903 ms**，切片头解析多 **1.032 ms**，
图像和 DPB 准备多 **1.791 ms**。NAL 识别增量主要在首次 Annex B 识别调用。
[libgstcodecs 取面前分段计时](OMX-DECODE-TARGETS.md#main8-libgstcodecs-取面前的分段计时)

AArch64 NAL 起始码扫描候选保留原识别语义。163 的候选 VA 路径 **120/120** 帧
匹配已验 FFmpeg 的可见 NV12 和源 PTS，并自然 EOS。默认掩码下与原装 OMX 交错
三对，无探针最慢尾速为 **55.180／60.987 fps**。候选 VA 的最慢尾窗超过一秒
预算 **87.350 ms**。
[Annex B 起始码扫描候选](OMX-DECODE-TARGETS.md#main8-annex-b-起始码扫描候选)

同一 VA 管线下将原库与 NEON 候选交错三对。NEON 减原库的尾窗差为
**+101.400／+89.906／−32.253 ms**，两组最慢尾速为原库 **64.593 fps**、
NEON **59.597 fps**。
[原版与 NEON 解析库的 VA 配对](OMX-DECODE-TARGETS.md#main8-原版与-neon-解析库的-va-配对)

在 CPU 2 上对原库和 NEON 交错三对，逐 AU 匹配 AU 61–120。NEON 的首次 NAL
识别调用在核分别多 **4.212／6.229／6.688 ms**。同批 READ START／END 在核合计
差为 **−10.204／−0.533／+0.326 ms**。
[CPU 2 上首次 NAL 与 READ 的配对计时](OMX-DECODE-TARGETS.md#main8-cpu-2-上首次-nal-与-read-的配对计时)

恢复发行版解析库后，驱动隔离包将 UHD Main8 单片 P 的 VCL 起始码校验合入 SBM
拷贝，发现非法 VCL 时在提交前返回。板上原版 FFmpeg 核对 **120/120** 帧全尺寸
可见 NV12、源 PTS、自然 EOF 及 `vaEndPicture` 返回前的当前 AU 完成。与原装 OMX
用默认 CPU 0–7 和原 GStreamer 管线交错三对，两路最慢尾速为 **56.241／62.824 fps**。
VA 三轮均低于 60 fps，最慢尾窗超出一秒预算 **66.847 ms**。
[SBM 拷贝校验的功能和尾速](OMX-DECODE-TARGETS.md#main8-sbm-拷贝内的-vcl-校验)

另在同一 VA 管线下，仅切换旧驱动和融合拷贝候选，默认掩码交错三对。候选减
旧版尾窗为 **−30.503／+21.716／+51.163 ms**。旧版／候选中位尾速为
**66.272／62.728 fps**，最慢为 **58.630／60.431 fps**。候选在此批三轮达到
60 fps，在与原装 OMX 的批次三轮低于 60 fps，保留为隔离实验。
[两版 VA 配对记录](OMX-DECODE-TARGETS.md#main8-sbm-拷贝校验的两版-va-配对)

2026-11-30，Cubie A7A 使用 Tina 1.5.5 的 A733 Debian 系统 SDK（arm64，包版本 `1.0.7`）、`libva-cedarc 0.1.0-13` 和板上原版 FFmpeg 7.1.5。

HEVC Main10 I/P 样片为 3840×2160p60，视频净荷平均 95.45 Mbps、1 秒峰值 98.81 Mbps。VA-API 硬解输出 **120/120 帧**全尺寸线性 NV12，逐帧匹配软解高 8 位参考，PTS/DTS 与源一致，自然 EOF。

`wrapped_avframe -f null` 从进程启动计至退出，三轮分别为 **47.600、47.582、48.536 fps**，中位 **47.600 fps**、最慢 **47.582 fps**，低于 60 fps 目标。

同一 I/P 样片的后续板测使用原版 FFmpeg 7.1.5 单输入线程。`0.1.0-14` 和借用压缩切片缓冲的隔离包各通过 120/120 帧高 8 位 NV12 可见像素、PTS 和自然 EOF。三对交错无读回的中位／最慢为基线 **54.194／54.003 fps**、隔离包 **54.729／54.623 fps**，两组最慢轮均低于 60 fps。[统一对比记录](OMX-DECODE-TARGETS.md)

2026-12-02，隔离包 `0.1.0-14~early-reentry2` 在同片、单输入线程和关闭逐帧日志的条件下，仅切换当前 AU 的提前重入。两组各通过 120/120 帧可见 NV12 像素、PTS 和自然 EOF。原版 FFmpeg 三对交错无读回计时的中位／最慢为关闭组 **54.779／54.510 fps**、开启组 **60.832／60.334 fps**，开启组每轮完成 118 次提前重入。[统一对比记录](OMX-DECODE-TARGETS.md)

Main10 I/P 十秒 UHD60 片源的 600/600 帧通过原版 FFmpeg 的当前 AU、
高 8 位像素、PTS、双侧归还和自然 EOF。原装 OMX 的可见像素和 PTS
也通过 600/600。发行版 GstVA 首轮停在协商，续测在 VA 计时进程中加载
已有 NV12 协商补丁版。与原装 OMX 同片交错三对，后五秒尾速中位／最慢为
VA **53.036／51.567 fps**、原装 OMX **62.219／61.895 fps**。
六轮均完整交付 600 帧并自然 EOS，VA 最慢轮落后 **10.328 fps**。
[十秒同片复测](OMX-DECODE-TARGETS.md#main10-ip-十秒同片复测)

同一片源和 VA 管线三轮追迹中，慢轮比快轮多 290.546 ms，线程在
A55 的在核占比由 38.93% 升至 69.67%。整对象 DMA-BUF READ 同步
多 132.259 ms，CPU 映射与解除映射多 88.743 ms，READ END 到
下一次 `vaBeginPicture` 的其余时段多 71.717 ms。VE WAIT 两轮均约
3.89 秒，差 10.626 ms。SDK `rc=5` 后的 2 ms 休眠在慢轮累计少
81.118 ms。[逐 AU 追迹](OMX-DECODE-TARGETS.md#main10-ip-十秒快慢轮追迹)

同片同管线交错三对，从 AU 300 起仅对 VA 解码线程设置
`uclamp.min=512`。后五秒中位／最慢尾速由默认调度的
**50.335／48.788 fps** 提高到 **52.819／52.591 fps**。六轮各交付
600 帧，源 PTS 和自然 EOS 均通过，512 臂三轮均低于 60 fps。
[解码线程 UCLAMP 配对](OMX-DECODE-TARGETS.md#main10-ip-十秒解码线程-uclamp-配对)

用相同十秒片源交错三对追迹，VA 解码线程保持 `uclamp.min=512`，
VA 比原装 OMX 多用 **818–893 ms**。VA 的 `WAIT_VE_DE` 比 OMX 短
46–71 ms，当前 AU 有效发布后仍在重试休眠的时间为 **577–585 ms**。
原装 OMX 三轮均在当前 AU 等待 VE 前完成下一 AU 的 `FlushSbmData`
（每轮 299/299），同时有 **923–1,099 ms** 的 DMA-BUF READ 同步
与 VE 等待重叠。VA 的 READ 和等待串行。按三项的时间并集复算，它们
合计占各对差额的 **61%–74%**。六轮完整交付 600 帧，尾窗源 PTS
和自然 EOS 均通过。
[VA 512 与原装 OMX 追迹](OMX-DECODE-TARGETS.md#main10-ip-十秒-va-512-与原装-omx-追迹)

同一十秒 Main10 I/P 样片用 v2 同 AU 提前唤醒隔离包复测。关闭和开启
两臂各通过原版 FFmpeg 的 600/600 帧像素、源 PTS、当前 AU 完成、
同对象双侧归还及自然 EOF。解码线程 `uclamp.min=512` 的诊断中，
外层 `addFramePic` 返回后的等待由 **558.538 ms** 降至 **18.330 ms**。
尾窗 295/295 个 P 帧在各自原 2 ms 截止前提前重入并完成。
同管线交错三对，后五秒中位／最慢尾速由 **53.089／52.850 fps**
提高到 **59.759／59.740 fps**，最慢轮比五秒预算多 **21.731 ms**。
[十秒同 AU 提前唤醒](OMX-DECODE-TARGETS.md#main10-ip-十秒同-au-提前唤醒)

唤醒开启的 VA 与原装 OMX 在同一十秒样片交错追迹三对，VA 尾窗多用
**200–353 ms**。整对象 DMA-BUF READ 与 VE 等待在 VA 上串行，在
OMX 上重叠 **914–1,039 ms**，占 OMX READ 时间的 **80.9%–82.9%**。
两项去重后的墙钟差为 **165–174 ms**。VA 从上一帧 READ END 返回
到当前 AU `FlushSbmData` 入口累计 **316–325 ms**，其中到
`vaBeginPicture` 为 **245–255 ms**。OMX 每轮的 300 个 Flush
均已在上一帧 READ END 返回前进入，每轮中位领先 **37–51 ms**。
[唤醒与原装 OMX 送包分账](OMX-DECODE-TARGETS.md#main10-ip-十秒唤醒与原装-omx-送包分账)

同片 VA 补采三轮，尾窗 900 次 `filesink` 的 `writev` 返回均早于
对应 READ END，中位领先 **0.651–0.653 ms**。READ END 到下一
`vaBeginPicture` 的区间扣除 `munmap` 和 `vaDestroyImage` 后，
每轮剩 **213–223 ms**。其中 **118–121 ms** 位于下一 AU 进入
解码器 sink pad 后、调用 `vaBeginPicture` 前，**83–93 ms** 位于
相邻两次解码器链调用之间，其余 **11–12 ms** 位于输出链收尾。
[READ END 到 VA Begin 分账](OMX-DECODE-TARGETS.md#main10-ip-十秒-read-end-到-va-begin-分账)

同一片源三轮补采显示，AU 301–600 从解码器入链到
`vaBeginPicture` 每轮累计 **119–125 ms**。其中 HEVC 解析器调用
为 **65–71 ms**，主要是对 Annex B 输入查找 NAL 边界的第一次
`gst_h265_parser_identify_nalu`（**63–68 ms**）。取输出缓冲
为 **0.9–1.0 ms**，`end_picture` 内创建 VA 切片码流缓冲为
**13.7–14.9 ms**。三轮均完整交付 600 帧和自然 EOS。
[VA Begin 前的解码准备分账](OMX-DECODE-TARGETS.md#main10-ip-十秒-va-begin-前的解码准备分账)

同一十秒片源的 Annex B 与四字节 `hvc1` 均按 AU 对齐。两组实际
入口的 600/600 个 VCL 和 VPS、SPS、PPS 与原片一致，两组各通过
600 帧像素、PTS、当前 AU 完成和同对象双侧归还。AU 301–600 的
解析器耗时为 Annex B **56.905 ms**、`hvc1` **67.764 ms**。
三组轮换无追迹尾速的中位／最慢为 Annex B **60.606／59.696 fps**、
`hvc1` **60.041／59.676 fps**、原装 OMX **61.314／59.909 fps**。
三路各有 2/3 轮达到 60 fps。
[Annex B 与 hvc1 同源对照](OMX-DECODE-TARGETS.md#main10-ip-十秒-annex-b-与-hvc1-同源对照)

同源两份进程私有解析库对照中，NEON 优化了 HEVC Annex B 的后继
起始码扫描。ARM64 差分的 57,470 次状态与 NAL 字段一致，板上两组
各通过 600 帧同源 VCL、像素、PTS、当前 AU 和双侧归还。功能轮
附带追迹中，600 次尾窗 NAL 识别累计由 **22.079 ms** 降至
**9.315 ms**。同片三组轮换无追迹计时最慢为优化前 **59.757 fps**、
优化后 **60.154 fps**、原装 OMX **61.257 fps**。优化后的 VA
三轮均达到 60 fps，与同批 OMX 最慢尾速相差 **1.103 fps**。
[Annex B 扫描优化](OMX-DECODE-TARGETS.md#main10-ip-十秒-annex-b-扫描优化)

扫描优化版与原装 OMX 同片交错追迹三对。OMX 的 READ 与 VE 等待
重叠 **847–1,059 ms**，占 READ 耗时的 **78.1%–83.5%**。VA 两项
串行，按墙钟取并集后每对多用 **59–193 ms**。VA 从上一帧 READ END
返回到下一 AU 进入 `FlushSbmData` 累计 **244–291 ms**，OMX
每轮 300/300 个 Flush 已在对应 READ END 返回前进入，三轮中位
领先 **34.516–47.610 ms**。六轮均完整交付 600 帧。
[扫描优化版与 OMX 尾窗分账](OMX-DECODE-TARGETS.md#main10-ip-十秒扫描优化版与-omx-尾窗分账)

同片加入一帧容量的阻塞队列后，VA 的 READ 在独立下游线程执行。
两组各通过 600 帧像素、源 PTS、当前 AU 完成及同对象归还。打开队列
后，300 帧的 READ 同步调用由 **450.513 ms** 增至 **1,077.800 ms**，
与下一 AU 的 VE 等待交集为 **0 ms**。交错无追迹计时的最慢尾速为
队列关闭 **60.248 fps**、开启 **50.057 fps**、原装 OMX **61.094 fps**。
[单帧下游队列 A/B](OMX-DECODE-TARGETS.md#main10-ip-十秒单帧下游队列)

复算队列追迹中 API 入口至 READ ioctl 的间隔。开启组各有 3 次
`vaMapBuffer2` 和 `vaUnmapBuffer` 与下一 AU 的 VE 等待相交，累计
**79.001 ms**，这些 VE 等待由解码线程持有 Map 和 Unmap 所需的
同一把驱动锁。开启后的 ioctl 前间隔累计增加 **353.576 ms**，
其中 `mmap64` 调用增长 **263.427 ms**。
[READ ioctl 前的锁占用](OMX-DECODE-TARGETS.md#read-ioctl-前的锁占用)

隔离诊断包直接记录驱动锁的请求、获取和释放边界。同片两组
各对齐 300 个尾窗 AU。开启组的 `vaUnmapBuffer` 累计等锁
**669.218 ms**，其中 **659.795 ms** 与 `vaEndPicture` 的持锁区间
相交，**616.119 ms** 位于 VE 等待。关闭／开启的 `mmap64` 累计耗时
为 **148.891／340.290 ms**，READ START 与 END ioctl 合计为
**453.606／870.427 ms**。两组均完整交付 600 帧。
[驱动锁请求、获取和释放](OMX-DECODE-TARGETS.md#驱动锁的请求获取和释放)

用只读租约固定已完成的 Main10 DMA-BUF 后，`vaUnmapBuffer` 可在
`vaEndPicture` 持锁时完成 READ END。600 次图像 Unmap 的全局取锁
从 **600 次降到 0 次**。尾窗 READ END 与后续解码 End 的持锁区间
相交 **339.476 ms**，其中 **129.536 ms** 位于 VE 等待。随后
`vaDestroyImage` API 与 End 持锁相交 **3,703.669 ms**。原版 FFmpeg
与两组排队管线各通过 600 帧功能核验。同一单帧队列的 VA 租约
关闭／开启与原装 OMX 的最慢尾速为 **51.311／58.214／61.757 fps**。
[独立只读租约](OMX-DECODE-TARGETS.md#main10-ip-十秒独立只读租约)

单帧队列、只读租约开启时，尾窗 300 次 `vaDestroyImage` 请求到
获取锁累计 **3,945.396 ms**，占该轮交付窗口 **83.81%**。
其中 **3,938.175 ms** 与下一 AU 的 `vaEndPicture` 持锁相交，
**3,887.938 ms** 位于 VE 等待。下一 AU 的 End API 返回后仍在
等锁的区间合计 **0.966 ms**，DestroyImage 返回至下一帧交付的
中位间隔为 **90.5 µs**。
[DestroyImage 等锁与帧交付](OMX-DECODE-TARGETS.md#destroyimage-等锁与帧交付)

隔离构建将已完成 READ END 与 `munmap` 的只读图像销毁移出全局锁。
600 个 READ 租约的 DestroyImage 均绕开全局锁，尾窗
**291/300** 次调用完整落在另一线程的 End 持锁区间。原版 FFmpeg
和两组排队管线各通过 600 帧像素、PTS、当前 AU 完成及双侧归还。
相同单帧队列和只读租约下，独立销毁关闭／开启与原装 OMX 的无
追迹最慢尾速为 **58.335／60.819／60.754 fps**。开启组和 OMX
在同批三轮均达到 60 fps。
[已归还只读图像的独立销毁](OMX-DECODE-TARGETS.md#已归还只读图像的独立销毁)

2026-12-01，同板的一个 Main10 B 隔离实验使用 3840×2160p60 A1 样片（2 I、30 P、88 B，98.401／99.159 Mbps）。原版 FFmpeg 经标准 VA-API 输出 **120/120** 帧线性 NV12，可见高 8 位像素与原装 OMX 逐帧一致，原 PTS 一致并自然 EOF。驱动按 `4/4/0` 合成 DPB minus 1、重排和延迟参数，原 SPS 为 `4/2/4`。SDK 在播放期间取还 116 张显示图、两侧归还 114 个表面，其余 6 个在退出 reset 时收回。

两路交错跑三轮，从进程启动计至退出。原版 FFmpeg `wrapped_avframe -f null` 的中位／最慢为 **37.092／36.895 fps**，原装 OMX `fakesink` 为 **34.839／34.814 fps**。六轮均交付 120 帧并自然结束，两路最慢轮均低于 60 fps。

同一 A1 样片的隔离包 `0.1.0-16~hevc-b2` 使用原 VPS／SPS 的 `4/2/4` 排序值和原 VCL。原版 FFmpeg 标准 VA-API 与同 boot 原装 OMX 各交付 **120/120** 帧，可见高 8 位像素和 PTS 一致，均自然结束。SDK 显示侧取还 118 张图，115 张在运行中完成双侧归还，5 张由退出 reset 收回，其中 2 张未在 SDK 显示侧出队。[统一对比记录](OMX-DECODE-TARGETS.md)

同一 boot 内再次交错跑三对无读回计时。两路均按实际交付的 120 帧除以进程启动至退出的墙钟。`4/2/4` VA-API 的中位／最慢为 **39.776／39.243 fps**，原装 OMX 为 **34.931／34.673 fps**。六轮均自然结束，两路最慢轮均低于 60 fps。[统一对比记录](OMX-DECODE-TARGETS.md)

后续隔离包 `0.1.0-16~hevc-b6` 用四字节 NAL 长度前缀提交同片。在第二个独立 IDR 的正常解码过程中，
SDK 先归还旧参考图，驱动再把同一 DMA-BUF 绑定给该 IDR。上一 GOP 的两张待显示图随后出队。
原版 FFmpeg 默认和单输入线程均匹配 **120/120** 帧可见 NV12 像素和 PTS，并自然 EOF。
三对交错无读回计时的中位／最慢为默认 **44.241／43.519 fps**、单输入线程 **49.365／48.288 fps**。
单线程最慢轮用时 **2,485.099 ms**，超出两秒预算 **485.099 ms**。[统一对比记录](OMX-DECODE-TARGETS.md)

同配置单独采样 120 帧，诊断墙钟 **2,435.564 ms**。120 次 `WAIT_VE_DE` 共 **1,607.434 ms**，
126 次 `NO_BITSTREAM` 后的休眠共 **259.016 ms**。除首 AU 外，每个 AU 均休眠重试一次。
匹配 SDK 的 `libVE` IOVA GET／FREE 共 **142.831 ms**，119 个提交间隙共 **80.742 ms**。
[统一对比记录](OMX-DECODE-TARGETS.md)

同一配置下进一步核对了 **120/120** 个四字节长度前缀 AU 的有效 SBM 发布。该轮 70 次重试
休眠共 **144.034 ms**，其中 **133.391 ms** 位于当前 AU `addFramePic` 成功返回与原 2 ms
截止之间。确认实际可缩短的时间还需验证提前调用对当前图像完成和归还的影响。
[统一对比记录](OMX-DECODE-TARGETS.md)

同片 length4 隔离包 `0.1.0-16~hevc-b8` 进一步验证了同 AU 有效发布后的一次提前重试。
两组各通过 **120/120** 帧可见 NV12 像素、PTS、自然 EOF 和 FBM 归还，开启组核实了
72 次在原 2 ms 截止前进入引擎并完成当前 AU。三对交错无读回的中位／最慢为关闭
**49.136／48.857 fps**、开启 **54.222／54.178 fps**。开启组最慢轮超出两秒预算
**214.929 ms**。[统一对比记录](OMX-DECODE-TARGETS.md)

同包的单核无读回诊断复现了独立 IDR 后首张 P 图请求前一 GOP 的同一 DMA-BUF。
SDK 运行中归还该图像、驱动解绑后交给新图使用，FFmpeg 交付 **120/120** 帧并自然 EOF。
驱动记录 118/118 次 IOVA GET／FREE，完成 2 次映射移交。[统一对比记录](OMX-DECODE-TARGETS.md)

独立采样 b8 提前重试开启组的正式最慢轮命令，硬解交付 120 帧并自然 EOF，
诊断墙钟 **2,178.108 ms**。匹配 SDK 的 `libVE` IOVA GET／FREE 分别占 **57.143 ms**、
**85.385 ms**，119 个相邻 `vaEndPicture` 间隙合计 **81.790 ms**。
[统一对比记录](OMX-DECODE-TARGETS.md)

同片隔离包 `0.1.0-16~hevc-b9` 在 SDK 和显示侧均归还并解绑后复用同一 DMA-BUF 的 IOVA。
两组各通过 **120/120** 帧可见 NV12 像素和 PTS 对照，并自然 EOF。开启组核对了 68 次
空闲映射复用。三对交错无读回计时的 GET／FREE 从每轮 **118/118** 降到 **7/7**，
最慢吞吐由 **53.631 fps** 提高到 **57.244 fps**，开启组最慢轮超出两秒预算 **96.301 ms**。
[统一对比记录](OMX-DECODE-TARGETS.md)

复用开启组的最慢轮命令单独采样，硬解交付 120 帧并自然 EOF。诊断墙钟 **2,083.946 ms**，
启动至首次 `vaEndPicture` 占 **197.786 ms**，VE 等待 **1,623.039 ms**，提交间隙
**84.477 ms**，匹配 `libVE` 的剩余 IOVA GET／FREE 共 **28.895 ms**。
[统一对比记录](OMX-DECODE-TARGETS.md)

沿用该命令做独立的加载器诊断。依赖映射 **39.775 ms**、常规重定位 **108.798 ms**，
`la_preinit` 至首个 `vaEndPicture` **46.175 ms**，其中流探测 **1.657 ms**、
`vaInitialize` **24.334 ms**。本轮启动墙钟 **239.680 ms**，含采样器架设停顿 **19.242 ms**。
硬解交付 120 帧，零解码错误，自然 EOF。[统一对比记录](OMX-DECODE-TARGETS.md)

同工况采样首张图的 FBM 和缓冲分配。首个 `vaEndPicture` 用时 **89.869 ms**，其中
`FbmCreate` 用时 **51.900 ms**，为单主池申请 11 个 `15,644,160 B` 缓冲。DMA-heap
分配 **16.600 ms**，CPU 映射 **3.678 ms**，IOVA GET **5.693 ms**，建池其余耗时
**25.928 ms**。该轮硬解交付 120 帧并自然 EOF。[统一对比记录](OMX-DECODE-TARGETS.md)

同一 A1 码流以 `nDecodeSmoothFrameBufferNum` 为唯一变量验证了 2 和 1。两组分别建池
11 面和 10 面，均通过 120/120 帧可见 NV12 像素、PTS、自然 EOF 和缓冲归还。原版
FFmpeg 三对无读回计时的中位／最慢分别为 **57.513／57.102 fps** 和 **57.717／55.728 fps**。
减少一个缓冲节省 `15,644,160 B` 的建池申请，两组最慢轮均低于 UHD60。
[统一对比记录](OMX-DECODE-TARGETS.md)

用 b10 A3、B3 原命令交错采三对，原 B3 多出的 **66.820 ms** 未在这批相位轮重现。
减少一面的 B 组相对 A 组墙钟差为 **−1.473／−12.674／+12.845 ms**。第三对差值主要
落在 VE 等待 **+13.548 ms**，提交间隙反而少 **1.886 ms**。六轮各交付 120 帧并自然 EOF。
[统一对比记录](OMX-DECODE-TARGETS.md)

十一面方案在三份同源相位记录中各执行 120 次 VE 等待，合计 **1,609.803–1,615.410 ms**。
SDK 返回 `NO_BITSTREAM` 至下次调用合计 **17.567–18.353 ms**，其中约 14 ms 在首图。
相邻 `vaEndPicture` 的间隙合计 **87.735–96.174 ms**。用同片、同包 `0.1.0-16~hevc-b11`
对照原版 FFmpeg 的 CPU 亲和性。两组均有 11 面，各通过 120/120 帧可见 NV12、PTS 和
自然 EOF。一对相位记录中，CPU 6、7 组启动至首 End 少用 **30.539 ms**，VE 等待多用
**9.831 ms**。[逐 AU 分账](OMX-DECODE-TARGETS.md#十一面方案的逐-au-分账)

尾速取原版 FFmpeg 将第 60 张送入 null muxer 至第 120 张送入的墙钟差，按 60 帧计。
CPU 0–7 和 CPU 6、7 两组三轮的最慢尾速为 **70.438** 和 **71.433 fps**。六轮各交付
120 帧，输出 PTS 与原片一致，并自然 EOF。[三轮尾速与原始记录](OMX-DECODE-TARGETS.md#十一面方案的逐-au-分账)

同源 b11 第二 GOP 共 60 图，按原包 PTS 关联显示帧 61–120。
两种亲和性的最慢全进程吞吐为 **57.382／59.242 fps**，尾窗见上。
独立相位轮的第二 GOP VE 等待合计 **799.236／804.902 ms**，各占
从 AU61 End 入口到 AU120 End 返回约 94%。其余 End 内工作和
相邻 End 间隙合计 **48.877／49.604 ms**。功能回包核对该段 55 图
运行中双侧归还、3 图到 reset 才双还。另有 AU118、119 各具备
FFmpeg 导出和像素凭证，由 SDK 在 reset 归还。整片可进一步核算的
软件开销集中在启动与首图阶段，首个 End 前为 **202.333／171.794 ms**。
[b11 同源尾段分账](OMX-DECODE-TARGETS.md#b11-同源尾段的-ve交付与归还)

A1 原压缩包拼接五遍后，十秒片含 600 帧、10 I／150 P／440 B，
净荷平均／一秒峰值 **98.401352／99.334992 Mbps**。b11 VA 与原装
OMX 的功能轮各匹配 600 帧高位像素和源 PTS，并自然结束。
以第 300–600 帧交付间隔计，无追迹 VA 三轮各交付 600 帧，最慢
**59.548 fps**。原装 `omxhevcvideodec` 到 `fakesink sync=false`
四次尝试分别交付 600、598、599、598 帧，唯一完整轮为 **56.313 fps**。
三次缺帧均自然 EOS。598 帧轮缺源 PTS `9.966666666 s` 和
`9.983333333 s`，599 帧轮缺后者。VE0 每轮增加 600 次 IRQ。
[十秒原包交错对照](OMX-DECODE-TARGETS.md#main10-b-a1-十秒原包交错对照)

在相同 b11 和十秒源片上，按原版 FFmpeg 第 300 至第 600 帧的
交付时间裁切追迹。复现轮用时 **5,037.188 ms**，比同批达标轮
多 **54.458 ms**。差额主要落在 End 内其余时间 **+27.600 ms**
和相邻 End 间隙 **+25.927 ms**，VE 等待只多 **0.809 ms**。
End 内差额中 21.227 ms 在已观测的 CedarC 调用之外。第三轮另有
最后一个 End 返回后的约 203 ms 交付停顿。三轮均交付 600 帧，
自然 EOF，每轮 600 次 VE0 等待。
[五秒尾窗分账](OMX-DECODE-TARGETS.md#main10-b-a1-的-b11-五秒尾窗分账)

同片 per-thread PERF 将 End 内 `VideoEngineDecode` 之外和相邻提交
间隙对齐到调度切换。慢轮较快轮在这两段分别多 **99.928／
120.813 ms** 在核时间，离核合计少 **14.733 ms**。End 中的用户态
样本集中在 `memcpy` 和 `memchr`，间隙中捕获到 FFmpeg 的
`ff_h2645_extract_rbsp`。驱动的 HEVC `vaRenderPicture` 分支会再复制
一遍 `vaCreateBuffer` 已持有的压缩切片数据。慢轮第二次 Render
在核 **29.633 ms**，快轮 **21.266 ms**。
[调度与调用分账](OMX-DECODE-TARGETS.md#b11-尾窗的在核时间与-va-提交)

隔离 b11 候选让 `vaRenderPicture` 借用首组已由 `vaCreateBuffer`
持有的压缩切片数据。候选功能轮逐帧匹配 600 帧高位可见像素和
源 PTS，原版 FFmpeg 自然 EOF。CPU 6–7 同批交错六轮，原版与
候选的最慢无追迹尾速分别为 **63.001／63.164 fps**，两组各
3/3 达到 60 fps。
[切片缓冲复验](OMX-DECODE-TARGETS.md#b11-复用-va-切片缓冲)

同片两轮原装配置追迹均有 600 次 SDK 提交、FBM 出队和非空
`FillBufferDone`，下游各交付 599 帧。末帧已在输出 EOS 前从
FBM 出队，非空回调晚于 `EventBufferFlag(EOS, port 1)` **1.032／
0.267 ms**，此时 GStreamer 已结束排空。以私有配置启用插件内建
`signals-premature-eos` 后，末帧 FBD 仍比输出 EOS 晚 **6.537 ms**，
插件等到末帧并交付。功能轮匹配 600 帧高位像素和 PTS，三轮无追迹
也各交付 600 帧，中位／最慢尾速 **55.817／55.125 fps**。请确认
`libOmxVdec` 的输出 EOS 合同，提供在最后一笔非空回调之后才发出
输出 EOS 的版本。
[末帧回调对账](OMX-DECODE-TARGETS.md#main10-b-a1-原装-omx-输出-eos-与末帧回调)

同片功能测试观察到，FFmpeg 给 AU11 选中 AU9 的 DMA-BUF 时，显示侧已归还 AU9，
SDK 仍持有它。AU11 入队后，SDK 归还 AU9，驱动解绑旧图并将同一对象绑定给 AU11。
在前 14 个 AU 间隔 85 ms 供给的功能轮中，同一 DMA-BUF 交接成功，原版 FFmpeg 完成
120/120 帧，全部可见 NV12 像素哈希、PTS 与参考匹配，并自然 EOF。
持续慢速输入到第二个 GOP 时，AU62 选中的 AU58 仍由 SDK 持有，且尚无
显示归还记录，该次提交返回 `VA_STATUS_ERROR_DECODING_ERROR`。两轮的 AU62 均只引用新 GOP 的
IDR（AU61）。成功轮以另一块 DMA-BUF 完成 AU62 后，显示侧才归还 AU58，SDK 在 AU63
入队后归还 AU58。

同一 A1 原片的慢速原装 OMX 轮中，AU58 至 AU62 的 SDK 提交间隔合计 267.153 ms，
VA 轮对应的提交窗口为 267.146 ms。OMX 的 AU62 第一次申请就取得 AU52 已归还的槽 12。
AU58 保留槽 8，显示侧在该次申请后 16.504 ms 归还，SDK 在 66.633 ms 后归还。
OMX 正常交付 120/120 帧并自然 EOS。现用 SDK 中，AU61 完成时 `RequestPicture` 已取空显示
队列，HEVC 单主图的 `HevcOutputFrame` 负责发布显示图。AU61 已解码时，实测 reset
会同时归还 AU58 和新 IDR AU61，后者是 AU62 唯一的参考图。请提供一个适用于 AU61
已解码、同尺寸且 `eos=0` 的接口，使调用方能在 AU62 绑定前取得 AU58 的显示和 SDK 双归还，
并继续以 AU61 为参考。
[SDK 接口核对](OMX-DECODE-TARGETS.md#au62-前能否排空旧-gop)
[逐图记录](OMX-DECODE-TARGETS.md#原装-omx-在-au62-的取面顺序)

隔离候选在独立 IDR AU61 入队前做经核验的 reset。五个旧绑定收到
SDK 归还回调，同一 FBM 池解码持有数 **5→0**、显示计数 **0→0**、
空闲数 **6→11**。AU62 使用归还后的 AU58 backing，L0 仍指向
reset 后解码的 AU61。原 0.25 倍速命令下，原版 FFmpeg 交付 120/120
帧高位像素和源 PTS，自然 EOF。
[IDR 前归还实测](OMX-DECODE-TARGETS.md#a1-在-au61-入队前归还旧-gop)

用原版 FFmpeg 解码同一 A1 原包十秒片，切片复用版和 IDR 前清退版
各匹配 **600/600** 帧可见高 8 位 NV12 和源 PTS，均自然 EOF。
候选在九次独立 IDR 入队前各收到五张旧图的 SDK 归还，
FBM 空闲数均从 6 回到 11。163 在同一次
`6.6.98-17+gpudf1-aw2511` 启动下固定 CPU 6–7，两版交错计时各三轮。
第 300 至 600 帧的最慢无追迹尾速由切片复用版 **61.525 fps**
降至启用 IDR 前清退的 **59.902 fps**。候选的最慢尾窗超出
5 秒预算 **8.172 ms**，仅 2/3 轮达到 60 fps。
[IDR 前清退十秒功能与尾速](OMX-DECODE-TARGETS.md#b11-idr-前清退的十秒功能与尾速)

同一 `idrreset1` 包在 163 的 `6.6.98-18+gpudf2-aw2511` 启动下
交错开关 IDR 前清退。两态各匹配 600 帧高位像素和源 PTS，均自然
EOF。三对诊断中开启态的五秒尾窗增加 **160.661–161.549 ms**，
其中 VE0 IOVA FREE／GET 共增加 **89.351–91.263 ms**，SDK
reset 主体增加 **10.100–10.701 ms**。每个后续 IDR 的 SDK reset
后均释放七个映射，再映射当前图。三轮无追迹的关闭／开启态
中位尾速为 **61.899／59.963 fps**。关闭第 3 轮在第 598 至
599 帧交付间隔出现 **11.471 s** 停顿，计入最慢值。
[同包开关逐 AU 分账](OMX-DECODE-TARGETS.md#main10-b-a1-同包开关-idr-前清退的逐-au-分账)

隔离候选在匹配 CedarC 的 `ResetVideoDecoder` 软件清退后，保留
同一 FBM 池内已完成且双归还的 DMA-BUF 映射。A1 按 0.25 倍速
解码时，四个映射跨独立 IDR 重用。AU55→AU61 在同一 VE fd 上沿用
`0xdf000000`，随后在该 fd 上释放。缺少显示归还的 AU58 先释放
再映射给 AU62，AU62 仍仅引用 AU61。原版 FFmpeg 交付 120/120 帧，
高位像素和源 PTS 一致，自然 EOF。
[reset 后 IOVA 账本](OMX-DECODE-TARGETS.md#main10-b-a1-reset-后保留-iova)

同一 A1 原包十秒片在 163 的同一次 `6.6.98-18+gpudf2-aw2511`
启动下复验。候选 VA 和原装 OMX 的功能轮各交付 **600/600 帧**，
高位像素和源 PTS 匹配并自然结束。CPU 6–7 交错三轮无追迹计时，
VA 每轮交付 600 帧，最慢尾速 **60.618 fps**，每轮 IOVA GET／FREE
为 **34／34**。原装 `omxhevcvideodec` 到不限速 `fakesink` 三轮
均在第 599 帧自然 EOS，均缺源 PTS `9.983333333 s`，没有第 600 帧
交付时戳可计算尾速。每轮 VE0 IRQ 都增加 600。
[十秒 VA 与原装 OMX 对照](OMX-DECODE-TARGETS.md#同启动十秒-va-与原装-omx-对照)

使用同片和同一 VA 候选，对照启用 `signals-premature-eos` 私有配置的 OMX。
163 在同一次 `6.6.98-18+gpudf2-aw2511` 启动下固定 CPU 6–7，
两路功能轮各通过 **600/600 帧**可见像素和源 PTS。三轮交错无追迹
计时每路均完整交付 600 帧。OMX 私有配置中位／最慢尾速为
**57.356／55.844 fps**。VA 中位为 **60.852 fps**，第 2 轮显示帧
598 至 599 之间的 **3.412 秒**交付间隔使最慢尾速降至 **36.241 fps**。
[十秒 VA 与 OMX 私有配置对照](OMX-DECODE-TARGETS.md#同启动十秒-va-与-omx-私有-eos-配置对照)

同一候选及私有 OMX 配置复测，各三轮均完整交付 600 帧。VA 第
3 轮在显示帧 598→599 间再次出现 **2.610 秒**交付间隔。该帧对
分别对应解码顺序的 AU600、AU599。按第 300 至 600 帧交付间隔，
VA／私有 OMX 最慢尾速为 **39.983／56.438 fps**。六轮带探针
均观测到最后一次 End 在第 598 帧交付前结束，598→599 间隔
为 0.183–0.549 ms。保持原阻塞读帧的旁线程采样再交错各六轮，
均完整交付，VA 的相邻帧间隔为 0.407–0.741 ms。秒级间隔位于
最后解码 AU600 已交付后的阶段，具体阻塞点仍待该间隔内的现场样本。
[末两帧 EOF 排空](OMX-DECODE-TARGETS.md#a1-显示末两帧的-eof-排空)

随后执行以 200 ms 为阈值的双进程抓栈诊断。断电前的六轮 VA
从暂存回收后复算，显示帧 598→599 最大间隔为 **62.587 ms**。
新 boot 上 VA 与私有 OMX 重新通过各 600/600 帧像素、PTS 和
自然结束。交错各三轮均交付 600 帧，VA 间隔为 **0.460–0.468 ms**。
随后在同 boot 加入 50 ms 的 EOF、管道和线程快照，保留 200 ms
抓栈。再次交错各三轮均交付 600 帧，VA 间隔为 **0.450–0.496 ms**，
快照和抓栈均未触发。沿用同一启动和 SDDM 会话复用功能证据后，
再跑三对也均交付 600 帧，VA 的该帧间隔为 **0.432–0.565 ms**。
[双进程抓栈记录](OMX-DECODE-TARGETS.md#第-598-帧后的双进程抓栈)

随后用同一单调时钟对齐原版 FFmpeg 的统计管道写入与采集端读返回。
`stack-8` 复现 **9.880334 s** 的显示帧 598→599 间隔，其中
**9.880091 s** 在第 599 帧写入开始前，写返回到读返回为 **233.459 µs**。
停顿内的 demux 线程正写入 ext4 上的 stderr，等待点为 JBD2
`do_get_write_access`。写入长度和最终日志的 demux EOF 前缀吻合。
六轮均完整交付 600 帧，三轮 VA 共 1,800 条统计逐字节对齐。先前
秒级样本及该次 JBD2 等待的触发条件仍待进一步取证。
[写读分账与线程现场](OMX-DECODE-TARGETS.md#统计管道写入与采集端读返回)

同一启动上将原版 FFmpeg 的 stderr 交错写入 ext4 或私有 memfd，
两组各三轮均交付 600 帧、源 PTS 一致并自然 EOF。第 300 至 600 帧
最慢诊断尾速为 **60.488／60.462 fps**，598→599 读间隔为
**0.444–0.478／0.451–0.471 ms**。ext4 组本批未复现秒级停顿，
memfd 对长停顿的效果仍待带故障对照。
[stderr 交错对照](OMX-DECODE-TARGETS.md#ext4-与私有-memfd-的-stderr-对照)

为 demux EOF 日志增加 `fputs` 同钟时戳后再交错三对，六轮仍均
交付 600 帧。ext4／memfd 的 EOF 前缀调用为
**58.167–79.833／23.208–27.792 µs**。两组 EOF 正文都在第 598 帧
读返回前完成，距第 599 帧写入开始约 141–144 ms。最慢诊断尾速
为 **60.331／60.138 fps**。本批无长间隔样本。
[EOF 日志写入对齐](OMX-DECODE-TARGETS.md#demux-eof-日志与第-599-帧对齐)

进一步对两臂施加同样的 24 MiB 私有文件写入负载，五轮完成等量
写入和同步。前两对 ext4／memfd 的最慢诊断尾速为
**62.850／62.594 fps**。第二对 ext4 的 EOF 前缀调用耗时
**19.582 ms**，早于第 598 帧读返回 116.498 ms。六轮均交付
600 帧。最后一轮的负载在第 600 帧交付后有一次 **47.998 s**
的 `fdatasync`，使第三对缺少完整的 memfd 负载凭证。
[等量负载下的写读对照](OMX-DECODE-TARGETS.md#私有-ext4-文件写入负载下的对照)

将等量负载收窄到第 570 帧触发后，每轮写 3 MiB，六轮的写入
窗口均覆盖 demux EOF，六轮也都完整交付 600 帧。ext4 那次
**22.377 ms** 的 EOF 前缀调用与一次负载同步重叠，在第 598 帧
读返回前 116.691 ms 结束。三对的最慢诊断尾速为
ext4 **60.356 fps**、memfd **60.508 fps**。本批无秒级停顿。
[第 570 帧触发的 EOF 附近负载](OMX-DECODE-TARGETS.md#第-570-帧触发的-eof-附近负载)

将轻量窗口改到 demux EOF 前缀调用后 10 ms，再交错三对。六轮
都交付 600 帧，等量负载均覆盖 EOF。ext4 一次前缀调用为
**10.121 ms**，与负载一次同步重叠。阈值后只有 121.047 µs，
该轮未取得有效等待点，前缀返回早于第 599 帧写入 137.270 ms。
ext4／memfd 最慢诊断尾速为 **58.101／58.603 fps**。
[前缀等待点采样](OMX-DECODE-TARGETS.md#eof-前缀-10-ms-等待点采样)

去掉整毫秒等待后，10.121047 ms 的确定性夹具与 18.080073 ms
的真进程夹具均验证两线程采样。板上再交错三对，六轮各交付
600 帧，等量负载均覆盖 EOF。前缀最长仅 **88.083 µs**，
返回至第 599 帧写入为 **139.169–142.509 ms**。ext4／memfd
最慢诊断尾速为 **60.093／60.239 fps**，未取得实板长间隔样本。
[亚毫秒等待与板测](OMX-DECODE-TARGETS.md#eof-前缀-10-ms-等待点采样)

在预计 EOF 前发起单次同步的三对诊断中，六轮都完整交付 600 帧。
前两对的两臂同步都覆盖 EOF，最慢尾速为 **60.447／60.460 fps**。
第三对 ext4 复现 **20.924 s** 的 EOF 前缀写入。现场 demux
写 stderr 和负载的首块 `pwrite64` 均处于 `D`，等待点为 JBD2
`do_get_write_access`。首块写入覆盖整个前缀，实际同步在第 600
帧已交付后才发起。598→599 的 **20.781 s** 几乎全部在第 599
帧写入统计管道前。第三对 memfd 前缀为 **33.208 µs**，同步
覆盖 EOF。全批最慢尾速为 ext4 **11.696 fps**、memfd **60.460 fps**。
[单次同步、双线程等待点与写读对账](OMX-DECODE-TARGETS.md#预计-eof-前的单次私有文件同步)

独立采样负载写入器后，在相同 3 MiB 负载下再交错三对，六轮
均交付 600 帧。第一对的同步分别持续 **1.014／1.176 s**，
均覆盖 EOF，写入器采到 `D / mmc_blk_rw_wait`。两臂最长
`pwrite64` 为 **1.397／1.036 ms**，仍缺约 20 秒级 JBD2
等待的成对样本。全批最慢诊断尾速 **60.312／60.516 fps**。
[写入器独立等待点证据](OMX-DECODE-TARGETS.md#写入器独立采样和等暴露对照)

将 3 MiB 私有写入移到预计 EOF 前后再交错三对，六轮均交付
600 帧。第二对 ext4 有一次 **32.610 ms** 的 `pwrite64` 覆盖
**20.017 ms** 的 EOF 前缀调用，两个线程均采到
`D / do_get_write_access`。前缀返回后 121.341 ms 开始写
第 599 帧。ext4／memfd `pwrite64` 实际覆盖 EOF 分别为 1/3
和 0/3，同等级秒级配对为 0/3。最慢诊断尾速
**60.305／60.461 fps**。
[预计 EOF 前的写入对照](OMX-DECODE-TARGETS.md#将私有写入移到预计-eof-前)

随后用写入器的 `D / do_get_write_access` 采样触发 FFmpeg。
独立功能轮的像素和源 PTS 均为 600/600，并自然结束。六个
候选的全部私有写入均在 1 ms 内返回，两臂触发数各为 0/3。
本批缺少覆盖 EOF 的成对长等待和第 300 至 600 帧的尾速。
[按写入器等待点启动 FFmpeg](OMX-DECODE-TARGETS.md#按写入器等待点启动-ffmpeg)

恢复第 570 帧触发后，六轮各交付 600 帧，源 PTS 和自然 EOF
通过。ext4／memfd 第 300→600 帧最慢诊断尾速为 **35.346／60.036 fps**。
ext4 慢轮的首块写入耗时 3.997 s，覆盖 3.685 s 的 EOF 日志前缀。
demux 与写入器均采到 `D / __lock_buffer`。memfd 三轮最长写入
为 1.106 ms，同等级 JBD2 长等待配对仍为 0/3。
[第 570 帧触发的三对复测](OMX-DECODE-TARGETS.md#第-570-帧触发的三对复测)

同一 A1 原片、CPU 6–7 下，无追迹交错运行 VA 与原装 OMX 各三轮。
VA 三轮各完整交付 600 帧，第 300→600 帧最慢 **60.161 fps**。
原装 OMX 前两轮各交付 599 帧并自然 EOS，均缺末帧源 PTS
`9.983333333 s`。第三轮完整交付，尾速 **56.239 fps**。两路独立
功能轮均通过 600 帧高 8 位像素、源 PTS 和自然结束核验。
[A1 原装配置无追迹复测](OMX-DECODE-TARGETS.md#a1-原装配置无追迹复测)

接入 A1 前，同一原片在标准包 `0.1.0-16` 上交付 **0/600 帧**。实际加载
普通 HEVC anchor 和系统配套九库，前两张 I、P 图的 `vaEndPicture`
成功。第三张为首张 B 图（POC 2），`vaEndPicture` 返回 23，
FFmpeg 退出 251。功能门失败，默认包的三轮尾速跳过。
[默认包的 A1 功能与尾速](OMX-DECODE-TARGETS.md#默认包的-a1-功能与尾速)

接入单片 B 图组包、逐 AU 重排深度检查及 FBM 双侧归还后，
默认包在 A1 十秒原片上完整交付 **600/600 帧**，高 8 位像素
逐帧匹配软件 `>>2`，源 PTS 一致并自然 EOF。原版 FFmpeg
三轮无追迹尾速 **54.043／58.525／56.865 fps**，最慢 54.043 fps，
低于 UHD60 目标。[A1 普通包复测](OMX-DECODE-TARGETS.md#将-a1-单片重排路径接入普通包)

同一 `hwperf1` 启动的诊断将 SDK 首调的空码流返回对齐到 SBM
有效发布。隔离包对重排 P/B 图在入队后、SDK 首调前请求一次
125 µs 休眠。常规重试从 303 次降至 1 次，计入新休眠后的两类
等待合计从 631.296 ms 降至 62.387 ms。候选通过 600 帧高 8 位
像素、源 PTS、只读 PRIME2 和自然 EOF。在同一 SDDM 会话的
无追迹三对中，原包和候选最慢尾速分别为 **54.088／59.578 fps**，
候选 2/3 轮达到 60 fps。
[SBM 时序和同批尾速](OMX-DECODE-TARGETS.md#a1-的-sbm-发布与-sdk-首调)

候选最慢轮超 5 秒预算 35.422 ms，五组 GOP 边界的净超额为
65.498 ms。相同包的补采在对应五个 IDR 上各观察到 5 次旧图
解码侧归还。SBM reset 信号量等待合计 10.941 ms，15 次 IOVA
FREE 合计 21.626 ms。每个边界有两张旧图缺少显示侧归还记录。
[GOP 边界逐 AU 分账](OMX-DECODE-TARGETS.md#a1-gop-边界清退分账)

首组切片借用候选省去一次 VA 提交阶段的压缩数据复制，同片
通过 **600/600 帧**高 8 位像素、源 PTS、只读 PRIME2 和自然 EOF
核验。相对同批 125 µs 包，三对尾窗各少用 1.869、135.121、
48.316 ms。中位尾速为 **59.785 → 61.105 fps**，最慢尾速为
**59.469 → 59.807 fps**。候选 2/3 轮达到 60 fps，最慢轮超出
5 秒预算 16.142 ms。
[首组切片借用对照](OMX-DECODE-TARGETS.md#a1-首组切片缓冲借用对照)

在 `hwperf2` 上用同一切片借用包和原片补采，第 420→421 帧
间隔为 37.158 ms，其中 27.118 ms 与后续 AU422–424 的 VE
等待重合。AU421 的 1.957 ms IOVA FREE 已在第 418→419 帧
期间完成。此次诊断最长间隔为第 358→359 帧的 48.685 ms，
包含 AU361 的 20.076 ms SBM reset 等待。
[第 421 帧逐段分账](OMX-DECODE-TARGETS.md#a1-第-421-帧的同钟交付时序)

在同一 `hwperf2` boot、SDDM 会话、CPU 6–7 和私有 tmpfs 暂存
工况下，切片借用包再次通过 600/600 帧功能门。与原装 OMX
交错无追迹各三轮，VA 各交付 600 帧，尾速 **59.955／60.749／
61.458 fps**。最慢轮离 5 秒预算差 3.729 ms。原装 OMX 第 2 轮
交付 600 帧，尾速 **57.567 fps**。第 1、3 轮各交付 599 帧，
缺源 PTS `9.983333333 s` 的末帧。六轮均自然结束。
[原装 OMX 同批三轮对照](OMX-DECODE-TARGETS.md#a1-首组切片借用包与原装-omx-三轮对照)

同一片和 tmpfs 工况补采 SBM 工作线程后，AU361 的 reset 回执
等待为 3.619 ms。其中 3.596 ms 与工作线程未结束的输入等待
重合，取到消息后约 11 µs 发出完成通知。九个热 IDR 都在输入
等待返回后才取到 reset 消息。
[reset 请求、取队和回执时戳](OMX-DECODE-TARGETS.md#a1-sbm-reset-的请求与回执)

独立单片 IDR 分段提交候选省去整 AU 临时复制。九个热 IDR
的入队准备中位从 1.023 ms 缩至 0.897 ms，回执等待中位为
2.015→2.260 ms。候选再次通过 **600/600 帧**功能门。同批
私有 tmpfs 中两包各三轮完整交付并达到 60 fps，切片借用
基线与 IDR 分段候选的最慢尾速为 **60.401／60.102 fps**。
[IDR 分段提交同批对照](OMX-DECODE-TARGETS.md#a1-idr-分段提交候选)

首组切片借用和重排 P/B 入队后首调前的 125 µs 等待已接入
默认构建。重建的普通 arm64 包用原版 FFmpeg 在 `hwperf2`、
私有 tmpfs 工况复核 A1 十秒原片，**600/600 帧**高 8 位像素、
源 PTS、只读 PRIME2 和自然 EOF 通过。三轮无追迹各交付 600
帧，尾速 **60.690／60.282／60.883 fps**，三轮均达到 60 fps。
[重新构建的默认包板验](OMX-DECODE-TARGETS.md#a1-默认包启用切片借用与首调等待)

原装 OMX 同片 tmpfs 三轮追迹分别交付 **600／599／600 帧**。
缺帧轮的第 600 张显示图为 AU598，源 PTS `9.983333333 s`。
该 AU 成功提交并在输出 EOS 前从 FBM 出队，非空 `FillBufferDone`
晚于端口 1 EOS **2.831 ms**、晚于 GStreamer 完成排空
**2.661 ms**。其余两轮在输出 EOS 前收到末帧回调并完整交付。
[原装 OMX 同片 tmpfs 末帧复测](OMX-DECODE-TARGETS.md#原装-omx-同片-tmpfs-末帧复测)

原版 FFmpeg 7.1.5 在导出 AU58 后将 surface `0x1e` 归还给自己的 VA 表面池。
**42.231 ms** 后解码线程从同一池取回同一条目，又过 **0.154 ms** 将其作为 AU62 的目标传给
`vaBeginPicture`。本轮 60 次 `vaSyncSurface` 均对应只读输出导出，`vaQuerySurfaceStatus`
调用为 0 次。AU62 此时仍需原先那块由 SDK 持有、尚无显示归还记录的 DMA-BUF，返回 BUSY 也会使
该版 FFmpeg 以 I/O 错误结束本次提交。[原版 FFmpeg 选面对照](OMX-DECODE-TARGETS.md#ffmpeg-在-au62-前如何选面)

MPEG‑4 ASP 1080p60 的同源 300 帧像素已通过 VA 与原装 OMX 对照。原无读回三轮最慢为
VA 100.388 fps、OMX 112.552 fps。复用相同命令做三对带时间戳的诊断，两侧最慢轮的
300 次 VE 等待分别为 2,089.206 和 2,090.264 ms。VA 相邻帧解码调用之间累计用时
697.166 ms，OMX 为 154.611 ms。该段 VA 的 IOVA GET/FREE 合计占 197.371 ms。
[同工况逐段计时](OMX-DECODE-TARGETS.md#mpeg-4-asp-1080p60-的解码等待和提交间隔)

`0.1.0-16~asp-iova1` 隔离包在真实绑定的 DMA-BUF 完成解码、SDK 和显示侧均归还并解绑后
复用 IOVA。首轮像素验收的 300 帧与同片原装 OMX 全部匹配。同包无读回三轮中，开启组
每轮命中 105–107 次，最慢吞吐由 100.818 提升至 103.126 fps（+2.29%），同批原装
OMX 最慢为 111.913 fps。[逐帧租约与三轮对照](OMX-DECODE-TARGETS.md#mpeg-4-asp-1080p60-的-iova-租约)

后续 `0.1.0-16~asp-iova2` 用历史绑定间隔调整四槽保留顺序。功能轮 300/300 帧匹配，
54 次命中和 246 次释放逐笔通过核验。同包三轮中，原槽位顺序和预测策略的 GET/FREE
累计分别各为 580 次和 513 次，最慢吞吐分别为 103.847 和 103.371 fps，同批 OMX 为
111.065 fps。[预测策略实测](OMX-DECODE-TARGETS.md#mpeg-4-asp-绑定间隔预测实板对照)

在同一预测策略下，原版 FFmpeg 输入端添加 `-threads:v 1` 后仍逐帧匹配同片 OMX 的
300/300 帧。交错三轮的最慢吞吐由默认线程的 103.394 提高至 110.783 fps，驱动目标
IOVA GET/FREE 从每轮 171/171 降至 4/4。另三对诊断轮中，相邻 `vaEndPicture` 间隙的累计
时间分别减少 144.580、20.839 和 131.633 ms。[单输入线程实测](OMX-DECODE-TARGETS.md#mpeg-4-asp-预测策略的输入解码线程数)

2026-12-09 在 boot `59db682d…` 上用最终包再次运行同一自然 EOF 命令。`vainfo`
报告 `VAProfileMPEG4AdvancedSimple`，300/300 帧、0 解码错误，
`ASP_IOVA reuse=1 get=4/free=4/hits=296`，`fallback=none`，释放错误 0。
这确认当前正式包仍实际走 ASP 预测路径。4、6、8、11 槽尾速探针没有稳定差异，
因此保留四槽上限。证据在 `.qa/mpeg4-asp-profile-20261209/`。

单输入线程 VA 与原装 OMX 在 163 板同一启动周期交错复测，三轮最慢分别为 **110.215**
和 **113.013 fps**，VA 低 2.48%。六轮各交付 300/300 帧，自然结束，VE0／VE2 IRQ 增量
均为 `+300/+0`。[同批逐轮对照](OMX-DECODE-TARGETS.md#mpeg-4-asp-预测策略的输入解码线程数)
perf 的389个样本中项目驱动单点最高约0.28%。最慢轮相邻 End 间隙的
74.16%–75.14%位于FFmpeg单解码线程从slice-data销毁到下一picture参数创建
的区间，线程CPU与墙钟对账几乎完全重合。标准VA接口内没有新的驱动侧
优先项，ASP不再按旧跨客户端14–30%差距排序。

同工况配对采集时间戳后，三对中 VA 的帧间硬解调用间隙均较长。两侧最慢诊断轮的
299 段间隙分别为 383.319／153.126 ms，VA 的启动和退出分别少用 49.285 和
148.681 ms，进程总计多用 78.000 ms。[单线程 VA 与 OMX 分段计时](OMX-DECODE-TARGETS.md#mpeg-4-asp-单输入线程-va-与原装-omx-的分段计时)

进一步采集 VA 提交和缓冲管理调用。三轮相邻 End 间隙中，74.16%–75.14% 位于上帧
slice data 缓冲销毁返回到下帧 picture 参数缓冲创建入口之间。最慢诊断轮这段为
183.113 ms，创建 slice data 缓冲本身为 22.076 ms，提交 slice 的 Render 调用为
18.356 ms。[VA 提交逐段计时](OMX-DECODE-TARGETS.md#mpeg-4-asp-相邻-end-之间的-va-提交步骤)

同片三轮线程 CPU 与调度对账显示，这段帧间时间主要用于单解码线程在 CPU 上执行。
补采最慢轮的 299 个窗口累计墙钟为 186.162 ms，扣除端点采样后的墙钟估计为
181.954 ms，线程 CPU 为 181.937 ms。该轮 299 对调度切出／切入均落在 VE 等待调用内，
与目标窗口重叠 0 ns。

同一解码线程的窗内调用栈采样将约 78% 的 CPU 样本定位到 FFmpeg 的
`ff_h263_decode_frame` → `ff_mpeg4_frame_end`。返回地址补采的 1,347 个窗内样本中，
1,055 个位于 packed MPEG-4 VOP 起始码的逐字节扫描循环，80 个位于引用池取对象时调用的
`memset`。[帧间热点实测](OMX-DECODE-TARGETS.md#mpeg-4-asp-相邻-end-之间的-va-提交步骤)

对已验收 ASP 原片逐包核对，5 个 I 包写入 `DivX503b1393p`，295 个 P 包继承 packed
状态。300 个包均仅含一个已编码 VOP。按原始包字节、VA slice 记录及匹配客户端的
循环边界复算，300 次帧末扫描共检查 59,870,950 个候选字节位置，第二个 VOP 命中数为 0。
将上述 5 个标签末字节从 `p` 改为 `n` 后，300 个 VOP 字节及包时序均一致，
两片各 300/300 帧 VA 可见像素与原片 OMX 参考逐帧匹配。同一驱动、原版 FFmpeg 单输入线程
交错测三对，校正片最慢吞吐从 **110.009 提至 116.978 fps（+6.34%）**。
每 300 帧第 1 对多用 1.847 ms，后两对分别少用 162.473、158.599 ms。

随后用同一份校正片在同一 boot 对照原装 `omxmpeg4videodec` 与 VA。1920×1080 可见像素
按显示顺序逐帧匹配 **300/300**。无读回交错三轮，按交付帧数除以客户端进程墙钟，
VA 最慢 **116.694 fps**，原装 OMX 最慢 **112.691 fps**，VA 高 **3.55%**。
[同批像素与三对吞吐](OMX-DECODE-TARGETS.md#asp-校正片的-va-与原装-omx-同批对照)

同工况配对诊断中，每 300 帧的预测排序耗时为 0.563–0.612 ms。目标 IOVA GET/FREE
合计省下 9.673–15.254 ms，扣除历史更新、候选扫描和排序后仍有 8.2–13.7 ms 的直接收益。
三对相邻 `vaEndPicture` 的累计间隔变化分别为 +9.300、+19.335、−7.590 ms，第一对进程
尾段也出现约 22 ms 的额外耗时。[配对分账](OMX-DECODE-TARGETS.md#mpeg-4-asp-预测策略的耗时分解)

默认包配原版 FFmpeg 软件上传同源 3840×2160 NV12，实出 AVC
High L5.1、2 IDR＋58 P，60/60 包原 PTS/DTS 和严格软解通过。
`gpudf3` 的 tmpfs 工况中，无追迹三轮为 **23.141／23.344／
23.401 fps**。诊断轮 60 次 `vaEndPicture` 覆盖 2,123.959 ms，
其中 `VideoEncodeOneFrame` 占 1,796.708 ms。软件上传与 VA
提交重合 2,088.109 ms，在提交窗外占 142.174 ms。编码器接受
NULL 帧到接收 EOF 为 11.709 µs。
[AVC High UHD30 默认包与逐段时戳](ENCODE-TARGETS.md#默认包的-avc-high-uhd30-分段计时)

细分诊断测得 IOVA GET／FREE 共 **169.428 ms**，为 SDK
编码以外的最大分项，60 帧实际轮换三个 CMA 对象。隔离复用
候选经同批严格软解和无追迹 A/B 验收，默认包与候选最慢分别为
**23.124／24.164 fps**。所有码流逐字节一致。候选诊断实见
3 次 GET 和 3 次同实例、原 fd 的 FREE，均在编码器销毁前完成。
[AVC High UHD30 IOVA 复用候选](ENCODE-TARGETS.md#avc-high-uhd30-iova-复用候选)

A733 上取还这 60 个压缩包时，SDK 对 8 MiB 输出环执行 120 次
DMA-BUF 同步，共 **90.033 ms**。使用公开 VBV 容量参数设为 4 MiB
后，同步总时长降至 **43.108 ms**。两包均交付原 PTS/DTS 和逐字节
相同的 60 包，通过自然 EOF 与严格软解。同批三轮无追迹最慢值
从 **24.195** 提至 **24.755 fps**，仍低于 30 fps。
[AVC High UHD30 压缩输出环同步](ENCODE-TARGETS.md#avc-high-uhd30-压缩输出环同步)

同源图样延长到 6 秒后，4 MiB 环实际输出 7,191,683 B SDK 净荷，
第 96 包的取包和归还均跨环尾、环首。两包均自然 EOF，180 个包的
原 PTS/DTS、长度、SHA 一致，180/180 帧严格软解。同批交错三轮
无追迹，8 MiB 和 4 MiB 的最慢吞吐为 **26.682／27.026 fps**，
均低于 30 fps。
[AVC High UHD30 长片输出环回绕](ENCODE-TARGETS.md#avc-high-uhd30-长片输出环回绕)

对 4 MiB 输出环的同源 180 帧软件上传，隔离候选按实际 CMA backing
复用 CPU 映射。180 帧执行 180 对写同步，三个映射在对象退役前解除，
两包逐包码流、原 PTS/DTS 和严格软解一致。同批三轮无追迹最慢为
基线 **27.184 fps**、候选 **26.973 fps**。
[AVC High UHD30 CPU 写映射复用](ENCODE-TARGETS.md#avc-high-uhd30-cpu-写映射复用)

以 4 MiB 输出环为基线，隔离候选在公共锁外完成下一张自有 CMA 面的
写同步与解除映射，再核对归还状态。180/180 帧严格软解，逐包字节、
原 PTS/DTS 和自然 EOF 一致。177 帧的这两段都与上一张独立 CMA
面上的 SDK 编码重叠。同批三轮无追迹最慢吞吐由 **27.187** 提至
**29.428 fps**，180 帧仍比六秒预算多 **116.593 ms**。
[AVC High UHD30 写归还锁外重叠](ENCODE-TARGETS.md#avc-high-uhd30-写归还锁外重叠)

锁外归还隔离包使用公开容量参数设为 2 MiB 后，同源 180 帧码流逐字节
匹配，原 PTS/DTS、自然 EOF 和严格软解通过，实测三次压缩输出环回绕。
三轮无追迹最慢 **29.821 fps**，一轮达到 30 fps，最慢轮超六秒预算
**36.034 ms**。
[AVC High UHD30 串行分账与 2 MiB 输出环](ENCODE-TARGETS.md#avc-high-uhd30-串行分账与-2-mib-输出环)

在 2 MiB 隔离包上合并自有 CMA 输入的逐帧重复核验后，163 上原版
FFmpeg 通过同源 180/180 帧严格软解，逐包字节、原 PTS/DTS 和自然
EOF 一致。无追迹三轮为 **30.177／30.116／30.236 fps**，从启动
计到退出均在六秒内，最慢轮余 **23.090 ms**。
[AVC High UHD30 首尾计时与单次输入核验](ENCODE-TARGETS.md#avc-high-uhd30-首尾计时与单次输入核验)

同一 180 帧 NV12 输入经 163 的原装 `omxh264videoenc` 实测为
High L5.1、3840×2160、8-bit 4:2:0。收到自然 EOS，appsink
交付 **179/180** 包，已交付包逐个保留输入 PTS、DTS 等于 PTS，
严格软解 **179/179**。补采 OMX 回调时，180 帧均提交成功并归还
输入缓冲。第 180 帧的非空 `FillBufferDone` 为 44,338 B，
晚于 port 1 EOS **33.526 ms**，晚于 GStreamer `Drained component`
**32.807 ms**。
[原装 OMX AVC High UHD30 末帧回调](ENCODE-TARGETS.md#末帧回调迟于输出端口-eos)

以同一原装组件和 180 帧输入，在进程私有配置启用内建
`signals-premature-eos`。port 1 EOS 后，插件在输出队列空时
启动 33 ms 宽限。末包在等待启动后 **12.657 ms** 回调，早于
port 0 Flush 命令 **6.081 ms**。appsink 在自然 EOS 下交付
**180/180**，原 PTS/DTS 与输入一致，全片严格软解 **180/180**。
[私有 EOS 宽限排空对照](ENCODE-TARGETS.md#私有-eos-宽限排空对照)

同源 180 帧以 memfd 输出做无追迹交错对照，从原版 FFmpeg 或
`gst-launch-1.0` 进程启动计至退出。VA 三轮均交付并严格软解
**180/180**，吞吐 **29.987／29.972／29.853 fps**。原装 OMX
沿用私有宽限配置，三轮均自然 EOS，但各只交付 **176/180**。
三份留存码流严格软解 **176/176**，逐字节匹配带追迹功能轮的
前 176 包。OMX 完整交付有效轮次为 0/3。
[VA 与原装 OMX 私有宽限无追迹对照](ENCODE-TARGETS.md#va-与原装-omx-私有宽限无追迹对照)

同一原版 `gst-launch-1.0` 和 memfd 管线补采 OMX 回调，得到与
无追迹轮逐字节相同的 176 包。第 177–180 帧均提交成功并归还输入。
port 1 EOS 后，GStreamer 请求 33 ms 宽限，同一线程仅过
**30.167 µs** 就报告 EOS，随后结束排空。第 177、178 包在 port 0、
port 1 Flush 中分别回调 47,713 B、44,637 B。到组件进入 `Loaded`，
第 179、180 帧仍无匹配的非空回调。
[原版 gst-launch 尾四包追迹](ENCODE-TARGETS.md#原版-gst-launch-尾四包追迹)

硬件断点在同一管线复现实测。请求 33 ms 宽限时，port 1 已置
EOS 且输出队列为空。组件共享消息队列里只有 port 0 空 EOS 输入的
`EmptyBufferDone`，按原 OMX 缓冲头对齐提交和归还。等待函数跳过
底层条件等待并返回 `1`。处理输入归还后，port 1 仍无输出可取，
GStreamer 随即结束排空。保存的 176 包与无追迹轮逐字节一致。
[33 ms 宽限的返回值与待处理消息](ENCODE-TARGETS.md#33-ms-宽限的返回值与待处理消息)

同源原装 AVC 组件补做有界排空诊断。组件在转交 176 包时报告
port 1 EOS。进程私有转发库保留该通知，继续接收输出，预设 500 ms
上限。第 177–180 包在组件报 EOS 后 **114.455–119.712 ms** 回调，
收齐后转交真实 EOS。GStreamer 在首次 Flush 前已处理末四包，
保存流逐包匹配完整功能轮，严格软解 **180/180**。
[自然 EOS 后等齐尾包再 Flush](ENCODE-TARGETS.md#自然-eos-后等齐尾包再-flush)

保留 500 ms 排空转发，关闭诊断追迹。原版 FFmpeg VA 与原装 OMX
用同源 180 帧和 memfd 各交错三轮，均自然结束并严格软解
**180/180**。进程启动至退出，中位／最慢吞吐为 VA
**29.721／25.240 fps**，OMX **29.980／28.394 fps**。
30 fps 目标分别通过 **0/3** 和 **1/3**。实际平均码率为
VA **9.589 Mbps**、OMX **12.283 Mbps**，各自全片 Y/U/V PSNR
为 **27.090／34.787／34.594 dB** 和 **26.747／37.133／36.329 dB**。
[VA 与 OMX 有界排空无追迹配对](ENCODE-TARGETS.md#va-与-omx-有界排空无追迹配对)

同一配对协议在重启后的新 boot `da73b3b1…` 复测六轮。VA 中位／最慢
**30.073／29.780 fps**，OMX **30.240／30.112 fps**，最慢轮相差
**0.332 fps**，VA 有 2/3 轮在六秒内。上一批的 7.132 s 首轮未复现；
该批首轮用户态 CPU 为 **2.146 s**，本轮为 **1.495 s**，支持慢轮
来自 CPU 侧抖动，而非 VE/SDK 阻塞。
[新启动上的配对复测](ENCODE-TARGETS.md#va-与-omx-配对复测新启动上的六轮)

同一 VA 隔离包以轻量探针分段复测，三轮进程墙钟为
**6.170／6.033／6.024 s**，各保存与完整功能轮逐字节一致的
180 包。首轮比最快轮多 **146.545 ms**，其中首读至末次 VA 提交
返回多 **135.277 ms**。主要增量是提交窗外的上传、独占读帧和
SDK 编码，分别为 **54.797／40.724／28.079 ms**。历史
**7.132 s** 轮的各阶段耗时待同量级样本。
[AVC UHD30 首轮慢点分段复测](ENCODE-TARGETS.md#avc-uhd30-首轮慢点分段复测)

同包复测四个独立批次的首轮，最长 **6.546 s**。该轮在启动后
**306.276 ms** 触发等待采样，FFmpeg 主线程状态为 `R`，采样期间
日志恢复增长。与最快批相比，启动至首读多 **164.131 ms**，
首读至末次 VA 提交多 **348.318 ms**。四批均自然 EOF 并交付完整
参考码流，历史 **7.132 s** 样本仍缺分段和线程现场。
[独立批次首轮的 300 ms 采样](ENCODE-TARGETS.md#独立批次首轮的-300-ms-采样)

启动采样固定在 **200 ms** 后，四批均采到同一 VA 驱动和
`libvencoder` 映射。两批主线程为 `R`，采样落在驱动初始化调用内。
另外两批采到 `futex_wait_queue`，时序在首读之后、首次
`vaEndPicture` 之前。四批均交付完整参考码流，最长 **6.615 s**。
[启动后 200 ms 固定采样](ENCODE-TARGETS.md#启动后-200-ms-固定采样)

100、200、300 ms 的三点采样中，最长轮为 **6.434 s**。该轮
200 ms 的映射已有 `libva`，到 300 ms 采到 VA 驱动和
`libvencoder`。两次采样之间主线程 CPU 增加 **94.344 ms**，
运行队列等待增加 **4.333 ms**。与最快轮相比，启动至首读多
**130.416 ms**，首读至末次 VA 提交返回多 **300.226 ms**。四批均
完整交付，历史 **7.132 s** 轮仍缺调度统计与分段追迹。
[启动后三个时点的固定采样](ENCODE-TARGETS.md#启动后三个时点的固定采样)

同 boot `da73b3b1…` 下对 `a0eaf327…` 的配对 VA 轮挂接三点采样与边缘探针，
定位到 `upload_outside_va_end` 的 **52.659 ms** 极差来自全局 `LOCK` 竞争：
`hwupload` 只要比上一帧 `vaEndPicture` 晚 ≥0.12 ms 进入，即阻塞在 VE2 编码后
再串行上传（每次失速 17–19 ms）。随后在自有 UHD CMA 提交中跨 VE2 释放全局
`LOCK`，并在 `vaDestroyImage` 按在飞 VE2 帧限速（避免动态表面池超 54.5 MiB
CMA，固定 ≤3 块 CMA 与 3 槽 IOVA 命中）。合入主工作区并经 `make deb` 构建的
`0.1.0-16` 包（`8be1d937…`）在无追迹六轮交错配对中实测 VA 中位／最慢
**30.056／30.029 fps**（**3/3** 轮在六秒内，极差 20.786 ms），同批有界排空
OMX 中位／最慢 **30.117／29.685 fps**（2/3 在六秒内），六轮均严格软解
180/180 并通过冻结校验。同包配对追迹复核证实三轮 `upload_outside_va_end`
收敛至 **58.438／57.633／57.373 ms**，5 次晚进入上传零锁失速。
[配对 VA 追迹与 VE2 锁外编码解锁](ENCODE-TARGETS.md#配对-va-追迹与-ve2-锁外编码解锁)

## 当前问题

1. 请提供上述 Main10 工况在全尺寸线性 NV12 输出下达到 UHD60 的原厂复现命令，注明 SBM 模式和 AU 提交方式。调用方可能在提交下一 AU 前同步当前图，驱动在 `DecodeVideoStream(eos=0)` 返回 `NO_BITSTREAM` 时进行有界重试。SDK 是否提供等待或查询当前 AU 完成的接口？
2. 标准 VA 提交提供 DPB 上限。HEVC B 帧接入时，SDK 还需要原 SPS 的精确重排上限及延迟值吗？请说明普通流末如何排空上述 `4/2/4` 工况中尚未出队的 2 张显示图，以及如何确认解码和显示两侧均已归还同一表面。
3. SDK 头中的 `VideoPicture.pMetaData` 是 `void *`。当前 SDK 是否提供接口，在首次解码前查询指针所指对象的元数据 ABI 版本或容量？
4. 请提供 AVC High UHD30 的原厂复现命令，注明输入布局、是否计入软件上传、在途帧数和取包方式，以及哪个返回值或 fence 表示输入 DMA-BUF 可以复用。请说明取包和归还输出包分别需要的缓存同步，以及 SDK 是否支持只同步实际码流范围。

   请确认原装 AVC OMX 的 port 1 EOS 与最后一个非空 `FillBufferDone`
   的约定顺序，并提供上述 180 帧输入能在自然 EOS 下完整交付的原装组件和配置。

5. 同一 AVC High 10 UHD30 样片经原装 OMX 和配套 CedarC 均交付 59/60 帧。原片严格软解 60 帧。原装 OMX 的末个 P 图配置完整的 1,555,240 bit CABAC 区段，VE 在距配置末端 666,232 bit 处返回中断，宏块寄存器读数为 26,040，SDK 完成门槛为 32,400。状态低三位为 `0x3`，`ERROR_CASE` 从 `0x40` 变为 `0x42`。`H264ProcessNaluUnit` 返回 0，随后 `H264FlushDelayedPictures` 在清理剩余主图槽时以 `valid=0` 归还末图。原生单主路 NV12 的 3,540 个像素取样字节与软件高 8 位参考匹配 0 个。当前 VA 驱动未公布 High 10 VLD。原版 FFmpeg 在首个 IDR 匹配 profile 时回退软解，VA 尚未到达 CedarC 提交。请确认 A733 AVC 的 `ERROR_CASE` bit 1 对应的条件，并提供支持真 10-bit AVC 输入、单主路全尺寸线性 NV12 输出的 SDK 版本、初始化参数及可复现样片。 [统一对比记录](OMX-DECODE-TARGETS.md#avc-high-10-标准-va-首次失败)

   显式启用的 VA 隔离包完成了 High 10 VLD 协商及首个 IDR 的真实 10-bit 提交。原装 OMX 和
   VA 对同一首片配置 3,216,314 bit 的 VLD 窗口，起解到 IRQ 均推进 5,496 bit，宏块寄存器
   均为 217／32,400。两路 `STATUS` 低三位均为 `0x1`，`ERROR_CASE` 保持 `0x40`。
   同 SDK 的 High 8 对照片读到 32,400／32,400，完成当前图。

   两路首先处理 IDR 得到 NAL `0xfa`、SDK `OK`，下一次处理同一 VCL 时才申请
   FBM 图槽并触发 VE。单 AU VA 的实际触发调用返回 `5`，共 64 次调用后，
   reset 中以 `valid=0` 归还同一绑定图槽，首个 `vaEndPicture` 返回 23。
   原装 OMX 在实际触发的调用内继续读到下一 AU 的 VCL，随后发布并从显示队列
   取出此前首图。该图已逐指针对齐到 SDK 归还和下一次图槽申请，客户端输出通过
   66,666 µs 和 OMX 缓冲头核对。
   [首图 SDK 与 FBM 对账](OMX-DECODE-TARGETS.md#high-10-首-idr-的-sdk-返回fbm-出队和归还)

   在两路 High 10 的 AU2 首片返回 `0xff` 时，首图的图槽错误标志均从 0 变 1。VA 的
   `bDispErrorFrame=0` 触发无效归还，引擎返回 2，原装 OMX 的值为 1，完成首图并返回 1。
   将 VA 隔离包的该字段设为 1 后，VA 路径同样取得 SDK `picture_finish`、引擎返回 1，
   `VideoPicture` 的顶场和底场错误位仍为 1。同一 DMA-BUF 的 3840×2160 线性 NV12 诊断读回中，
   12,441,600 个可见样本与软件 `>>2` 匹配 0 个。首个 `vaEndPicture` 返回 23，交付 0 帧。

   同版 SDK 的 AVC `SPS` 寄存器在 10-bit 和 8-bit 样片上均为 `0x000def86`。匹配
   `libawh264.so`（SHA-256 `c977fe93…`）的 SPS 解析读出 `bit_depth_luma_minus8` 和
   `bit_depth_chroma_minus8` 后，后续调用覆盖这两个值。原装 OMX 的等长 PPS 对照保持
   首片 VCL、VLD 起点（6,422 bit）和长度（3,216,314 bit）相同。首片 `SliceQPY` 从
   −7 改为 0 时，`SHS_QP` 从 `0x01000039` 变为 `0x01000000`，VLD 位偏移推进从
   5,496 增至 10,904 bit，宏块读数从 217 增至 505（门槛 32,400）。IRQ 后 `STATUS`
   低三位从 `0x1` 变为 `0x3`，`ERROR_CASE` 从 `0x40` 变为 `0x42`。两组均交付
   59/60 帧并自然 EOS。

   原版 FFmpeg VA 的单 IDR 对照用同一张 UHD 10-bit 原图、固定 `SliceQPY=0`，仅切换编码器的
   CABAC/CAVLC。CABAC 完成 32,400／32,400 个宏块、`vaEndPicture` 返回 0，正常导出一帧。
   对各自严格软解后取高 8 位的参考，CABAC 输出的 12,441,600 个可见样本中有 4,019,819 个
   完全相同，Y/U/V 最大绝对差为 18／10／8。CAVLC 的 IRQ 后宏块读数为 27,033／32,400，
   `ERROR_CASE` 为 `0x42`，`vaEndPicture` 返回 23，交付 0 帧。
   [单 IDR 实测](OMX-DECODE-TARGETS.md#high-10-单-idr-的-cabac-与-cavlc)

   同包 `vld9` 复测原片首 IDR 和上述重编码 CABAC 单 IDR。SPS 解析时两路实际读到
   位深减 8 为 **2／2**，随后覆盖这两个返回值，触发前均写 `SPS=0x000def86`。
   原片／重编码对照的 `PPS` 为 **`0x8019`／`0x8011`**，
   `SHS2` 为 **`0x0`／`0x100`**，`SHS_QP` 为 **`0x01000039`／`0x01000000`**。
   原片宏块读数为 **217**，重编码对照为 **32,400**，门槛均为 32,400。两份 VCL 分别为
   402,045／629,692 B，寄存器差异已与各自的 SDK 读取和首图同线程对齐。
   [原首 IDR 与 CABAC 对照](OMX-DECODE-TARGETS.md#high-10-原首-idr-与-cabac-单-idr-的位深和寄存器对照)

   保持原片首 IDR 的 VCL、`SliceQPY=−7` 和去块设置，只将 PPS 的
   `weighted_bipred_idc` 从 2 改为 0。同包用原版 FFmpeg 实测，触发前 PPS 从
   `0x8019` 变为 `0x8011`，两臂均推进 5,496 bit、读到 217／32,400 个宏块，
   `vaEndPicture` 均返回 23，均交付 0 帧。两份输入的严格软解像素逐字节一致。
   [PPS 单字段对照](OMX-DECODE-TARGETS.md#high-10-首-idr-的-weighted_bipred_idc-对照)

   保持原片首 IDR 的 CABAC 负载、`SliceQPY=−7` 和 PPS，单独关闭片头去块。
   同包原版 FFmpeg 实测 `SHS2` 从 `0x00000000` 变为 `0x00000100`。两臂均推进
   5,496 bit、读到 217／32,400 个宏块，`vaEndPicture` 均返回 23，交付 0 帧。
   两份输入各自产生了严格软解的可见像素参考。
   [片头去块对照](OMX-DECODE-TARGETS.md#high-10-首-idr-的片头去块对照)

   从同一首帧按原编码参数复刻跑满宏块的 CABAC 单 IDR 后，只把 x264 QP 从
   12 改为 5，得到 `SliceQPY` **0／−7**。同包原版 FFmpeg 实测 `SHS_QP`
   **`0x01000000`／`0x01000039`**，宏块读数 **32,400／259**，End **0／23**，
   交付 **1／0** 帧。两份各自严格软解为参考。QP 0 交付帧对本片参考的 Y/U/V
   最大绝对差为 **18／10／8**。
   [同源编码 QP 对照](OMX-DECODE-TARGETS.md#high-10-cabac-单-idr-的负-qp-对照)

   在同一 CABAC 编码设置下再从 x264 QP 12 改为 11，原版 FFmpeg 的
   `SliceQPY=0／−1` 同包对照读到 `SHS_QP` **`0x01000000`／`0x0100003f`**，
   宏块数 **32,400／49**，End **0／23**，交付 **1／0** 帧。新 −1 样片严格软解
   自然 EOF 得到一帧。该配置下首 IDR 提前停止在 `SliceQPY=−1` 即复现。
   [QP 负一对照](OMX-DECODE-TARGETS.md#high-10-cabac-单-idr-的-qp-负一对照)

   固定上述 QP −1 的整包和 VCL，仅改 avcC PPS 初始 QP 从 −27 到 −26，
   使 `SliceQPY` 变为 0。两臂在同一 vld9 包中实测 `SHS_QP`
   **`0x0100003f`／`0x01000000`**、宏块读数 **49／32,400**、End **23／0**，
   交付 **0／1** 帧。变体用自身严格软解参考核对，精确匹配
   **1,341,192／12,441,600** 个可见样本，Y/U/V 最大差 **20／8／5**。
   [固定 VCL 的 PPS QP 对照](OMX-DECODE-TARGETS.md#high-10-固定-vcl-的-pps-qp-对照)

   同一份 CABAC 单 IDR 送入原装 `omxh264dec` 时交付 0/1 帧。将该文件中的同一 IDR
   连续供给 16 次，原装 OMX 交付 16/16 帧。其 PTS 0 首图的 UHD 可见 Y/U/V 与 VA
   的 12,441,600 个样本全部相同，相对软件高 8 位参考的偏差也逐样本相同。
   [原装 OMX 首图对照](OMX-DECODE-TARGETS.md#原装-omx-的-cabac-单-idr-交付)

   CAVLC 单 IDR 在原装 OMX 独立提交时交付 0/1 帧，VE0 IRQ 增量为 0。将同一 IDR 连续
   供给 16 次后，OMX 交付 15/16 帧。其 PTS 0 首图与 VA 均读到 27,033／32,400 个宏块，
   IRQ 后 `STATUS & 7=3`，`ERROR_CASE=0x42`。OMX 首图的顶、底场错误位均为 1，交付像素中
   3,440,434／12,441,600 个样本与软件高 8 位参考相同。VA 在 `vaEndPicture` 返回 23。
   [CAVLC 首图硬件与像素对账](OMX-DECODE-TARGETS.md#原装-omx-的-cavlc-单-idr-交付)

   A733 手册 V1.00 §14.2 的 AVC 速率行标注 8-bit，OMX 对照截图的 AVC 行含 10-bit。
   实载 AVC 插件把 `SliceQPY & 0x3f` 写到 `SHS_QP[5:0]`，现有 `VConfig`、
   `VideoStreamInfo` 和动态接口未查到 AVC 位深或 QP 偏置设置。
   请确认 A733 VE 对 `SliceQPY=−1` 的寄存器编码，以及 10-bit 时
   `QpBdOffsetY=12` 由哪个接口或寄存器提供。请一并说明 `ERROR_CASE` bit 1 的
   触发条件，并提供能以 `eos=0` 完成当前 AU、交付正确单主路线性 NV12 的
   arm64 SDK、初始化示例和样片。
   [QP 位域与 SDK 接口](OMX-DECODE-TARGETS.md#high-10-的-qp-位域和-sdk-位深入口)

6. MPEG‑2 Main 1080p30 同源实测中，从首次提交入口计，原装 OMX 在 2.211 ms 成功提交第二包，首图在 43.004 ms 完成，全片交付 180/180 帧。标准 VA 将 68 个 slice 重建为 228,863 B 的首 AU，首个 `vaEndPicture` 返回解码错误。另用相同 CedarC 在同一解码器实例中提交原始首 AU（228,735 B），`eos=0` 且已取得 FBM 图时两次扫描均返回 `NO_BITSTREAM`。提交原始第二包后，扫描命中该包开头的 `00 00 01 b3`，下一次调用完成并交付首图。请提供能按已提交 AU 的长度在当前调用内完成解码的 MPEG‑2 接口、调用示例或配套 SDK。[原始首 AU 的对照回放](OMX-DECODE-TARGETS.md#mpeg-2-原始首-au-的-cedarc-对照回放)

   以同一真实第二包分别回放原始首 AU 和 VA 重建首 AU，两组首图的 3,110,400 个可见 Y/U/V 样本逐一相同，也都与原装 OMX 首图逐字节匹配。

   全片原生 CedarC 回放覆盖 58 I、3 P、119 B。原始码流和 VA 重建码流按相同的原始 PTS 提交，均在真实流末排空，两组与原装 OMX 的显示顺序及 180/180 帧可见像素完全相同。标准 VA 入口的阻断仍在首个 AU 的非 EOS 同步完成条件。[全片回放](OMX-DECODE-TARGETS.md#mpeg-2-main-全片原始与重建码流的-cedarc-回放)

   [给全志的两包最小复现](../tests/repro/a733-mpeg2-current-au/README.md)附有原生客户端、构建文件和可逐字重生两包输入的脚本。
   对同一原片，原装 OMX 交付的 180 帧按原始 PTS 与严格软解全部配对。1920×1080 可见
   区域内 Y、U、V 的最大绝对差分别为 2、2、2。该逐帧基准可用于配套 SDK 的 VA 回归。
   [MPEG-2 可见像素对账](OMX-DECODE-TARGETS.md#mpeg-2-main-的可见像素基准)
7. 上述 Main10 单主池工况下，`nDisplayHoldingFrameBufferNum=2` 时已验证 `nDecodeSmoothFrameBufferNum=1` 的同片功能。请说明两项的安全下限及其与 SPS 重排、SDK 持有和显示端持有的关系。
