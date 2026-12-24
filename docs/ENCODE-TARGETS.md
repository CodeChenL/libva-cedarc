# A733 编码对标：官方规格、板上原厂、Rust VA

依据 Allwinner *A733 User Manual* V1.00 §14.1（PDF 658–659，SHA-256 `cdd77e5779d3c69d…`）
及 *A733 Datasheet* V1.01 §3.5.2（PDF 29，`21bcbb12f736944f…`）。两者的编码项均未给
`4K` 的确切宽高或数值码率。以下用 **3840×2160** 作为项目 UHD 测点，不把测试输入的
8-bit NV12 或所选码率写成官方限定。解码结果另见 [官方 OMX 对照](OMX-DECODE-TARGETS.md)。

现行 HIL 规则只持控制机 `/tmp/opencode/remote-<IP>` 锁。下文历史记录中的“双锁”保留为当时证据。

下表保留原厂指标和各阶段的实测条件。v57 与 v56 的
[同板编码回归](HIL-MATRIX.md#编码验证)统一统计最后 300 个输出间隔。
历史 60 帧、180 帧和带排空的结果保留原计时口径，不能与本轮尾速直接相减。

| 工况 | 官方指标 | 板上原厂实际输出尺寸与 fps | Rust VA 实际输出尺寸与 fps |
|---|---|---|---|
| AVC Baseline | 合列 L4.2、最高 4K@30 | 4K 未测；1080p L4.2 单 IDR 子测点有包，严格软解失败，无可报告 fps | `0.1.0-17` 默认开放 1080p completed-upload `EncSlice`。stock FFmpeg 数值 profile 66 编码 **60/60** 帧，当前 SDK 输出 Constrained Baseline profile_idc 66 码流，严格软解通过；UHD 不开放 |
| AVC Main | 合列 L4.2、最高 4K@30 | 4K 未测；1080p L4.2 单 IDR 子测点有包，严格软解失败，无可报告 fps | `0.1.0-17` 默认开放 1080p completed-upload `EncSlice`。stock FFmpeg 编码 **60/60** 帧，实际 Main L4.2、严格软解通过；UHD 不开放 |
| AVC High | 合列 L4.2、最高 4K@30 | 同源 180 帧有界排空无追迹配对 **3840×2160 High L5.1，180/180，中位 30.117 fps**（最慢 29.685，同批另见 `hil-quiet-2` 最慢 30.112）；历史 60 帧原生 28.775 fps（最慢 28.440）；历史预填 CMA 的原生 CedarC L4.2 1080p 子测点 113.220 fps，非 OMX | 主线 `0.1.0-16`（`8be1d937…`）配原版 FFmpeg 软件上传 **3840×2160 High L5.1，180/180，中位 30.056 fps**（`gpudf3`、同源 tmpfs 无追迹配对，最慢 **30.029 fps**，3/3 达 30）；早期默认包 60 帧中位 23.344 fps（最慢 23.141）；历史私有 PRIME2 中位 27.437 fps（最慢 26.325） |
| HEVC Main | L5.0 Main Tier，最高 4K@30 | **3840×2160 Main/Main Tier L5.0，GOP30、60/60、37.852 fps**（最慢 37.149）；请求 1 Mbps，实际净荷均值/峰值 13.794/14.103 Mbps | v56 默认开放 1080p `EncSlice`。stock FFmpeg **60/60** 帧可播放，输出 238986 B、Main L4，严格软解 60/60；已知 SDK 固定替换 strong-intra 0→1、QP30→26、CU-depth2→1。私有 UHD Main/Main Tier L5.0 仍为 IDR→首 P 2/2；主线未开放 UHD，未测速 |
| MJPEG Baseline 顺序 DCT | 最高 4K@15 | 原生 **3840×2160、60/60，26.941 fps**（最慢 26.773） | 原版 FFmpeg 软件上传 **3840×2160、60/60，19.942 fps**（同步落盘并预热，最慢 19.543），同源字节与原生一致。历史私有 PRIME2 中位／最慢 26.023／25.169 fps。 |
| JPEG 单张抓拍 | 手册列 64 MP 单张，不列连续帧率 | 未测 | 未开放 64 MP 工况 |

**历史纯 Rust 快速 HIL：** [原版 FFmpeg 的五项成绩均为解码](OMX-DECODE-HISTORY.md#纯-rust-快速-hil原版-ffmpeg无读回)。
历史 AVC High 和 MJPEG 的 VA 双 CMA 路径由自写 `encode_prime` 分配、
直接导入 DMA-BUF 并调用 libavcodec，不是板上 `/usr/bin/ffmpeg` 的命令行入口。
已验证的编码入口无需私有启用开关。符合合同的 PRIME2 导入可直用，无需映射上传。普通 VA 面可走标准
[`vaDeriveImage` 软件上传](../README.md#软件帧上传后编码可选)：成功派生前取得最终 DMA-BUF，
按 `vaMapBuffer2` 的读写方向同步，只读映射不把未写表面变成编码输入。旧 `vaMapBuffer` 按读写处理。
显式 `vaCreateImage`／`vaGetImage`／`vaPutImage` 支持 NV12 可见行读写，
会复制像素。软件上传和这些显式操作均不计入零拷贝直导。VE2 有 IOMMU 时最终对象默认来自
system heap，通用线性 PRIME/PRIME2 也可直导；无 IOMMU 时才回退 CMA 或
其他可证明连续的对象。未列名 exporter 首次导入输出一次运行时 warning。
通常编码尺寸上限为 **1920×1088**；AVC High L5.1 和 JPEG Baseline Q50 另接受下文验证过的 3840×2160 软件上传子集，不放开任意中间尺寸。

| 编码工况 | 原版 FFmpeg HIL 状态 |
|---|---|
| AVC Baseline / CB / Main | `0.1.0-17` 默认向 VA 客户端上报 `EncSlice`。1920×1088 context 配 completed 1920×1080 NV12 上传，三个 profile 各 60/60 帧严格软解通过，VE2 `+180`、`CmaFree` 不变 |
| AVC High | 原版 FFmpeg 软件上传 1280×720 High L4、1920×1080 High L4.2，GOP30 各实板 60/60；后者三轮中位／最慢 **59.789／59.684 fps**，该 1080p30 样片达标；不计零拷贝、UHD 或原厂差速 |
| MJPEG Baseline | 原版 FFmpeg 软件上传 320×256 与 3840×2160 Q50 各 60/60。UHD 同原生码流，同步预热文件的最慢轮 19.543 fps。 |
| HEVC Main | v56 起原版 FFmpeg CLI 已通过 1080p Main L4、单片 I/P、60/60 帧严格软解。SDK 的三项参数差异见[可播放验收](#hevc-main-默认入口可播放验收2026-12-12)。UHD 编码仍未开放。 |
| JPEG 单张 64 MP | 未测；当前已验路径未覆盖一张约 96 MB 的紧密 NV12 输入 |

### v57 实板回归与 1080p 上传

完整包摘要、板端条件、各轮尾速和输出哈希见[实板矩阵](HIL-MATRIX.md#1080p-编码尾速)。
本次基线为已验 v56。每次只比较同一批内两版的最后 300 个输出间隔。

复核时发现，上传下一张表面的线程会等在上一帧的 `vaEndPicture` 附近。
第一版候选的 H.264 High 中位从 101.604 降至 95.176 fps，
HEVC Main 从 125.081 降至 120.920 fps。随后在 H.264 High 和 HEVC Main 的
1920×1088 context 及 1920×1080 可见输入上试验下一张自有上传面
与 VE2 编码重叠。输入、重建面和输出 buffer 保持占用，
SDK 归还输入且码流校验成功后才发布结果。

在释放上传记录表剩余容量之前，中间包 `3ad9e649…` 的两组各三对交错复测中，
H.264 High 的中位和最慢轮均提升。HEVC Main 的两组中位分别变化
+1.28% 和 −2.65%，第二组最慢轮低 5.16%。
另做只读频率采样，较慢一轮连续四个采样点的 CPU 6–7 频率为 416 MHz，
其中三个 30 帧区间平均约 9.8 ms/帧，返回 780 MHz 后约 7.7 ms/帧。
未更改频率，采样轮不计成绩。该相关性不能区分驱动调度和系统负载的影响。

允许 HEVC 重叠的候选包 `17686c08…` 在 600 帧输入上跑了 12 对，
尾速中位 125.944 → 125.410 fps（−0.42%），最慢轮 118.219 → 108.713 fps
（−8.04%）。将同一份 NV12 不间断读取三遍，在 1,800 帧输入的末 300 个间隔
上复核六对，中位 127.993 → 116.831 fps（−8.72%），最慢轮
119.340 → 105.601 fps（−11.51%）。六对中有五对变慢。
这版的 HEVC 重叠提交未采用。保留 H.264 High 的重叠和 HEVC Main
自有上传面的 IOVA 复用，每次仍检查写入 fence、几何和实际归还。

最终包 `e5e9895b…` 的 H.264 High 在六对 600 帧输入上全部更快，
尾速中位 92.935 → 110.176 fps（+18.55%），最慢轮
88.336 → 100.219 fps（+13.45%）。HEVC Main 对 600 帧输入的常规六对
中位变化为 +0.75%，连续十二对为 −5.56%，连续组逐对变化的中位数为 −2.36%。
18 对合计中位 125.640 → 122.611 fps（−2.41%），最慢轮
109.576 → 108.676 fps（−0.82%）。短片连续组仍有下降和波动。
[1,800 帧长片六对](HIL-MATRIX.md#hevc-main-长片复核)的中位为
127.520 → 128.754 fps（+0.97%），最慢为 112.313 → 122.989 fps（+9.51%）。
各自相同输入产生的码流与 v56 逐字节相同。

在[UHD 600 帧对照](HIL-MATRIX.md#uhd-上传与直接导入)中，H.264 High 的
普通上传和直接导入最慢分别为 28.238 和 29.985 fps，两条路径均未达到
30 fps 的最慢轮目标。MJPEG Q50 分别为 23.434 和 22.638 fps，均达到 15 fps。
这里的直接导入仍包含第一次软件上传。每个编码的两个包和两种路径产出的码流完全相同。

以下命令复现单轮。按[实板准入规则](../AGENTS.md#实板授权与准入)在持锁批次中执行，
将 `DRIVER_DIR` 指向完整 arm64 包的驱动目录，`WORK` 指向本轮暂存目录。
设 `RUN` 为本轮唯一标识。两版共用一次生成的输入，计时脚本直接接收 FFmpeg 进度管道。

```bash
set -euo pipefail
export LIBVA_DRIVER_NAME=cedarc_rs LIBVA_DRIVERS_PATH="$DRIVER_DIR"
# 每组只准备一次输入
/usr/bin/ffmpeg -nostdin -v error -f lavfi \
  -i 'testsrc2=size=1920x1080:rate=30,format=nv12' -frames:v 600 \
  -f rawvideo "$WORK/input.nv12"
codec=hevc profile=main level=4 bitrate=1M
# 测 AVC High 时改用 codec=h264 profile=high level=4.2 bitrate=8M
output="$WORK/$RUN.$codec"
taskset -c 6-7 /usr/bin/ffmpeg -nostdin -hide_banner -loglevel error -xerror \
  -nostats -stats_period 0.002 -progress pipe:1 -vaapi_device /dev/dri/renderD128 \
  -f rawvideo -pixel_format nv12 -video_size 1920x1080 -framerate 30 \
  -i "$WORK/input.nv12" -map 0:v:0 -fps_mode passthrough -vf format=nv12,hwupload \
  -c:v "${codec}_vaapi" -async_depth 1 -profile:v "$profile" -level:v "$level" \
  -rc_mode CBR -b:v "$bitrate" -maxrate "$bitrate" -bufsize "$bitrate" \
  -g 30 -bf 0 -refs 1 -slices 1 -sei 0 -f "$codec" "$output" \
  | python3 -B tests/a733_ffmpeg_tail.py 600
/usr/bin/ffmpeg -nostdin -v error -xerror -err_detect explode -i "$output" \
  -progress pipe:1 -fps_mode passthrough -f null -
```

末条命令须完成 600 帧严格软解。另用 `ffprobe` 核对 profile、level、
关键帧间隔和视频包净荷。帧数限制仅用于事先生成原始输入。
复现 1,800 帧工况时，在读取 NV12 的 `-f rawvideo` 前加 `-stream_loop 2`，
计时脚本的预期帧数和严格软解验收帧数均改为 1800。计时区间为 1500→1800。

### H.264 Baseline / Constrained Baseline / Main 标准入口

`0.1.0-17` 在未修改的 FFmpeg 7.1.5 上验证标准 `h264_vaapi`
`VAEntrypointEncSlice`。输入是同一 1920×1080 NV12 夹具的 60 帧。
FFmpeg 建立 1920×1088 编码 context，`hwupload` 提供 completed 1920×1080
可见面。三个请求均输出 1920×1080、level 4.2，严格软解 60/60，VE2
合计 `+180`，`CmaFree` 保持 30048 kB。

`h264_vaapi` 没有 `baseline` 选项名。纯 Baseline 使用数值 `66`，
Constrained Baseline 使用 `578`，Main 使用 `main`。当前 SDK 对 `66`
输出 profile_idc 66 的 Constrained Baseline 约束码流，这是 Baseline
profile 的合法子集。结构包校验仍检查实际 SPS/PPS/slice，独立严格验证器
只保留为内部诊断入口。证据在 `.qa/h264-standard-profiles-20261210/`。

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

#### 默认包的 AVC High UHD30 分段计时

`0.1.0-16` 默认包 SHA-256
`af8ad21efa2b9629f5c61c0c0c56fb5c27e8af107d0c9b25a92a5e5599a45d65`。
163 双锁下使用 `6.6.98-21+gpudf3-aw2511` 同一 boot、SDDM
PID 720 和 CPU 0–7。`linux,cma` 同时分配两块 12,533,760 B
对象并归还。私有 tmpfs 生成与旧测点 SHA 一致的 60 帧紧密
NV12，五轮开始前各有 182,250/182,250 页驻留。

原版 `/usr/bin/ffmpeg` 沿用 `-async_depth 1` 的软件上传命令。
功能轮的编码侧 60 包 PTS/DTS 均为 `i/30`，自然 EOF。
实际输出 3840×2160 High L5.1、8-bit 4:2:0、CABAC、8×8、
单片、2 IDR＋58 P，严格软解 60/60，整段 Annex B SHA-256
与历史码流一致，净荷平均／1 秒峰值 11.517528／14.074952 Mbps。

三轮无追迹写内存，进程墙钟 2.593／2.570／2.564 s，分别为
**23.141／23.344／23.401 fps**，中位／最慢 **23.344／23.141 fps**。
三轮与另一次诊断输出均逐字节匹配功能轮。

诊断轮进程墙钟 **2,549.490 ms**。下表用同一单调时钟扣除重叠。

| 阶段 | 调用墙钟（ms） | 非重叠分账（ms） |
| --- | ---: | ---: |
| VE2 SDK `VideoEncodeOneFrame`，60 次 | 1,796.708 | 1,796.708 |
| `vaEndPicture` 中除 SDK 编码调用外 | 327.251 | 327.251 |
| 软件上传 `av_hwframe_transfer_data`，60 次 | 2,230.283 | 142.174 |
| 输入 `av_read_frame`，含 EOF | 568.354 | 23.515 |
| 编码器从接受 NULL 帧到接收 EOF | 0.012 | 0.012 |
| 其余进程时间 | | 259.829 |

60 次 `vaEndPicture` 覆盖 **2,123.959 ms**，超过 UHD30
编码 60 帧的 2 秒预算。上传调用与 VA 提交重合 **2,088.109 ms**。
上传映射返回到解除映射进入累计 953.673 ms，其中 939.030 ms
与 VA 提交重合。上传的 60 次 `vaUnmapBuffer` 累计 1,262.071 ms，
其中 1,149.079 ms 与 VA 提交重合。两个 VA 入口使用同一驱动锁。
诊断的 60 个包均在发送 NULL 帧前取出，收到编码器 EOF 后
51.293 ms 进程退出。

首批在启动 ID 变化后于传包前退出 75。当前批重新在双锁下
核对同版镜像、模块和运行库后完成。板测与逐段复算退出 0，44 项
回包 SHA 匹配，末 IRQ `0/300`，VE 和暂存已清退。见
`.qa/avc-high-uhd-default-timing/hil-2/` 的 `function.software.log`、
`summary.json`、`diag.observe.tsv` 和 `phase-review.json`。

##### AVC UHD30 提交外围细分

同源 tmpfs 工况另用 Rust 细分诊断包记录内部单调时钟。
本批内核为 `6.6.98-21+gpudf3-aw2511`，boot
`1b1fcefc…`，本批 SDDM PID 9527。功能轮通过 60 包原 PTS/DTS、
自然 EOF 和 60/60 帧严格软解，诊断码流逐字节匹配功能轮。
外层 `vaEndPicture` 合计 2,171.999 ms，其中 SDK 编码调用
1,828.622 ms。以前同源测得的 327.251 ms 在本轮重新量为
343.377 ms。

| SDK 编码之外的区间 | 墙钟（ms） |
| --- | ---: |
| IOVA GET／FREE（各 60 次） | 79.883／89.545 |
| 输入持有、fence、标识采样、入队、归还和关闭 | 7.574 |
| 取包、复制与释放 | 96.596 |
| 首次打开编码器 | 40.051 |
| VA 输入校验／原包校验／发布 | 13.924／3.442／1.366 |
| 等待 VA 全局锁 | 0.039 |
| 其余及内外层计时边界差 | 10.957 |

60 次匹配的输入归还调用合计 0.202 ms。取包区间中 SDK Get
和 Free 分别为 47.267 和 45.897 ms，原包临时复制为 2.275 ms。
IOVA GET 与 FREE 合计 **169.428 ms**，是本轮最大的外围分项。
同一编码器实际轮换使用三个 CMA 对象，分别提交 18、20、22
帧，均为 12,533,760 B、pitch 3840、UV offset 8,355,840。
60 个回包的输入 ID、PTS 与提交匹配，Y/C 地址也逐笔匹配。

板测与复算退出 0，31 项回包 SHA 匹配，末 IRQ `0/420` 并清退。
同钟时戳、对象身份和逐段复算见
`.qa/avc-high-uhd-end-phases/hil-detail-1/` 的 `diag.detail.tsv`、
`diag.observe.tsv` 和 `detail-review-v2.json`。

##### AVC High UHD30 IOVA 复用候选

隔离候选按实际对象身份和布局保留最多三个已归还的 IOVA，
限定 AVC High UHD 的驱动自有 CMA 上传面。命中前核对
DMA-BUF、布局和 fence，每次仍凭 SDK 返回的输入 ID、PTS、
Y/C 地址确认归还。表面退役和编码器清理均经原 VE 与原 GET fd
释放映射。主机回归覆盖 fd 数字复用、命中、淘汰及归还校验失败
后的 UnInit、FREE、Destroy 顺序。提交回归、arm64 `make deb`
和 ABI 对照退出 0，候选包 SHA-256 为
`0345806a238df3a2b340a4345b6f5a881504ed8652a57192fbafdc74d1d6004f`。

163 同一 `gpudf3` boot、SDDM PID 11005、CPU 0–7 和同源
tmpfs 工况，默认包和候选各验 60 包原 PTS/DTS、自然 EOF
及 60/60 帧严格软解。两包的功能码流、六轮无追迹码流和
候选诊断码流均逐字节匹配。无追迹依次运行 A1、B1、B2、A2、
A3、B3，从 FFmpeg 启动计到退出。

| 同批吞吐（fps） | 第 1 轮 | 第 2 轮 | 第 3 轮 | 中位 | 最慢 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 默认包 A | 23.401 | 23.146 | 23.124 | 23.146 | 23.124 |
| 三槽 IOVA 复用候选 B | 24.342 | 24.471 | 24.164 | 24.342 | 24.164 |

候选三对进程墙钟分别减少 99.178、140.304、111.712 ms，
最慢吞吐提高 **4.50%**，仍低于 30 fps。候选诊断实际记录
3 次 GET 和 3 次 FREE，三个地址不同，各用原 fd 在同一
编码器实例销毁前 FREE。板测与逐轮复算退出 0，75 项回包 SHA
匹配，末 IRQ `0/960`，VE 和暂存已清退。候选继续保存在隔离目录。
实板证据见 `.qa/avc-high-uhd-end-phases/hil-compare-1/`
的 `summary.json`、`diag.observe.tsv`、`iova-review.json`
和 `board.log`。

##### AVC High UHD30 压缩输出环同步

三槽 IOVA 复用包单独诊断时，60 次 `GetOneBitstreamFrame` 和
60 次 `FreeOneBitStreamFrame` 分别占 47.213 和 45.043 ms。
其中 **90.033 ms** 落在提交线程对同一个 **8 MiB** 压缩输出环
发出的 120 次 `DMA_BUF_IOCTL_SYNC`（`flags=3`）内。厂商库收到
有效码流段的地址和长度，再找到相应 fd 并同步整个对象。

4 MiB 隔离包在 `VideoEncInit` 前调用 `VENC_IndexParamSetVbvSize`。
实际分配为 4,194,304 B，取还包各执行 60 次，120 次同步全部
成功，同步墙钟降至 **43.108 ms**。SDK 编码调用内另有 60 次
针对该环的同步，合计 **37.814 → 18.380 ms**。两次诊断均核对到
3 次输入 IOVA GET 和 3 次原 fd／同实例 FREE，均在编码器销毁前
释放。编码合同回归和 arm64 `make deb` 均退出 0，动态导出与
链接依赖通过 ABI 对照。4 MiB 包的 SHA-256 为
`9d3e84e65988adac706bfe608018bb6e45129abe8d5fee714e459b1b27d01eab`。

163 在同一 `gpudf3` boot、SDDM PID 17697、CPU 0–7 和同源
tmpfs 下，两包均通过 60 包原 PTS/DTS、自然 EOF 和 **60/60 帧**
严格软解。两包的功能、无追迹和诊断码流逐字节一致。实际
High L5.1、2 IDR＋58 P，媒体时长 2 秒，编码侧包净荷平均和
1 秒滑窗峰值为 **11.517528／14.074952 Mbps**。无追迹按
A1、B1、B2、A2、A3、B3 运行，从原版 FFmpeg 启动计到退出。

| 同批吞吐（fps） | 第 1 轮 | 第 2 轮 | 第 3 轮 | 中位 | 最慢 |
| --- | ---: | ---: | ---: | ---: | ---: |
| IOVA 复用，8 MiB 输出环 A | 24.523 | 24.195 | 24.436 | 24.436 | 24.195 |
| IOVA 复用，4 MiB 输出环 B | 25.037 | 24.755 | 24.964 | 24.964 | 24.755 |

候选三对进程墙钟分别少 50.249、56.094、51.980 ms。最慢吞吐提高
**2.31%**，最慢轮为 2.424 秒，比 30 fps 的两秒预算多 423.801 ms。
本片按 64 B 对齐的累计包长上界为 2,881,216 B。候选保留为隔离包，
另用 180 帧输入验收回绕。板测和复算退出 0，两批分别核对 31 和 75 项回包
SHA，末 IRQ `0/1620`，VE 和暂存已清退。实载库、原始时戳和退出
状态见 `.qa/avc-high-uhd-packet-wait/hil-packet-1/` 和
`.qa/avc-high-uhd-packet-wait/hil-vbv4m-1/` 的 `diag.observe.tsv`、
`packet-review.json`、`summary.json`、`board.log` 和逐轮 `*.clock.json`。

##### AVC High UHD30 长片输出环回绕

将同一 NV12 图样延长至 180 帧，3840×2160p30、6 秒，共 2,239,488,000 B。
两包共用驻留 tmpfs 的输入，SHA-256 为
`b3449abea7e4ef4a60ec7c1c302329c80c96a623aae6945c3ced661f1a6f1034`。
163 同一 boot、SDDM PID 21204、CPU 0–7，原版 FFmpeg 以 `-async_depth 1`
走标准 VA 软件上传。两包各自然 EOF，原 PTS/DTS 为 `i/30`（`i=0…179`），
180 包的长度和 SHA 逐包相同。实际 High L5.1、6 IDR＋174 P，
两包均通过 180/180 帧严格软解。Annex B 共 7,191,827 B，编码侧包净荷
平均／1 秒滑窗峰值为 **9.589103／14.074952 Mbps**。

候选诊断的实际 SDK 净荷为 **7,191,683 B**。4 MiB 环在第 **96** 包
（PTS/DTS `95/30 s`）实际回绕。取包和归还均先从偏移 **4,179,392**
处理 **14,912 B** 至环尾，再从偏移 **0** 处理 **15,824 B**。两段均在
同一 DMA-BUF fd 15 上执行一次成功的 `flags=3` 同步。9,824 条追迹
零丢失，诊断码流与两包的功能轮逐字节一致。

板端通过功能及回绕校验后，按 A1、B1、B2、A2、A3、B3 交错无追迹计时。
六轮各交付 180 帧，码流匹配已严格软解的功能轮。

| 同批吞吐（fps） | 第 1 轮 | 第 2 轮 | 第 3 轮 | 中位 | 最慢 |
| --- | ---: | ---: | ---: | ---: | ---: |
| IOVA 复用，8 MiB 输出环 A | 26.713 | 26.727 | 26.682 | 26.713 | 26.682 |
| IOVA 复用，4 MiB 输出环 B | 27.026 | 27.532 | 27.453 | 27.453 | 27.026 |

候选三对进程墙钟分别少 78.133、197.011、189.548 ms，最慢吞吐提高
**1.29%**。最慢轮为 6.660 秒，比 30 fps 的六秒预算多 **660.218 ms**。
板端退出 0，末 IRQ `0/3240`，VE 和暂存已清退，78 项回包 SHA 匹配。
控制机首次把已下发的验收脚本列为回包必需项，退出 75。修正接收校验后，
原回包复验退出 0。
逐包、回绕和计时证据见 `.qa/avc-high-uhd-packet-wait/wrap/hil-wrap-1/`
的 `function-match.json`、`wrap-review.json`、`summary.json` 和 `board.log`。

##### AVC High UHD30 长片提交与上传分账

复算 4 MiB 候选诊断的 9,824 条单调时钟记录，零丢失。进程墙钟
6,579.316 ms，180 次 `vaEndPicture` 合计 5,678.816 ms。

| 诊断分项 | 墙钟（ms） |
| --- | ---: |
| SDK `VideoEncodeOneFrame` | 5,418.050 |
| 4 MiB 输出环的 543 次 DMA-BUF 同步 | 189.337 |
| 提交窗外的软件上传 | 525.106 |

环同步中有 57.402 ms 嵌在 SDK 编码内，另有取包 68.219 ms、归还
63.523 ms、初始化 0.193 ms。按互斥时间计，扣掉环同步后 SDK 编码
为 **5,360.648 ms**，提交窗其余部分为 **128.832 ms**。

180 次软件上传合计 6,172.942 ms，与提交重叠 5,647.836 ms。提交窗外的
525.106 ms 中，**461.191 ms** 落在上传线程的 `vaUnmapBuffer` 内。
178 次解映射跨越按顺序的上一帧 `vaEndPicture` 返回，返回后的耗时
中位为 **2.551 ms**。`vaMapBuffer2` 返回至 `vaUnmapBuffer` 入口的
复制窗口已有 98.73% 与提交重叠。

`vaUnmapBuffer` 与 `vaEndPicture` 共用驱动锁，锁内执行写入结束同步和
`munmap`。后续单独采集了锁等待、`END|WRITE` 和 `munmap` 时戳。
本轮分账复算见同目录的 `diag-phase-review.json`。

##### AVC High UHD30 CMA 写归还诊断

163 双锁下使用同一 180 帧驻留 tmpfs 的 NV12 输入。隔离诊断包沿用
4 MiB 候选，由原版 FFmpeg 以 `-async_depth 1` 编码。180 个包的原
PTS/DTS 与自然 EOF 均通过，180/180 帧严格软解，整流 SHA-256 与
前次长片相同。驱动日志 360 条、外层探针 9,824 条，均零丢失。
板端与复算退出 0，25 项回包 SHA 匹配，末 IRQ `0/3420`，设备与
暂存均已清退。

按实际 `(dev, ino, size)` 配对写归还与 SDK 输入。三个对象均为
`dev=9`、12,533,760 B，inode 2192、2194、2203 分别用于 62、60、58 帧。
180 次写归还均先于同对象交给 SDK。复用前逐笔核对上一次 SDK 输入归还。

| 写归还阶段 | 调用墙钟合计（ms） | `vaEndPicture` 窗外（ms） | 单次中位（ms） |
| --- | ---: | ---: | ---: |
| 等待公共锁 | 2,737.380 | 8.808 | 15.312 |
| DMA-BUF `END\|WRITE` | 183.593 | 183.593 | 1.015 |
| `munmap` | 290.975 | 290.975 | 1.560 |
| `vaUnmapBuffer` 驱动内合计 | 3,214.948 | 486.377 | 17.924 |

179 对相邻帧使用不同 backing。178 次写归还在上一帧 SDK 编码结束前
已进入，按实际起止时戳计算，可用的上一帧 SDK 窗口中位为 **14.381 ms**。
这 178 个窗口均可容纳实测的 `END|WRITE` 到 `munmap` 返回的完整时长。
在现有公共锁下，两段系统调用都在上一帧 SDK 返回后执行。`munmap` 是
窗外最大的独立分项，后续用隔离包验证按实际 backing 生命周期复用 CPU
映射。

回包在 `.qa/avc-high-uhd-upload-unmap/hil-upload-1/`。`diag.upload.tsv`
记录实际 fd 和时戳，`upload-review.json` 含分对象账本与 179 对窗口，
`diag.software.log` 和 `board.log` 含功能、退出与清退证据。

##### AVC High UHD30 CPU 写映射复用

以 4 MiB 输出环和三槽输入 IOVA 复用包为基线。隔离候选按 `(dev, ino,
size)` 保留每个驱动自有 UHD CMA backing 的空闲写映射。每次写租约
分别执行 `START|WRITE` 和 `END|WRITE`，写归还成功后才提交表面，
backing 退役前解除映射。主机覆盖两次写共用一次 `mmap`、同数字 fd
换对象以及 START 和 `munmap` 失败后的重试。编码合同、17 项提交回归、
arm64 `make deb` 和动态 ABI 对照退出 0。候选包 SHA-256 为
`9e2e84073f45c5299b730312ee17a8219a9ad84362ddbd26bfb81d0408e4766f`。

163 同 boot、SDDM PID 30572、CPU 0–7，沿用 180 帧驻留 tmpfs
输入和原版 FFmpeg `-async_depth 1`。两包各通过 180/180 帧严格软解、
原 PTS/DTS 和自然 EOF，逐包长度及 SHA 一致，整流与已验长片相同。
功能门通过后按 A1、B1、B2、A2、A3、B3 交错运行，六轮各 180 帧，
从启动计到退出。

| 同批无追迹吞吐（fps） | 第 1 轮 | 第 2 轮 | 第 3 轮 | 中位 | 最慢 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 4 MiB 基线 A | 27.273 | 27.184 | 27.419 | 27.273 | 27.184 |
| CPU 映射复用候选 B | 26.973 | 27.068 | 27.263 | 27.068 | 26.973 |

候选三对分别多用 73.529、28.322、37.636 ms，最慢吞吐下降 **0.78%**，
180 帧比 30 fps 的六秒预算多 **673.390 ms**。单独候选审计按实际
inode 2360、2370、2371 对上 67、64、49 次写租约。每个对象只有一次
`mmap`，逐次返回同一指针，180 次 START 和 180 次 END 均成功。
三次 `munmap` 均在各对象最后一次写归还后，退出前全部完成。

板测与逐包、逐对象复算退出 0，76 项回包 SHA 匹配，末 IRQ `0/5040`，
设备和暂存已清退。本轮记为功能通过、吞吐回退的隔离候选。实测时戳、
命令和清退见 `.qa/avc-high-uhd-cpu-map/hil-cpu-map-1/` 的
`cpu-map-review.json`、`diag.observe.tsv`、`summary.json`、`board.log`。

##### AVC High UHD30 CPU 写映射复用分账

复算同 boot、同 SDDM 的两份 180 帧回包。基线 A 的 Rust 明细按实际
`(dev, ino, size)` 直接匹配写归还和 SDK 输入。候选 B 的写对象来自
DMA-BUF fd 的 `fstat`，第 N 次 `vaEndPicture` 和 SDK 编码开始前
都恰有 N 次上传完成，据此对齐 SDK 时窗。逐 AU 配对覆盖 9 种对象
组合，全部组合的写结束同步和 SDK 墙钟均增加，复制窗口均缩短。

| 180 帧的诊断分项（ms） | A | B | B − A |
| --- | ---: | ---: | ---: |
| 上传映射的 `munmap`，含退役 | 290.975 | 8.514 | −282.461 |
| 提交窗外的 CMA `END\|WRITE` | 183.593 | 315.582 | +131.989 |
| 4 MiB 输出环的 543 次同步 | 191.894 | 313.790 | +121.895 |
| SDK 编码扣除环同步 | 5,354.851 | 5,379.633 | +24.783 |
| 提交窗外的复制窗口 | 116.779 | 43.485 | −73.294 |

写结束和输出环同步合计多 **253.884 ms**，占 `munmap` 净节省的
**89.9%**。SDK `VideoEncodeOneFrame` 多 67.554 ms，其中
42.771 ms 为编码内的输出环同步。取包、还包内的环同步另多
79.112 ms。B 的 `START|WRITE` 合计 1.628 ms。A 的 START
位于合计 10.907 ms 的 `vaMapBuffer2` 窗口内。

复制窗口取 `vaMapBuffer2` 返回至 `vaUnmapBuffer` 入口，由
3,014.347 ms 缩至 1,368.631 ms，其中进程提交窗外只减少
73.294 ms。互斥分项回加与两次诊断的进程墙钟一致，分别为
6,738.365 ms 和 6,706.341 ms。A 使用 tee、逐包日志和 Rust
明细，B 使用 H.264 memfd 和映射审计。分账定位到这两次诊断的
同步开销，正式吞吐以同批六轮无追迹结果为准。
逐 AU 和分对象时戳复算见上文回包目录的 `phase-comparison.json`。

##### AVC High UHD30 CPU 写映射复用同探针对照

163 双锁下沿用同一 A/B 包、同一 180 帧驻留 tmpfs 输入和同一审计器，
同 boot、SDDM PID 30572、CPU 0–7，按 A1、B1、B2、A2、A3、B3
交错采集。六轮使用完全相同的原版 FFmpeg argv 和 memfd `pipe:4`，
探针环境一致，仅切换进程私有驱动目录。每轮 180 包自然 EOF，
整流 SHA 与已严格软解的同源 180 帧码流一致。

每轮以 `(dev, ino, size)` 对齐三个实际 CMA 对象的映射、逐帧写同步和
归还。A 每轮 180 次 `mmap` 及 180 次 `munmap`，B 每轮各 3 次，
B 的解除映射均在对应对象最后一次写归还后。每轮 180 对写同步、
4 MiB 输出环 543 次同步，调用均成功。

| 配对 | 窗外 `END\|WRITE` 增量（ms） | 环同步增量（ms） | `munmap` 净节省（ms） | 两项同步抵消比例 |
| --- | ---: | ---: | ---: | ---: |
| 1 | 108.569 | 77.097 | 254.997 | 72.8% |
| 2 | 111.257 | 91.223 | 265.357 | 76.3% |
| 3 | 130.829 | 113.505 | 358.299 | 68.2% |

两项同步在三对中都变长。三个分项合并仍分别省 69.331、62.877 和
113.964 ms。带探针进程的配对墙钟分别减少 200.458、9.611 和
56.288 ms，正式吞吐沿用上一批无追迹 A/B 六轮。板测和复算退出 0，
58 项回包 SHA 匹配，末 IRQ `0/6120`，设备和暂存已清退。
逐对象及配对账本见
`.qa/avc-high-uhd-cpu-map/paired-diag/hil-paired-diag-1/paired-sync-review.json`。

##### AVC High UHD30 写归还锁外重叠

以纯 4 MiB 输出环包为 A。隔离候选 B 在活 UHD CMA 写租约内取得
原 fd、VMA 地址和长度，在公共锁外执行 `END|WRITE` 和 `munmap`，
重取锁并核对同一租约后提交归还结果。`END|WRITE` 与旧 IOVA
`FREE` 共用短锁，`vaTerminate` 等待锁外归还结束。主机夹具验证
公共锁被另一线程持有时两段可以执行，并覆盖归还期间的表面准入、
销毁和失败重试。首轮并行夹具超时，隔离夹具后 18 项提交回归通过。
编码回归、arm64 构建与 ABI/anchor 对照通过。候选包 SHA-256 为
`de4c5b016fbf6355bc3dc5b8fc855bb3c9219edc912d4abc1708cab9f040a47e`。

163 双锁下固定同 boot、SDDM PID 43480、CPU 0–7、同源驻留 tmpfs
的 180 帧输入和原版 FFmpeg `-async_depth 1`。两包各通过
180/180 帧严格软解、原 PTS/DTS 和自然 EOF，逐包长度及 SHA 相同。
六轮无追迹按 A1、B1、B2、A2、A3、B3 运行，各交付同一 180 帧码流，
从 FFmpeg 启动计到退出。

| 同批无追迹吞吐（fps） | 第 1 轮 | 第 2 轮 | 第 3 轮 | 中位 | 最慢 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 纯 4 MiB 基线 A | 27.249 | 27.260 | 27.187 | 27.249 | 27.187 |
| 锁外归还候选 B | 29.592 | 29.428 | 29.775 | 29.592 | 29.428 |

候选三对墙钟分别少 522.943、486.586、575.396 ms，最慢吞吐提高
**8.24%**。最慢轮比 30 fps 的六秒预算多 **116.593 ms**。

单独诊断用真实 IOVA GET 的原 fd 身份、`AddOneInputBuffer` 的 Y/C
和同钟 SDK 起止匹配三个 CMA 对象，分别为 67、60、53 帧。
180 次写同步和 `munmap` 均成功，并在同一对象提交给 SDK 前完成。
其中 **177 帧**的两段都与上一帧不同对象的 SDK 调用实际重叠，
写同步共重叠 **156.861 ms**，`munmap` 共重叠 **260.604 ms**。
13,073 条审计记录零丢失，三个 IOVA 均在原实例销毁前归还。

板测与复算退出 0，76 项回包 SHA 匹配，末 IRQ `0/7740`，
设备与暂存已清退。实际命令、逐帧绑定和时戳见
`.qa/avc-high-uhd-cpu-map/hil-unmap-overlap-1/` 的
`unmap-overlap-review.json`、`diag.observe.tsv`、`summary.json` 和 `board.log`。

##### AVC High UHD30 串行分账与 2 MiB 输出环

锁外归还包的 13,073 条诊断记录零丢失，进程墙钟为 6,149.706 ms。
`VideoEncodeOneFrame` 共 **5,429.713 ms**，其中输出环同步
59.041 ms，扣除后为 **5,370.672 ms**。4 MiB 输出环共 543 次同步，
总计 **187.281 ms**，取包、还包和初始化分别占 66.037、62.087
和 0.116 ms。

进程启动到首次读帧 **203.175 ms**，到首次 SDK 编码 247.132 ms，
其中首次 `vaEndPicture` 到 SDK 编码入口 **12.599 ms**。末次
`vaEndPicture` 返回后还有 **112.679 ms**，`VideoEncDestroy` 占
6.136 ms，其返回后至进程退出 **100.132 ms**。探针在进程退出阶段
写出记录。互斥区间回加与进程墙钟相同，复算见
`.qa/avc-high-uhd-small-vbv/overlap-13073-phases.json`。

本轮选用公开容量参数把输出环设为 **2 MiB**。匹配 SDK 的编码前空闲量
下限为 2 MiB，按 64 B 对齐逐包归还后满足空闲门槛。本片最大 SDK
包为 296,713 B。编码合同、arm64 构建、ABI 和 anchor 对照通过，
隔离包 SHA-256 为
`7cde273c83439bfb2fe788b12a8f46132b89dc6729d0465571b8e4efb2c5cf45`。

163 双锁下沿用同源 180 帧驻留 tmpfs、原版 FFmpeg、CPU 0–7 和
`-async_depth 1`。本批 SDDM PID 为 49626。180 包原 PTS/DTS、
逐包长度与 SHA、自然 EOF 和 180/180 帧严格软解通过。三轮无追迹
均为同一 180 帧码流，从进程启动计到退出。

| 轮次 | 墙钟（s） | 吞吐（fps） |
| --- | ---: | ---: |
| T1 | 6.027695 | 29.862 |
| T2 | 6.036034 | 29.821 |
| T3 | 5.954320 | 30.230 |

三轮中位 **29.862 fps**、最慢 **29.821 fps**，**1/3** 轮达到
30 fps，最慢轮超六秒预算 **36.034 ms**。单独诊断实见 2,097,152 B
输出环，第 **37、96、154** 包各跨环一次，180 次还包成功并在下一次
编码前完成。本轮 547 次环同步共 **88.044 ms**。实板和复算均退出
0，46 项回包 SHA 匹配，末 IRQ `0/8640`，已清退。实际命令、逐包
与回绕证据见 `.qa/avc-high-uhd-small-vbv/hil-2m-1/` 的
`summary.json`、`diag.observe.tsv`、`vbv2m-review.json` 和 `board.log`。

##### AVC High UHD30 首尾计时与单次输入核验

163 双锁下用同一个 2 MiB 包和同一个 memfd 命令补采两轮。轻量
探针记录 913 条，全量探针记录 13,090 条，均零丢失。两轮各交付
180 包并自然 EOF，整流 SHA 与已严格软解的参考流一致。

| 诊断区间（ms） | 轻量探针 | 全量探针 |
| --- | ---: | ---: |
| 审计入口到 `la_preinit` | 145.785 | 146.148 |
| `vaInitialize` | 18.898 | 18.369 |
| 其中驱动初始化 | 10.631 | 10.286 |
| 首次 `VideoEncInit` | 25.674 | 25.598 |
| `VideoEncDestroy` | 5.595 | 5.626 |
| 探针析构输出 | 7.458 | 62.402 |
| 其中逐行序列化 | 3.687 | 29.406 |
| 其中写日志到 tmpfs | 3.444 | 29.752 |

轻量轮启动到首次读帧为 177.573 ms，末次提交到进程退出为
89.236 ms。首尾账本以实际捕到的初始化、编码器销毁和探针输出
边界分账。两轮采集与复算退出 0，28 项回包 SHA 匹配，末 IRQ
`0/9000` 并清退。证据见
`.qa/avc-high-uhd-start-stop/hil-start-stop-1/head-tail-review.json`。

隔离候选将自有 UHD CMA 输入由每帧两次持有与核验合为一次。在打开
编码器前验证配置、实际 DMA-BUF exporter 和范围，持有已核验的
dup fd 与输入描述，提交前在同一 fd 上检查 fence。原包按原合同
校验后发布。主机夹具核到每帧一次 DMA-BUF 类型和 exporter 检查，
也覆盖相同 fd 数字换对象。18 项提交回归、编码回归、arm64 构建和
ABI/anchor 对照通过。候选包 SHA-256 为
`a0eaf32718a8ad171ebed6e980739dbb0a7e6b2aaed8e0cf3a33ae97e8310da8`。

候选验收批为 SDDM PID 56035。沿用同源驻留 tmpfs、CPU 0–7 和
原版 FFmpeg `-async_depth 1`。180 包的长度、SHA、原 PTS/DTS
和自然 EOF 一致，180/180 帧严格软解通过。媒体时长 6 秒，
编码侧包净荷平均／1 秒滑窗峰值为 **9.589103／14.074952 Mbps**。

| 无追迹轮次 | 180 帧进程墙钟（s） | 吞吐（fps） |
| --- | ---: | ---: |
| T1 | 5.964880 | 30.177 |
| T2 | 5.976910 | 30.116 |
| T3 | 5.953155 | 30.236 |

三轮均在六秒内，最慢轮余 **23.090 ms**，中位 **30.177 fps**。
板测与复算退出 0，38 项回包 SHA 匹配，末 IRQ `0/9720`，
设备和暂存已清退。逐包与计时证据见
`.qa/avc-high-uhd-small-vbv/hil-single-hold-1/` 的
`six-second-review.json`、`summary.json` 和 `board.log`。

##### AVC UHD30 首轮慢点分段复测

163 双锁下复用隔离包 `a0eaf327…`、原 VA1 参数、同源 180 帧
驻留 tmpfs 与 memfd 输出。SDDM PID 为 `104292`。批内首次编码
和两轮后续对照使用同一轻量探针 `9d87257d…`。各轮自然 EOF，
记录 180 次软件上传、VA 提交、SDK 编码和写包。三份 Annex B
与已严格软解的参考流 `82020e58…` 逐字节一致。

| 进程分段（ms） | 首轮 | 第 2 轮 | 第 3 轮 |
| --- | ---: | ---: | ---: |
| 启动到首次读帧 | 218.862 | 184.083 | 204.317 |
| 首次读帧到末次 `vaEndPicture` 返回 | 5,858.930 | 5,746.935 | 5,723.653 |
| 末次提交返回到进程退出 | 92.656 | 102.075 | 95.934 |
| 合计 | **6,170.449** | **6,033.093** | **6,023.904** |

启动段的 `vaInitialize` 分别为 19.138、19.183、18.648 ms，
其内的驱动初始化为 10.865、10.894、10.523 ms。中段首次 VA 提交
内的编码器创建与初始化为 37.708、18.711、31.603 ms。

| 调用分账（ms） | 首轮 | 第 2 轮 | 第 3 轮 |
| --- | ---: | ---: | ---: |
| 上传调用区间并集 | 5,731.603 | 5,660.277 | 5,631.851 |
| 其中在 VA 提交窗外的上传 | 123.537 | 133.793 | 68.741 |
| VE2 的 180 次 `VideoEncodeOneFrame` 区间并集 | 5,446.336 | 5,401.198 | 5,418.258 |
| 编码器送空帧到取包返回 EOF | 0.013000 | 0.013167 | 0.013250 |
| 探针析构输出 | 7.383 | 7.932 | 8.797 |

首轮比第 3 轮多 **146.545 ms**，其中首读至末次提交多 **135.277 ms**。
该段的三个主要增量为提交窗外上传 **54.797 ms**、独占读帧
**40.724 ms**、SDK 编码 **28.079 ms**。首轮中段比第 2 轮多
111.995 ms，独占读帧和 SDK 编码分别多 48.628 和 45.138 ms。

本批最长为 **6.170 s**。历史 **7.132 s** 样本在启动后
**256.322 ms** 的快照中，VA 相关映射仍止于 libva。该样本各阶段
的耗时归因待抓到同量级慢轮。

板测与复算退出 0，每轮 913 条追迹零丢失、VE2 IRQ 增加 180。
39 项回包 SHA 匹配，末 IRQ `0/13500`，已清退。见
`.qa/avc-high-uhd-start-stop/first-round/` 的 `hil-first-1.command`、
`review-first-1.command`、`first-round-review.json` 和 `hil-first-1/board.log`。

###### 独立批次首轮的 300 ms 采样

163 双锁下沿用同一 VA 包、同源 180 帧、memfd 和轻量探针。
四个批次各重新暂存，只采首轮，boot 与 SDDM PID `112827` 一致。
约每 20 ms 检查一次可见进展，首输出前看 FFmpeg 日志增长，之后
看 memfd 字节增长。达到 300 ms 阈值时读取线程的 `stat`、`wchan`
和 `syscall`，用同一单调时钟对齐分段追迹。

| 批次首轮 | 启动至首读（ms） | 首读至末次 VA 提交返回（ms） | 末次提交返回至退出（ms） | 墙钟（s） |
| --- | ---: | ---: | ---: | ---: |
| 1 | 365.063 | 6,073.098 | 107.510 | **6.545670** |
| 2 | 200.931 | 5,724.780 | 97.169 | 6.022881 |
| 3 | 211.246 | 5,765.201 | 87.298 | 6.063745 |
| 4 | 179.452 | 5,786.621 | 107.839 | 6.073912 |

第 1 批在启动后 **306.276 ms** 触发一次线程采样。
`la_preinit` 已在 **304.907 ms** 返回，`vaInitialize` 在
**308.844 ms** 开始，采样至 **309.795 ms** 结束。唯一读到的
线程为 FFmpeg 主线程，状态 `R`、`wchan=0`、`syscall=running`。
采样期间日志从 0 增至 325 B，memfd 仍为 0 B。

第 1 批比最快的第 2 批多 **522.790 ms**。启动段多
**164.131 ms**，其中审计入口至 `la_preinit` 从 **167.143 ms**
增至 **302.248 ms**。首读至末次提交多 **348.318 ms**，
其中 SDK 编码调用累计多 **218.316 ms**。首输出之后四批均为
0 次触发，最长可见间隔 **96.516 ms**。历史 **7.132 s** 样本的
阻塞阶段仍待同量级现场。

四批均自然 EOF，保存的 180 包与已严格软解的参考流逐字节一致。
板测和复算均退出 0，96 项回包 SHA 匹配，末 IRQ `0/14220`，
设备和暂存已清退。见 `.qa/avc-high-uhd-start-stop/first-round/stall-watch/`
的 `stall-review.json`、`review-stalls.command` 和各批的
`D1.wait.json`、`D1.observe.tsv`、`board.log`。

###### 启动后 200 ms 固定采样

沿用同包、同源 180 帧、memfd 和轻量探针，在 163 双锁下采集
四个独立批次的首轮。四批同 boot，SDDM PID 为 `129788`。
以 `Popen` 前的单调时钟记录点为零，在 200 ms 定时读取主线程的
`stat`、`wchan`、`syscall`、`schedstat`，随后读取 `/proc/<pid>/maps`。
表内各调用按入口时刻列出。

| 批次 | 主线程读取开始（ms） | 线程状态 | CPU／运行队列等待（ms） | 时间片数 | `la_version`（ms） | `la_preinit`（ms） | 首个 `vaEndPicture`（ms） |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 200.112 | `R` | 194.053／3.367 | 41 | 2.222 | 180.285 | 288.070 |
| 2 | 200.889 | `S`，`futex_wait_queue` | 177.918／1.725 | 13 | 1.086 | 147.387 | 215.413 |
| 3 | 200.306 | `R` | 189.796／9.794 | 37 | 2.574 | 176.420 | 261.822 |
| 4 | 201.034 | `S`，`futex_wait_queue` | 175.227／2.218 | 21 | 1.101 | 145.602 | 213.771 |

第 1、3 批的主线程读取窗口分别为 **200.112–200.794 ms** 和
**200.306–200.848 ms**，均落在 `__vaDriverInit_1_22` 调用内。
两批均读到 `wchan=0`、`syscall=running`。第 2、4 批采到
`futex_wait_queue`，时序均在首读之后、首次 `vaEndPicture` 之前。
四份 maps 均见 `libva`、`cedarc_rs_drv_video.so` 和 `libvencoder.so`，
读取分别于 202.560、208.384、202.087、206.648 ms 结束。

四批墙钟为 **6.615／6.127／6.145／6.011 s**，均自然 EOF，码流
逐字节匹配已严格软解的 180 包参考流。最长批次比最快批次多
**604.596 ms**，其中首读至末次 VA 提交返回多 **543.951 ms**。
四批 300 ms 等待采样共 0 次触发，历史 **7.132 s** 样本仍缺现场。

板测与复算均退出 0，96 项回包 SHA 匹配，末 IRQ `0/14940`，
设备及暂存已清退。见 `.qa/avc-high-uhd-start-stop/first-round/stall-watch/`
的 `startup200-review.json`、`review-start200.command` 和
`hil-start200-{1,2,3,4}/` 中的 `D1.wait.json`、`D1.maps.log`、
`D1.observe.tsv`。

###### 启动后三个时点的固定采样

163 双锁下复用同一 VA 包、同源 180 帧、memfd 和轻量探针，
在同 boot、SDDM PID `139322` 下采集四个独立批次的首轮。
以 `Popen` 前的单调时钟为零，在 100、200、300 ms 读取主线程，
随后读取各时点的原始 maps。实际主线程读取比目标晚 0.175–1.083 ms。
表中快照列为线程状态和 `schedstat` 累计 CPU／运行队列等待，单位 ms。

| 批次 | 100 ms | 200 ms | 300 ms | `la_preinit` 入口（ms） | 首个 `vaEndPicture` 入口（ms） | 诊断墙钟（s） |
| --- | --- | --- | --- | ---: | ---: | ---: |
| 1 | `R` 82.627／3.448 | `R` 179.683／7.019 | `R` 274.027／11.352 | 266.789 | 406.316 | 6.433952 |
| 2 | `R` 95.084／3.793 | `R` 194.991／3.803 | `S` 213.605／3.869 | 184.397 | 249.354 | 6.053203 |
| 3 | `R` 96.025／1.843 | `S` 174.650／2.044 | `S` 174.650／2.044 | 145.251 | 212.193 | 5.990370 |
| 4 | `R` 95.291／4.747 | `R` 194.526／5.332 | `S` 200.794／5.332 | 173.867 | 239.072 | 6.051935 |

四批 100 ms 快照均在 `la_version` 返回之后、`la_preinit` 之前，
maps 已见 `libva`。第 2–4 批在 200 ms 的 maps 已见 VA 驱动和
`libvencoder`。其中第 2 批的主线程读取落在驱动初始化内，
第 3 批在首读后、首个 `vaEndPicture` 前采到 `futex_wait_queue`，
第 4 批的读取在 `vaInitialize` 返回与首读之间。第 2–4 批的
300 ms 主线程均在首次 VA 提交开始后读到 `futex_wait_queue`。

第 1 批 200 ms 的 maps 已见 `libva`。VA 驱动和 `libvencoder`
最早在该批 300 ms 的 maps 中读到。两个时点之间，主线程累计 CPU 增加
**94.344 ms**，运行队列等待增加 **4.333 ms**。300 ms 的主线程
采样落在 `vaInitialize` 返回（295.549 ms）和首读（307.747 ms）之间。
该批比最快的第 3 批多 **443.583 ms**，启动至首读、首读至末次 VA
提交返回、末次提交返回至退出分别多 **130.416／300.226／12.941 ms**。
主段增加主要见于
提交窗外上传（119.767 ms）、SDK 编码（99.550 ms）和独占读帧（51.472 ms）。

四批均自然 EOF，各 180 包逐字节匹配已严格软解的参考流。300 ms
无进展采样触发 0 次，首输出后的最长可见间隔为 **100.050 ms**。
历史 **7.132 s** 样本仍缺同轮调度统计和分段追迹。板测与复算均退出
0，108 项回包 SHA 匹配，末 IRQ `0/15660`，设备和暂存已清退。
见 `.qa/avc-high-uhd-start-stop/first-round/stall-watch/` 的
`startup-series-review.json`、`review-startseries.command` 和
`hil-startseries-{1,2,3,4}/` 中的 `D1.wait.json`、`D1.maps-*.log`、
`D1.observe.tsv`。

### 原装 OMX AVC High UHD30 同源功能预验

163 双锁下沿用已验 VA 的 180 帧紧密 NV12，输入 2,239,488,000 B，
SHA-256 为 `b3449abea7e4ef4a60ec7c1c302329c80c96a623aae6945c3ced661f1a6f1034`。
原装 GStreamer 1.26.2 实载 `libgstomx-allwinner.so` `f3fa63a0…`、
`libOmxCore.so` `a2976045…` 和 `libOmxVenc.so` `77aa399a…`，
均在同一加载命名空间。私有配置与 `/etc/xdg/gstomx-allwinner.conf`
逐字节相同。`omxh264videoenc` 请求 High、恒定码率 8 Mbps、
`interval-intraframes=29`，实际 level 从 SPS 读取。

| 验收项 | 实际结果 |
| --- | --- |
| 输入 | 180/180 帧 tight NV12，像素 SHA 与 VA 同源。日志记录 180 次各 12,441,600 B 的组件输入拷贝。 |
| 码流 | 实际 High L5.1、3840×2160 可见／编码、8-bit 4:2:0、CABAC、8×8、单片，6 IDR＋173 P。 |
| 原 PTS/DTS | 已交付的 179 包逐包等于对应输入 PTS，DTS 等于 PTS。末包为 `5933333274 ns`，缺原输入第 180 帧的 `5966666607 ns`。 |
| 自然 EOF 与交付 | 收到自然 EOS 并回到 NULL，进程退出 0，VE0／VE2 为 +0／+180，appsink **179/180**。 |
| 严格软解 | 已保存的 179 包严格软解 **179/179**。 |
| 实际包净荷 | 9,168,231 B，按已交付媒体时长约 5.967 s 计平均 **12.292600 Mbps**，按原 PTS 计一秒滑窗峰值 **14.260744 Mbps**。 |

本次第 180 帧交付缺失，完整功能门未通过。功能轮包含输入逐帧
读取、哈希和 appsink 包记录。VA 的三轮是无追迹 memfd 输出，
从原版 FFmpeg 启动计至退出。此次功能回包因此暂不具备同口径
吞吐比较条件。

采集和独立 CPU 复算退出 0，25 项回包 SHA 匹配，末 IRQ
`0/9900`，设备与暂存已清退。逐包、实载库和清退证据见
`.qa/avc-uhd30-stock-omx/hil-omx-1/` 的 `quality.json`、
`omx-packets.jsonl`、`omx-runtime.json` 和 `board.log`。

#### 末帧回调迟于输出端口 EOS

163 双锁补采一轮，沿用同源输入、采集脚本、原装库和配置，仅加
`OMX_API_TRACE:7`。180 帧提交均返回 0，`EmptyBufferDone` 逐帧对上
原 PTS 和输入缓冲头。第 180 帧的 `5966666607 ns` 对应 OMX 的
`5966666 µs`。

| 事件 | GStreamer 进程相对时刻（s） | 实测 |
| --- | ---: | --- |
| 第 180 帧 `EmptyThisBuffer` | 8.740145857 | 12,441,600 B，输入缓冲头 `0x31bb9458`，返回 0 |
| 空 EOS `EmptyThisBuffer` | 8.740280565 | 0 B，`eos`，返回 0 |
| 第 180 帧 `EmptyBufferDone` | 8.750504054 | 同一输入缓冲头和 PTS |
| OMX port 1 `EventBufferFlag` | 8.752901884 | `eos` |
| GStreamer 从 port 1 取缓冲 | 8.753499800 | 返回 EOS，缓冲为空 |
| GStreamer 输出循环 `Drained` | 8.753544634 | 结束输出排空 |
| GStreamer `Drained component` | 8.753621800 | 排空返回 |
| `SendCommand(Flush, port 0)` | 8.754477466 | 开始清退输入端口 |
| 第 180 帧 `FillBufferDone` | 8.786428346 | 44,338 B，`end-of-frame`，输出缓冲头 `0x31b9d068` 对上此前的空 `FillThisBuffer` |

末包回调比 port 1 EOS 晚 **33.526 ms**，比 `Drained component`
晚 **32.807 ms**，落在 port 0 Flush 开始和完成之间。此时
GStreamer 已结束输出排空，appsink 仅收到前 **179/180** 包。
保存流 SHA 与功能轮相同，严格软解 **179/179**。
完整交付仍是同口径吞吐对照的前提。

板测及回调复算退出 0，25 项回包 SHA 匹配，VE0／VE2 IRQ
增加 0／180，末 IRQ `0/10080`，设备与暂存已清退。
命令和复算见 `.qa/avc-uhd30-stock-omx/eos/` 的 `hil.command`、
`callbacks.json`，原始 `omx.log`、`omx-packets.jsonl` 和
`board.log` 位于其 `hil-eos-1/` 子目录。

#### 私有 EOS 宽限排空对照

同一 boot 下复用原来的 180 帧输入、采集脚本和编码参数，SDDM PID
为 `62000`。只在 tmpfs 私有 `gstomx.conf` 的两个 `[omxh264videoenc]`
条目中追加内建 `signals-premature-eos`，实际配置 SHA-256 为
`520a250845c4e20eb8ac9191e4d0fea7292cde13a3fb70633f927763809555c2`。
实载插件、`libOmxCore.so`、`libOmxVenc.so` 和编码 SDK 与上轮
路径和 SHA 一致，`Using hack` 日志确认 AVC 编码器启用了宽限。

| 事件 | GStreamer 进程相对时刻（s） |
| --- | ---: |
| 自然 EOF 后提交空 EOS 输入缓冲 | 8.240718471 |
| OMX port 1 通知 EOS | 8.260981915 |
| 待取队列为空，启动 33 ms 宽限 | 8.282174066 |
| 第 180 帧 `FillBufferDone`，44,338 B | 8.294831431 |
| 输出循环取到空 EOS 缓冲并处理 `eos` | 8.298887345 |
| `Drained component` | 8.300311844 |
| `SendCommand(Flush, port 0)` | 8.300912052 |

末包回调晚于 port 1 EOS **33.850 ms**。等待从队列空时开始，
距端口通知已经过 **21.192 ms**。末包在等待启动后 **12.657 ms**
回调，早于 port 0 Flush 命令 **6.081 ms**，并在排空结束前
交付 appsink。空 EOS 缓冲由同一输出循环随后取出。

appsink 交付 **180/180 包**，前 179 包与默认配置追迹轮逐字节
一致。180 包原 PTS/DTS 逐项等于输入，末包 PTS/DTS 均为
`5966666607 ns`。全片严格软解 **180/180**，实际 High L5.1、
3840×2160、8-bit 4:2:0、6 IDR＋174 P，GOP30。6 秒媒体时长内
平均／一秒滑窗峰值为 **12.283425／14.260744 Mbps**。本轮通过
带追迹 appsink 工况的完整交付验收。

板测、软解与回调复算退出 0，28 项回包 SHA 匹配。末 IRQ
`0/10260`，设备与暂存已清退。见
`.qa/avc-uhd30-stock-omx/eos/grace/` 的 `hil.command`、`callbacks.json`
及 `hil-grace-1/` 的配置变更、`omx.log`、`quality.json` 和 `board.log`。

#### VA 与原装 OMX 私有宽限无追迹对照

163 双锁下同一 boot、SDDM PID `66100`、CPU 0–7。两路使用同一份
180 帧驻留 tmpfs 的紧密 NV12，均请求 High、CBR 8 Mbps 和 GOP30。
VA 使用隔离包 `a0eaf327…`、原版 FFmpeg 和 `-async_depth 1`。
OMX 使用原版 `gst-launch-1.0`、`omxh264videoenc` 和已验的
私有宽限配置 `520a2508…`。两路均自然 EOF，分别经 `pipe:4`
和 `fdsink fd=4 sync=false` 向继承的 memfd 写裸 Annex B。

顺序为 VA1、OMX1、OMX2、VA2、VA3、OMX3。进程墙钟从启动调用前
计至 `wait4` 返回，包含输入搬运、实际编码、内存输出和排空。
样片准备、memfd 读回和严格软解均在窗外。stdout/stderr 写入私有
tmpfs，OMX SDK 自身每轮输出约 10.19–10.55 MB 日志。

| 轮次 | VA 墙钟（s） | VA 180 帧吞吐（fps） | OMX 墙钟（s） | OMX 实交 |
| --- | ---: | ---: | ---: | ---: |
| 1 | 6.002674 | 29.987 | 5.878946 | 176/180 |
| 2 | 6.005666 | 29.972 | 5.854707 | 176/180 |
| 3 | 6.029636 | 29.853 | 5.935026 | 176/180 |

VA 三轮均严格软解 **180/180**，逐字节匹配此前通过原 PTS/DTS
验收的功能流。中位／最慢为 **29.972／29.853 fps**，本批 0/3
达到六秒预算，最慢轮超 **29.636 ms**。

OMX 三轮均收到自然 EOS 并退出 0，每轮 VE2 IRQ 增量为 180。
留存码流均为同一个 **176 AU**、9,028,509 B 的 Annex B 前缀，
逐包字节对上带追迹功能轮的前 176 包。缺第 177–180 帧，
对应功能账本 PTS 从 `5866666608 ns` 至 `5966666607 ns`。
三份前缀严格软解均为 **176/176**。OMX 完整交付有效轮次为 0/3，
这里只记录实际墙钟。

实际码流均为 High L5.1、3840×2160、8-bit 4:2:0、单片。
VA 为 6 IDR＋174 P，OMX 留存前缀为 6 IDR＋170 P。画质按帧序
与同源可见 Y/U/V 比较，报各自实际交付范围。

| 路径与范围 | 平均／1 秒峰值（Mbps） | Y／U／V PSNR（dB） |
| --- | ---: | ---: |
| VA 全 180 帧 | 9.589103／14.074952 | 27.090／34.787／34.594 |
| OMX 前 176 帧 | 12.311603／14.260744 | 26.748／37.143／36.345 |

板测退出 0，逐轮验收因 OMX 缺尾退出 1。60 项回包 SHA 匹配，
末 IRQ `0/11340`，设备及暂存已清退。证据见
`.qa/avc-uhd30-stock-omx/eos/grace/paired/` 下的
`hil-paired-2.command`、`paired-review.json` 和
`hil-paired-2/summary.json`、`*.clock.json`、`board.log`。

#### 原版 gst-launch 尾四包追迹

163 双锁下沿用上述 `gst-launch-1.0` 参数、私有 EOS 宽限和 memfd
输出，单独采集 OMX API、端口和编码排空日志。保存码流仍为
9,028,509 B、176 AU，与无追迹三轮的 Annex B 逐字节一致，严格
软解 **176/176**。180 个数据 `EmptyThisBuffer` 均返回 0。末四帧
均按 OMX PTS 和输入缓冲头对上 `EmptyBufferDone`。

port 1 在 `5.671232521 s` 发出 EOS。空 EOS 输入缓冲在
`5.671577729 s` 归还。输出队列为空，GStreamer 在 `5.671660604 s`
记录 `waiting for 33000us`。同一线程 **30.167 µs** 后记录
`signalled EOS`，**63.375 µs** 后取缓冲返回 `(nil)`。编码
排空于 `5.671923645 s` 结束，随后依次发送 port 0 和 port 1 Flush。
时刻来自同一进程的 GStreamer 日志。

| 源帧 | OMX PTS（µs） | 输入归还时刻（s） | 非空输出回调和交付 |
| --- | ---: | ---: | --- |
| 177 | 5866666 | 5.578418059 | 47,713 B，晚于 port 0 Flush 命令 **111.474 ms**，未被输出循环取走 |
| 178 | 5899999 | 5.609923115 | 44,637 B，晚于 port 1 Flush 命令 **0.600 ms**，未被输出循环取走 |
| 179 | 5933333 | 5.639764298 | 到组件进入 `Loaded` 仍未见匹配的非空 `FillBufferDone` |
| 180 | 5966666 | 5.671005646 | 到组件进入 `Loaded` 仍未见匹配的非空 `FillBufferDone` |

port 1 Flush 中另外两个输出缓冲以 0 B 归还。
板测及复算退出 0，26 项回包 SHA 匹配，末 IRQ
`0/11520`，设备与暂存已清退。命令与复算见
`.qa/avc-uhd30-stock-omx/eos/grace/paired/tail-trace/` 的
`hil-tail-1.command`、`tail-review.json`。原始回调见
`hil-tail-1/OMX1.trace.log`。

##### 33 ms 宽限的返回值与待处理消息

在同一 boot 下用 GDB 硬件断点读取等待分支和实际返回值。
核实子进程实收原版 `gst-launch-1.0` 参数及 memfd fd 4，实载
`libgstomx-allwinner.so` SHA 为 `f3fa63a0…`。断点按该二进制的
ELF 地址布置，输出线程在 `0xae48` 的判空返回值为 `0`。
port 1 已置 EOS，待取输出缓冲数为 0，共享消息队列有一条消息。

这条消息是 port 0 的 `EmptyBufferDone`，类型为 `6`，数据长度
`0 B`，OMX 时间戳 `5999999 µs`。OMX 缓冲头 `0xaaaaf4d09320` 与
该轮空 EOS 输入的提交和归还日志一致。队列已有消息使分支跳过
`g_cond_wait_until`，在 `0xae74` 读到等待函数的返回寄存器 `w0=1`。
调用方处理输入归还后，port 1 待取队列仍为空，随后取缓冲返回 `(nil)`、
`GST_OMX_ACQUIRE_BUFFER_EOS`，结束排空。上一轮的 **30.167 µs**
为无断点时从等待请求到报告 EOS 的日志间隔。

本轮仍交付 **176/180**，Annex B 与无追迹轮逐字节一致，严格软解
**176/176**。板测、GDB 子进程和复算均退出 0，29 项回包 SHA 匹配，
末 IRQ `0/11700`，设备及暂存已清退。探针原始记录为
`tail-trace/wait-return/hil-wait-2/wait-probe.jsonl`，同目录
`OMX1.trace.log` 第 5645、5668、5672–5674 行记录对应时序。

##### 自然 EOS 后等齐尾包再 Flush

163 双锁下沿用同源 180 帧和原版 `gst-launch` 的 memfd 管线。
实载原装插件、OMX Core、AVC 组件和编码 SDK，SHA 均与上轮一致。
进程私有转发库收到组件的 port 1 EOS 时，已转交 176 个画面包。
转发库暂存这条真实 EOS 通知，继续转交非空 `FillBufferDone`，
以收齐 180 个唯一画面包或距首次 EOS 500 ms 为释放条件。

| 源帧 | OMX PTS（µs） | 包长度（B） | 组件报 EOS 至非空回调（ms） |
| --- | ---: | ---: | ---: |
| 177 | 5866666 | 47,713 | 114.455 |
| 178 | 5899999 | 44,637 | 116.307 |
| 179 | 5933333 | 47,372 | 118.004 |
| 180 | 5966666 | 44,338 | 119.712 |

转发库在组件报 EOS 后 **119.885 ms** 因收齐 180 包而开始释放 EOS。
GStreamer 按缓冲头取到并处理末四包，第 180 包处理日志早于
首次 port 0 Flush 命令 **2.870 ms**。memfd 保存 **180/180** 包，
共 9,212,569 B。逐包长度和 SHA 均与此前完整功能轮匹配，
全片严格软解 **180/180**。

板测和复算均退出 0，回调记录丢失为 0，30 项回包 SHA 匹配。
末 IRQ `0/11880`，设备及暂存已清退。命令和复算见
`tail-trace/deadline/` 的 `hil-deadline-1.command`、`deadline-review.json`。
回调和 Flush 的原始记录位于 `hil-deadline-1/` 的 `drain-core.tsv`
和 `OMX1.trace.log`。

#### VA 与 OMX 有界排空无追迹配对

163 双锁下使用同一启动、SDDM PID `97615`、CPU 0–7 和同源驻留
tmpfs 的 180 帧紧密 NV12。VA 沿用隔离包 `a0eaf327…` 与原版
FFmpeg `-async_depth 1`。OMX 沿用原版 `gst-launch-1.0` 和
500 ms 排空策略，私有转发库 `14f9093d…` 编译时关闭回调记录。
两路关闭诊断追迹，按 VA1、OMX1、OMX2、VA2、VA3、OMX3 顺序，
从 `Popen` 前计至 `wait4` 返回，裸 Annex B 输出到继承的 memfd。

| 轮次 | VA 墙钟（s） | VA（fps） | OMX 墙钟（s） | OMX（fps） |
| --- | ---: | ---: | ---: | ---: |
| 1 | 7.131585 | 25.240 | 6.339296 | 28.394 |
| 2 | 6.056238 | 29.721 | 6.003982 | 29.980 |
| 3 | 6.028234 | 29.859 | 5.960620 | 30.198 |
| 中位 | 6.056238 | **29.721** | 6.003982 | **29.980** |
| 最慢 | 7.131585 | **25.240** | 6.339296 | **28.394** |

两路各三轮均自然结束，逐轮交付 **180/180** 并严格软解。
每一路的三份 Annex B 均逐字节匹配各自的完整功能流和逐包账本。
实际均为 High L5.1、3840×2160、8-bit 4:2:0、单片，
6 IDR＋174 P。六秒内完成，VA 为 **0/3**，OMX 为 **1/3**。
这些吞吐对应两路分别实测的码率与画质。

| 路径 | 平均／1 秒峰值（Mbps） | 全片 Y／U／V PSNR（dB） |
| --- | ---: | ---: |
| VA | 9.589103／14.074952 | 27.090／34.787／34.594 |
| OMX | 12.283425／14.260744 | 26.747／37.133／36.329 |

两路由父进程在约 250 ms 各读取一次库映射。首对快照分别采到
libva 和原装 GstOMX 插件，后续驱动和组件的初始化由各自进程日志
确认。其余四轮快照覆盖已核定路径。OMX 每轮默认 SDK 日志约
10.36–10.80 MB，写入私有 tmpfs。

板测与复算均退出 0，每轮 VE2 IRQ 增加 180，68 项回包 SHA 匹配，
末 IRQ `0/12960`，设备及暂存已清退。见 `tail-trace/deadline/paired-quiet/`
下的 `hil-quiet-1.command`、`verify-quiet-1.command`、`paired-review.json`
和 `hil-quiet-1/board.log`。六个 `*.clock.json` 保留实际命令、环境
及进程起止时戳。

#### VA 与 OMX 配对复测：新启动上的六轮

板在两次配对之间重启，新 boot 为 `da73b3b1…`，SDDM PID `17321`。
内核映像和 VE 模块 SHA 与上一批一致，分别为 `5f14946c…` 和
`c2f1ceef…`。沿用同包、同源 180 帧、CPU 0–7、原版 FFmpeg
`-async_depth 1`、原版 `gst-launch-1.0` 和 500 ms 排空策略，仍按
VA1、OMX1、OMX2、VA2、VA3、OMX3 顺序，关闭诊断追迹，从
`Popen` 前计至 `wait4` 返回。

| 轮次 | VA 墙钟（s） | VA（fps） | OMX 墙钟（s） | OMX（fps） |
| --- | ---: | ---: | ---: | ---: |
| 1 | 6.044307 | 29.780 | 5.977672 | 30.112 |
| 2 | 5.985343 | 30.073 | 5.952397 | 30.240 |
| 3 | 5.983243 | 30.084 | 5.947688 | 30.264 |
| 中位 | 5.985343 | **30.073** | 5.952397 | **30.240** |
| 最慢 | 6.044307 | **29.780** | 5.977672 | **30.112** |

六轮均自然结束，各交付 180/180 并严格软解 180/180。每路三份
Annex B 逐字节匹配各自的完整功能流；原 PTS/DTS、High L5.1、
8-bit 4:2:0、单片和 6 IDR＋174 P 与上一批相同。VA 本轮 **2/3**、
OMX **3/3** 在六秒内。最慢轮相差 **0.332 fps**，中位相差
**0.166 fps**。

上一批首轮的 7.132 s 本轮未复现。其进程 `ru_utime` 为
**2.146 s**，本轮首轮为 **1.495 s**，其余 VA 轮为
1.483–1.546 s；两批各轮 `ru_stime` 为 **4.306–4.382 s**。上一批
首轮的用户态 CPU 多约 **0.651 s**，而系统态与快轮相当。本轮
首轮的 CPU 组成与后续轮一致，支持慢轮来自 CPU 侧抖动，而非
VE/SDK 阻塞。本批首轮在约 **253.898 ms** 的 maps 已见 VA 驱动和
`libvencoder`；上一批首轮在 **256.322 ms** 尚未见驱动。

板测与复核均退出 0，六轮全部通过功能门，每轮 VE2 IRQ +180，
末 IRQ `0/1080`，设备及暂存已清退。见 `paired-quiet/` 的
`hil-quiet-2.command`、`verify-quiet-2.command`、`paired-review-2.json`
和 `hil-quiet-2/board.log`。

#### 配对 VA 追迹与 VE2 锁外编码解锁

同 boot `da73b3b1…`（SDDM PID `25429`）下，对 `a0eaf327…` 的六轮配对
（VA1、OMX1、OMX2、VA2、VA3、OMX3）中三轮 VA 挂接 100/200/300 ms
三点采样（`d12884e1…`）与轻量边缘探针（`9d87257d…`），OMX 保持无追迹。
三轮 VA 诊断墙钟为 **6.077768／6.029290／6.010748 s**（913 条零丢失、
0 次 watchdog 触发、`ru_majflt=0`），同批 OMX 为 **5.934395／5.983117／
5.956907 s**，六轮均严格软解 180/180 并匹配参考 Annex B。逐帧对齐表明
180 次 `VideoEncodeOneFrame` 稳定在 **5,403.78–5,409.25 ms**；VA1 慢于
VA3 的 **67.020 ms** 中 **52.659 ms** 来自 `upload_outside_va_end`
（VA1/VA2/VA3 为 **112.946／119.979／60.287 ms**）。每当 `hwupload`
比上一帧 `vaEndPicture` 晚 ≥0.12 ms 进入，其 `vaDeriveImage`／
`vaMapBuffer2` 便阻塞在驱动全局 `LOCK` 上直至约 30.2 ms 的 VE2 编码返回，
再串行执行约 16.5 ms 上传，单次失速 **17–19 ms**（VA1 3 次、VA2 5 次）。
板测与复核退出 0，84 项回包 SHA 匹配，末 IRQ `0/2160`，已清退。见
`tail-trace/deadline/paired-va-trace/` 的 `hil-va-trace-1/` 和
`va-trace-review-1.json`。

候选修改在已校验的自有 UHD CMA 输入提交路径（`submit_owned_uhd_with`）中
仅跨 VE2 编码与取包释放全局 `LOCK`，同步置位 `encoder_in_flight`、
`recon.constructing`／`recon.bound` 及 `coded.encoding` 以拒绝并发冲突操作并
令 `sync`/`destroy`/`terminate` 等待 `ENCODE_DONE`。首版隔离包 `6fec4c75…`
（`hil-unlock-1`，SDDM PID `41043`，末 IRQ `0/2714`）未对 `vaDestroyImage`
限速，`hwupload`（约 16.5 ms）快于 VE2（约 30.2 ms）使 FFmpeg 动态表面池在第
4–5 帧申请第 5 块 12.53 MiB CMA 缓冲，超出 54.5 MiB 可用 CMA，三轮 VA 均以
`VA_STATUS_ERROR_ALLOCATION_FAILED`（`rc=251`）中止，同批 OMX 3/3 正常完成。

第二版在 `vaDestroyImage` 释放自有 UHD 上传租约时等待在飞 VE2 帧完成（仍映射
图像立即返回 `BUSY`），并将 `notify_encoder_done()` 置于原包校验、发布与提交
之后。由此 `vaDeriveImage`、`vaMapBuffer2`、拷贝与锁外 `vaUnmapBuffer` 与
VE2 完全并发，动态池稳定在 ≤3 个 CMA 对象（37.6 MiB）且保持 3 槽 IOVA 全命中。
19 项提交回归与编码合同回归通过；将该栈合入主工作区后，`make deb` 生成的 arm64
主包与隔离包逐字节一致，SHA-256 均为
`8be1d937ddbc3e9d613945ae565dd1cf1e4199e64fd0bd78c3354ab130430072`（唯一动态导出
`__vaDriverInit_1_22`）。

同 boot `da73b3b1…`、SDDM PID `41043`、CPU 0–7 与 `CmaFree 54528 kB` 下，
采用该包按相同协议执行无追迹六轮交错配对（`hil-unlock-2`）：

| 轮次 | VA 墙钟（s） | VA（fps） | OMX 墙钟（s） | OMX（fps） |
| --- | ---: | ---: | ---: | ---: |
| 1 | 5.973452 | 30.133 | 6.063760 | 29.685 |
| 2 | 5.994238 | 30.029 | 5.976703 | 30.117 |
| 3 | 5.988796 | 30.056 | 5.956912 | 30.217 |
| 中位 | 5.988796 | **30.056** | 5.976703 | **30.117** |
| 最慢 | 5.994238 | **30.029** | 6.063760 | **29.685** |

冻结 `verify.py` 复核退出 0（`errors: {}`），六轮均自然结束、严格软解 180/180
并逐字节匹配参考 Annex B、原 PTS/DTS、High L5.1（6 IDR＋174 P）与前述画质／
码率。VA **3/3** 轮在六秒内，最慢轮 **30.029 fps**（余 **5.762 ms**，三轮极差
**20.786 ms**）；同批 OMX 为 2/3（最慢 29.685 fps）。68 项回包 SHA 匹配，每轮
VE2 IRQ +180，末 IRQ `0/3794`，已清退。见 `tail-trace/deadline/paired-encode-unlock/`
的 `hil-unlock-2/`、`hil-unlock-2.command` 和 `verify-unlock-2.json`。

同 boot 与同包另采一轮配对 VA 追迹复核（`hil-unlock-trace-1`，诊断用途、不计
正式分数），复核退出 0（`errors: {}`，84 项回包 SHA 匹配，末 IRQ `0/4874`，已清退）。
带追迹 VA 三轮为 **5.992959／5.980411／6.014043 s**（同批无追迹 OMX 为
5.995187／5.984657／5.982905 s）。三轮 `upload_outside_va_end` 收敛为
**58.438／57.633／57.373 ms**（极差 **1.065 ms**），VA1 中 5 次晚于 `vaEndPicture`
开始的上传均产生 **0 ms** 锁竞争失速，三轮均实见恰好 **3** 个活跃 CMA 表面、
913 条追迹零丢失、0 次 watchdog 触发。见 `tail-trace/deadline/paired-encode-unlock-trace/`
的 `hil-unlock-trace-1/` 和 `unlock-trace-review-1.json`。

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
这段固定源码当时确认驱动先复制 SDK 压缩包到临时包，再复制到 VA coded buffer；FFmpeg
走 coded buffer 池，不能按每帧重建一个大缓冲来算开销。取包合计还含 SDK 查询/
获取/释放，不能以 63.458 ms 作为复制耗时。窄分项实板同 60 包严验：
两段复制相关调用 **5.698 + 0.839 ms**，前置输入校验 **8.379 ms**、码流校验
**21.607 ms**。仅把 Annex B 等价搜索换为 `memchr` 后，相同单次诊断边界内码流校验
降至 **1.824 ms**，**60/60** 整码流字节不变。未删验证、不改缓冲区所有权或 IOVA；
仅合入这个 Rust 搜索优化，工作区 AArch64 构建、完整 `rust-check` 与边界等价测试通过。
单次外窗仍超过 2 s，不重算正式三轮或宣称 4K30。见
`.qa/encode-avc-uhd-packet-cost-hil.wKfzA4Jb/verified.txt` 与
`.qa/encode-avc-uhd-annexb-scan-hil.MWpQ28GI/verified.txt`。
2026-12-10 的 coded-packet 所有权候选已移除第二次码流复制与未使用的
VA capacity backing，见本节后的新小节；以上计时继续作为改动前历史证据。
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

#### 当前主包的 MJPEG UHD 复测（2026-12-06）

用板上原版 FFmpeg 7.1.5、`-vaapi_device /dev/dri/renderD128`、
`-vf format=nv12,hwupload -c:v mjpeg_vaapi -async_depth 1 -global_quality 50 -huffman 1`
（`hwupload` 必须给设备引用，否则报 `A hardware device reference is required to upload
frames to`、返回 −22），当前主包 `0.1.0-16`（`7eeccbd9…`，boot `5dfa51f9…`）在
`testsrc2=size=3840x2160:rate=15` 输入下 **60/60 帧、Baseline、3840×2160、13,319,972 B**，
三轮 15.182／4.627／15.781 fps。该口径与上表 19.942 fps **不可比**：`lavfi` 生成与
`format=nv12` 转换都在计时窗内；且 4.627 fps 那轮复现了上表记录的输入长尾。要与原生
26.941 fps 对照，需按 `.qa/mjpeg-stock-uhd.BipezjWW/input-pair/fixture.py` 生成 750 MB
紧密 NV12 文件输入后复测，尚未完成。

#### 当前主包 MJPEG UHD 的文档口径复测（文件输入＋预热）

按 `.qa/mjpeg-stock-uhd.BipezjWW/input-pair/fixture.py` 生成 746,496,000 B 紧密 NV12
（SHA-256 `a905e42f…`），板端先整读预热，再用原版 FFmpeg 7.1.5
`-vaapi_device /dev/dri/renderD128 -f rawvideo -pix_fmt nv12 -s 3840x2160 -r 15 -i input.nv12
-vf format=nv12,hwupload -c:v mjpeg_vaapi -async_depth 1 -global_quality 50 -huffman 1`
（当前主包 `0.1.0-16` `7eeccbd9…`，boot `5dfa51f9…`）：**60/60 帧、Baseline、3840×2160、
输出 45,356,610 B，与上表记录的原生 CedarC 整流字节数完全一致**。三轮
34,305／3,438／3,448 ms，即 **1.749／17.452／17.401 fps**：稳态中位 **17.40 fps**，
首轮长尾在输入已预热的情况下仍复现（34.3 s 对 3.4 s）。与原生 26.941／26.773 fps 相比
稳态仍低约 35%，且低于上表 `0.1.0-11` 的 19.942／19.543。复测脚本见
`.qa/avc-1080p60-dmabuf-export/run-jpeg-uhd-file.sh`。

#### MJPEG UHD 编码分账（`LD_AUDIT` 探针）

当前主包 `7eeccbd9…`、文档口径文件输入、60 帧（3,497 ms，17.16 fps；追迹 span
3,260.6 ms）：

| 事件 | 次数 | 合计 | 占 span | 每次 |
| --- | ---: | ---: | ---: | ---: |
| `VideoEncodeOneFrame`（VE2 硬编） | 60 | 2,013.7 ms | 61.8% | 33.561 ms |
| `vaEndPicture` 内、编码调用之外 | — | 976.0 ms | 30.0% | 16.27 ms |
| `av_read_frame`（读 12.4 MB/帧输入） | 61 | 657.9 ms | 20.2% | 10.785 ms |
| `av_interleaved_write_frame` | 60 | 195.8 ms | 6.0% | 3.263 ms |
| 软件上传（`av_hwframe_transfer_data` 减 `vaEndPicture`） | 60 | 123.7 ms | 3.8% | 2.06 ms |
| 初始化／创建／销毁 | — | ~42 ms | 1.3% | — |

即 VE2 硬编占 61.8%，而 **`vaEndPicture` 内编码调用之外仍有 16.27 ms/帧（30%）**——
该段包含 IOVA `get`/`free`、取包、包校验与发布；本探针（`observe-edge.so`）未覆盖这些
调用，需改用 AVC 编码批次里能区分 `sdk_encode`／`va_end_other` 的较完整探针进一步拆分。
软件上传本身只有 2.06 ms/帧。证据见 `.qa/avc-1080p60-dmabuf-export/jpeg-uhd-trace-1/`。

#### MJPEG UHD 编码的完整分账与 IOVA 缓存缺口

改用较完整的探针（`.qa/avc-high-uhd-start-stop/probe/observe-writer.so`）后，60 帧、
3,526 ms（17.02 fps）、追迹 span 3,292.7 ms：

| 事件 | 次数 | 合计 | 占 span | 每次 |
| --- | ---: | ---: | ---: | ---: |
| `VideoEncodeOneFrame`（VE2 硬编） | 60 | 2,001.6 ms | 60.8% | 33.360 ms |
| `__EncAdapterMemFlushCache` | 315 | 327.6 ms | 9.9% | 1.040 ms |
| `DMA_BUF_IOCTL_SYNC` | 316 | 325.0 ms | 9.9% | 1.029 ms |
| `VideoEncoderGetVeIommuAddr` + `FreeVeIommuAddr` | 60／60 | 88.4 + 123.0 ms | **6.4%** | 1.473 + 2.050 ms |
| `driver_munmap` | 60 | 165.3 ms | 5.0% | 2.755 ms |
| `GetOneBitstreamFrame` + `FreeOneBitStreamFrame` | 60／60 | 73.5 + 77.9 ms | 4.6% | 1.225 + 1.298 ms |
| `av_read_frame` | 61 | 661.5 ms | 20.1% | 10.844 ms |
| `av_interleaved_write_frame` | 60 | 189.9 ms | 5.8% | 3.165 ms |
| `vaUnmapBuffer`（与硬编重叠） | 180 | 2,161.2 ms | 65.6% | 12.007 ms |

**IOVA 缓存缺口。** AVC High UHD 编码已有 3 槽 IOVA 缓存并 100% 命中，但
`src/cedar_encoder.rs` 的 key 只在
`owned_uhd && profile == CC_ENCODE_H264_HIGH && (width,height) == ENC_UHD && 布局精确匹配`
时计算，JPEG Baseline UHD 因此每帧各做一次 `GetVeIommuAddr`／`FreeVeIommuAddr`
（3.52 ms/帧，6.4%）。把同一缓存扩展到 JPEG Baseline UHD（需同时放宽 `encode.rs` 的
`owned_uhd` 判定与 key 的 profile/布局常量，并复用同一套身份、exporter、fence 与
`check_input_ready` 校验）预期约 +6.4%；尚未实施。证据见
`.qa/avc-1080p60-dmabuf-export/jpeg-uhd-trace-2/`。

#### 扩展自有 UHD 路径到 JPEG Baseline 的实施点（未实施）

把 AVC High UHD 已验证的「自有 UHD」路径（IOVA 缓存 + VE2 期间释放全局 `LOCK` +
`vaDestroyImage` 限速）扩展到 JPEG Baseline UHD，需同时改三处门控并各自补验证：

1. `src/va_driver/submit/encode.rs:185-188` 的 `owned_uhd` 目前是
   `profile == VAProfileH264High && (width,height) == ENC_UHD && !imported &&
   upload_state == CmaReady`，需纳入 `VAProfileJPEGBaseline` 的 UHD 组合；
2. `src/cedar_encoder.rs:786-790` 的 `prepare_owned_uhd` 硬性要求
   `cfg.profile == CC_ENCODE_H264_HIGH` 且几何为 `(ENC_UHD.0, ENC_UHD.1, ENC_UHD_PITCH)`，
   需为 JPEG Baseline UHD 增列其实际 pitch/size/uv_offset 常量；
3. `src/cedar_encoder.rs:857-861` 的 IOVA 缓存 key 同样只对
   `CC_ENCODE_H264_HIGH + ENC_UHD + 精确布局` 计算，需纳入 JPEG。

`hold_input`（exporter、连续范围、fence）与 `check_input_ready` 可复用。预期收益：IOVA
`get`/`free` 3.52 ms/帧（6.4%）降为缓存命中；此外 JPEG UHD 目前走 `cc_encode_submit`、
整个 `VideoEncodeOneFrame` 期间仍持全局 `LOCK`（上传的 detached `vaUnmapBuffer` 用的是
独立的 `lock_upload_unmap`，所以已能与硬编重叠），改走自有 UHD 路径后还能获得 VE2 期间
释放 `LOCK` 的并发收益。验证要求：宿主定向单测（现「owned UHD IOVA cache」用例为
H.264 专用）、arm64 `make deb`、板上逐轮交错 A/B、输出码流与原生逐字节一致
（45,356,610 B）并严格软解 60/60。

#### JPEG Baseline UHD 的 IOVA 缓存（已实施并板验）

只放宽 `src/cedar_encoder.rs` 的 IOVA 缓存 key 门控（`submit_held`）：JPEG Baseline UHD
仍走普通 `cc_encode_submit` → `submit_held(owned_uhd=false)`，不触碰
`prepare_owned_uhd`／`submit_owned_uhd` 的 H.264 专用门控，也不改 `encode.rs` 的
`owned_uhd` 判定。key 条件由

```
owned_uhd && profile == CC_ENCODE_H264_HIGH && (w,h) == ENC_UHD && 布局精确匹配
```

改为对 `CC_ENCODE_JPEG_BASELINE` 同样成立（`hold_input` 的身份／布局／exporter／fence
与 `check_input_ready` 在普通路径上本就已执行）。

**宿主检查**（容器，干净环境）：`make rust-check-submit rust-check-encode` **rc=0**，
submit 20/20、`owned UHD IOVA cache: PASS`、`cedar encoder software contract: PASS`。
（首轮曾出现 `detached_upload_runs_before_public_lock_and_pins_display` FAILED 并导致
后续并发用例死锁；单独复现为 ok，终止同时挂死的遗留 `make rust-check` 任务后完整重跑
通过——该失败来自与挂死任务的干扰，不是本改动。）

**板验**（候选包 `de975910c8bd4d59…`，boot `5dfa51f9…`，文档口径文件输入）：

| 轮 | 耗时 | fps | 字节 | 严格软解 |
| --- | ---: | ---: | ---: | --- |
| 1 | 3,172 ms | 18.916 | 45,356,610 | ok |
| 2 | 3,161 ms | 18.981 | 45,356,610 | ok |
| 3 | 3,224 ms | 18.610 | 45,356,610 | ok |

**交错 A/B**（同 boot、同输入、同客户端、一次持锁内交替，基线 `7eeccbd9…` vs 候选
`de975910…`）：17.371／17.094／17.483 fps 对 19.017／18.868／19.017 fps，中位
**17.371 → 19.017 fps（+9.5%）**；6 次全部 45,356,610 B、严格软解 ok。基线本轮首轮为
3,454 ms，说明此前 34.3 s 的首轮长尾不是确定性现象，不能归因给改动。

**机制**（`observe-writer.so` 追迹）：`VideoEncoderGetVeIommuAddr` 60→**3** 次
（88.4→2.8 ms）、`FreeVeIommuAddr` 60→**3** 次（123.0→2.4 ms），即 57/60 帧缓存命中；
`vaEndPicture` 每次 49.001→42.353 ms，追迹 span 3,292.7→2,918.0 ms。证据见
`.qa/avc-1080p60-dmabuf-export/jpeg-uhd-trace-3/`（候选）与 `jpeg-uhd-trace-2/`（基线）。
附带观察：`driver_dma_sync`（120 次）由 1.4 ms 升到 80.4 ms，待后续归因。

**已回退的更宽方案**：同时放宽 `encode.rs` 的 `owned_uhd`、`prepare_owned_uhd` 与 key
三处门控让 JPEG UHD 走自有 UHD 路径，宿主检查通过但板测 `rc=251`、0 帧
（`wrapped_avframe` −22），已整体回退；本节方案是它的窄化替代。

**运行器**：`.qa/avc-1080p60-dmabuf-export/run-jpeg-uhd-staged.sh`（板端暂存输入、
上传一次后复用）、`run-jpeg-uhd-ab.sh`（交错 A/B）、`run-jpeg-uhd-trace.sh`（追迹）。

#### JPEG 包校验的熵扫描优化（已实施并板验）

`cc_va_enc_validate_packet` 对 JPEG 走 `jpeg_packet`，在 SOS 之后要确认熵数据里每个
`0xff` 后都跟填充的 `0x00`。原实现用双 `next()` 迭代器逐字节扫完整个熵数据（UHD 每帧
约 756 KB），实测约 113 MB/s。改为按 8 字节字扫描（`find_stuffed_marker`：与
`0xff..` 异或后用 has-zero-byte 掩码取最低置位），语义完全保留：找到 `0xff` 必须紧跟
`0x00` 且该填充字节被消耗，末尾孤立 `0xff`、`0xff 0x01`、`0xff 0xff` 仍判
`VA_STATUS_ERROR_ENCODING_ERROR`。

**新增宿主覆盖**：`tests/test_va_encode.c` 的 `test_jpeg_entropy` 用 14 组熵数据断言正反
两个方向，含 `0xff` 落在第 7／8／15 字节等字边界位置、连续填充对、以填充对结尾，以及
`0xff`、`0xff 0x01`、`0xff 0xff`、对齐位置末尾 `0xff` 等拒绝用例。`make rust-check-submit
rust-check-encode` **rc=0**（submit 20/20、`owned UHD IOVA cache: PASS`、`cedar encoder
software contract: PASS`、`VA encode parameter/packet tests passed`）。

**三方交错 A/B**（同 boot `5dfa51f9…`、同输入、同客户端、一次持锁内交替，各 3 轮）：

| 包 | 三轮耗时 (ms) | 中位 fps | 相对基线 |
| --- | --- | ---: | ---: |
| 基线 `7eeccbd9…` | 3,420／3,449／3,451 | 17.396 | — |
| +IOVA 缓存 `de975910…` | 3,208／3,208／3,201 | 18.703 | +7.5% |
| +熵扫描 `864562b8…` | 2,817／2,833／2,791 | **21.299** | **+22.4%** |

9 次全部 60/60 帧、45,356,610 B（与原生逐字节一致）、严格软解 ok。对原生 CedarC
26.94 fps 的差距由 −35% 收窄到 **−21%**。

**机制**（`observe-writer.so` 三次追迹）：

| | 基线 | +IOVA | +熵扫描 |
| --- | ---: | ---: | ---: |
| `vaEndPicture`／帧 | 49.001 ms | 42.353 ms | **37.706 ms** |
| `VideoEncodeOneFrame`／帧 | 33.360 ms | 32.798 ms | 32.911 ms |
| 末个 SDK 调用之后／帧 | 8.413 ms | 6.708 ms | **1.729 ms** |
| `vaEndPicture` 内未覆盖合计 | 563.0 ms | 453.8 ms | **156.3 ms** |
| 追迹 span | 3,292.7 ms | 2,918.0 ms | **2,710.4 ms** |

VE2 硬编时间三次基本不变，收益全部来自驱动侧。证据见
`.qa/avc-1080p60-dmabuf-export/jpeg-uhd-trace-4/`（+熵扫描）、`jpeg-uhd-trace-3/`（+IOVA）、
`jpeg-uhd-trace-2/`（基线）。该历史批次剩余 `vaEndPicture` 内未覆盖
1.729 ms／帧为校验后的 `coded_publish` 拷贝（约 756 KB）与 commit。

#### Imported PRIME2 输入的一次持有与 surface 缓存（2026-12-10）

外部 CMA PRIME2 编码输入现在与自有上传输入共用 prepared-input 路径。每帧只在
编码器打开前执行一次 `hold_input()`，后续提交复用该 dup fd、布局和 fence
验证结果。imported VA surface 的 backing 持有 dup fd，因此 H.264 High 与
JPEG Baseline 的合格输入可在 surface 生命周期内复用 IOVA，并在
`vaDestroySurfaces` 或 encoder close 时退休。

临时输入、其他 profile 或未满足 key 条件的输入仍逐帧 `GetVeIommuAddr` /
`FreeVeIommuAddr`。开发容器内 `make rust-check` 为 **47 passed / 0 failed**，
编码新增 `external prepared submit holds once` 与
`imported prepared submit reuses surface mapping`。证据在
`.qa/encode-prepared-imported-20261210/`。尚无板端 imported-client A/B，
因此不报告新的 fps 数值。AArch64 包 `0.1.0-16` 已构建并通过
`make deb-audit`，包 SHA-256 为 `858daad1…`。
同 boot 的 stock FFmpeg 回归在 AVC High 720p／1080p 与 JPEG Baseline 720p
各 60 帧上输出逐用例字节相同且严格软解通过。该路径使用软件上传，不经过
external PRIME2 producer，也不以单轮时延宣称性能提升。

#### 文档订正：前述「未实施」条目已被取代

上文「MJPEG UHD 编码的完整分账与 IOVA 缓存缺口」与「扩展自有 UHD 路径到 JPEG Baseline 的
实施点（未实施）」两节写作时该改动尚未实施。现已实施并板验的方案是它的**窄化替代**：
只放宽 `submit_held` 的 IOVA 缓存 key（见「JPEG Baseline UHD 的 IOVA 缓存（已实施并板验）」），
不改 `encode.rs` 的 `owned_uhd` 判定，也不动 `prepare_owned_uhd`／`submit_owned_uhd` 的
H.264 门控；随后又叠加了「JPEG 包校验的熵扫描优化」。两节中「预期约 +6.4%；尚未实施」
「需同时改三处门控」等表述以这两节为准。三处门控同时放宽的方案仍为**已回退**状态
（板测 `rc=251`、0 帧）。当前 MJPEG UHD 文件输入口径中位 **21.299 fps**（基线 17.396），
对原生 26.94 fps 仍差约 21%，剩余项以 SDK 内部（flush、取放包）与客户端（读文件、
软件上传 memcpy）为主。

#### 宿主并发用例的间歇挂死（既有问题，非本轮改动引入）

`va_driver::upload::tests::detached_upload_runs_before_public_lock_and_pins_display` 偶发
FAILED，随后 `va_driver::submit::tests::owned_uhd_encode_releases_lock_for_concurrent_upload_and_guards_inflight_state`
死锁（进程停在 `futex_do_wait`，整套 `cargo test` 因此挂死，`make rust-check-submit` 超时）。

对照实测（同一容器、同一 filter `va_driver:: stream_codec::checks::tests`，各连跑 10 次）：

| 源码 | 通过 | 失败 | 挂死 |
| --- | ---: | ---: | ---: |
| 本轮改动前（`.qa/.../backup/*.pre-jpeg-owned`、`*.pre-jpeg-scan`） | 9 | 0 | 1 |
| 本轮改动后（IOVA key + 熵扫描 + 自有表面限定） | 9 | 0 | 1 |

单用例隔离运行两种源码均 `1 passed`；整套带 `--nocapture` 亦曾 20/20 通过。因此该抖动
为既有问题，与本轮三项改动无关；判定宿主检查时应带超时并允许重跑，不要把单次挂死当作
改动回归。首轮观察到该失败时，容器内还有一个 3 小时前遗留、同样挂死的
`make rust-check-… RUST_CHECK_DIR=build/rust-check-ws` 任务，已一并终止。

#### JPEG 缓存的自有表面限定（已实施并板验，最终采用）

`retire_upload_mapping` 对 imported 表面会提前返回（不归还缓存映射），因此把 JPEG Baseline
UHD 的 IOVA 缓存限定在**驱动会归还映射**的表面上：新增内部
`cedar_encoder::cc_encode_submit_owned(handle, input, packet, owned_input)`，函数体与
`cc_encode_submit` 完全一致、只多一个 `owned_input`；`submit_held` 的 key 门控改为

```
(owned_uhd && profile == CC_ENCODE_H264_HIGH) || (owned_input && profile == CC_ENCODE_JPEG_BASELINE)
```

驱动侧 `owned_input = upload::upload_owned(input) && !(*input).imported`，与
`retire_upload_mapping` 的条件一致。extern "C" 的 `cc_encode_submit` 行为不变（两个标志都
为 false，不缓存）；`submit_owned_uhd` 仍传 `true, true`，H.264 自有 UHD 路径不受影响。

**干净三方 A/B**（同 boot `5dfa51f9…`，9 次全部 rc=0／60 帧／45,356,610 B／严格软解 ok）：

| 包 | 三轮 (ms) | 中位 fps |
| --- | --- | ---: |
| 基线 `7eeccbd9…` | 3,398／3,443／3,426 | 17.513 |
| +熵扫描 `864562b8…` | 2,771／2,813／2,819 | 21.330 |
| +自有表面限定 `de4494bc…` | 2,786／2,868／2,927 | 20.921 |

**顺序对调的 5 轮双包 A/B**（限定版在前）：限定版 21.201／21.209／21.023／21.544／21.292
（中位 **21.209**），未限定版 21.292／20.979／20.979／20.841／21.090（中位 **20.979**）。
两轮结论符号相反（−1.9% 与 +1.1%），说明差异在测量噪声内；10 次全部 rc=0／45,356,610 B／
严格软解 ok。

**机制**：`observe-writer.so` 追迹两者均为 `GetVeIommuAddr`=**3**／`FreeVeIommuAddr`=**3**
（57/60 帧命中），span 2,631.2 ms（限定）对 2,710.4 ms（未限定），`vaEndPicture`／帧
37.457 对 37.706 ms。证据见 `.qa/avc-1080p60-dmabuf-export/jpeg-uhd-trace-5/`（限定）与
`jpeg-uhd-trace-4/`（未限定）。

**结论**：采用带限定的 `de4494bc…`——安全性更严（不会为驱动不拥有的 backing 留下缓存映射），
性能与未限定版等价；相对基线中位 17.513 → 20.921～21.209 fps（约 **+19.5%～+21%**）。

**批次污染记录**：此前一轮三方 A/B 中基线第 1 轮出现 `rc=251`／39 帧／29,481,751 B。查明
是另一个会话持有同一个主机锁 `/tmp/opencode/remote-192.168.2.163` 并在同一块 163 板上跑 KWin
profiling（`perf record` + 反复开关启动器）。该轮作废并重跑；板测前应确认锁的持有者，锁被
占用时只阻塞等待、不驱逐。

#### 编码路径功能回归：普通提交改走 `cc_encode_submit_owned`（已板验）

采用包 `de4494bc…` 把普通提交路径从 extern "C" `cc_encode_submit` 换成内部
`cc_encode_submit_owned`（函数体一致、多一个 `owned_input`）。为确认 H.264／HEVC 无回归，
在同一 boot `5dfa51f9…`、同一次持锁内对每个用例交替跑基线 `7eeccbd9…` 与候选，板端用
`testsrc2` 生成确定性 NV12 源（`in720.nv12` SHA `6d37dc5b…`、`in1080.nv12` SHA
`b744da66…`），比较 rc／帧数／码流 SHA／严格软解（`.qa/avc-1080p60-dmabuf-export/run-encode-regress.sh`）：

| 用例 | 路径 | 两轮结果（基线 vs 候选） |
| --- | --- | --- |
| AVC High 1280×720 L4 | 普通提交（已验） | rc=0／60 帧／297,930 B／SHA `da6757db…` **两包一致** |
| AVC High 1920×1080 L4.2 | 普通提交（已验） | rc=0／60 帧／1,997,925 B／SHA `f2a23502…` **两包一致** |
| JPEG Baseline 1280×720 | 普通提交（非 UHD，验新熵扫描） | rc=0／60 帧／2,086,504 B／SHA `642f3e1a…` **两包一致** |
| HEVC Main 1920×1080 | 未验路径 | 两包**同样失败**（rc=218、`hevc_vaapi` −22、0 帧） |
| AVC High 3840×2160 L5.1 | 自有 UHD（未改动） | 见下 |

**HEVC**：两包失败方式完全相同，与 CAPABILITIES「原版 FFmpeg 实板验收仍缺」一致；这只说明
本次改动没有改变该未验路径的行为，不构成 HEVC 编码功能通过。

**AVC High UHD**：首轮基线出现一次 `rc=251`（`VA_STATUS_ERROR_ALLOCATION_FAILED`）／43 帧，
候选 rc=0／60 帧／SHA `593744fb…`；第二轮两包均 rc=0／60 帧／同 SHA。随后**对调顺序只跑
avcuhd 三轮**（候选在前），6 次全部 rc=0／60 帧／2,879,382 B／SHA `593744fb…` 两包一致，
CMA 空闲稳定 54,528 kB。即该 `rc=251` 发生在基线包、未复现，与本次改动无关；成功运行
的码流两包逐字节一致。证据见 `.qa/avc-1080p60-dmabuf-export/encode-regress-1/`（全用例
两轮）与 `encode-regress-2/`（avcuhd 对调三轮）。板端临时源已删除（可按上述 SHA 重建）。

#### AVC High UHD 自有路径的间歇性 `rc=251`（既有问题，两包都会出现）

在上述回归与后续扩样中，AVC High 3840×2160（自有 UHD 路径）出现间歇性
`rc=251`（`VA_STATUS_ERROR_ALLOCATION_FAILED`），中途截断（43 帧／37 帧各一次），
失败那次耗时 21.4 s（正常约 2.2 s）。累计 24 次运行：

| 批次 | 运行数 | 失败 | 说明 |
| --- | ---: | ---: | --- |
| `encode-regress-1`（全用例 2 轮） | 4 | 1 | 基线包首轮 43 帧 |
| `encode-regress-2`（对调 3 轮） | 6 | 0 | — |
| `encode-regress-3`（`/dev/shm` 输入 1 轮） | 2 | 1 | 候选包 37 帧 |
| `encode-regress-4`（6 轮） | 12 | 0 | 两包全部 rc=0／60 帧／SHA `593744fb…` |

失败在基线与候选上各出现一次、无位置规律，成功运行的码流两包逐字节一致；运行期间
`CmaFree` 稳定在 53,488 kB，自有路径三块 12,533,760 B 对象约 37.6 MB，余量约 16 MB。
该路径本轮未改动（`submit_owned_uhd` 逻辑与调用不变），因此不是本次回归；但作为已知
间歇项保留，后续应单独查动态表面池与 CMA 余量（AGENTS 要求动态池 ≤3 块、仍在映射时
返回 BUSY）。证据见 `.qa/avc-1080p60-dmabuf-export/encode-regress-{1,2,3,4}/`。

#### 板端暂存输入迁到 `/dev/shm`

按用户要求，746,496,000 B 的 UHD NV12 暂存输入从 `~/.cedar-jpeg-uhd-input` 迁到
`/dev/shm/cedar-jpeg-uhd-input`（SHA 前缀仍为 `a905e42f…`，逐字节校验后删除旧目录）。
`/dev/shm` 为 3.9 GB tmpfs，迁移后占用 712 MB；根分区由 94% 降到 92%。四个运行器
（`run-jpeg-uhd-staged.sh`／`-ab.sh`／`-trace.sh`／`run-encode-regress.sh`）默认改为该
路径，可用 `UHD_STAGE_DIR` 覆盖；改后 `encode-regress-3/4` 已验证暂存命中
（`uhd_input=staged sha=a905e42fe9110f16`）且成功运行码流 SHA 与迁移前一致。
注意：tmpfs 输入与「文件输入＋预热」口径的绝对吞吐不严格等价，A/B 比较仍有效。

#### HEVC Main 编码实验路径的板端定位（未修复，默认不开放）

**默认不开放是策略而非缺陷**：`caps_snapshot()` 只在
`LIBVA_CEDARC_HEVC_ENCODE_EXPERIMENTAL=1` 且 `cc_encode_available(CC_ENCODE_HEVC_MAIN) > 0`
时置 `CC_CAP_ENC_HEVC`（`src/va_driver.rs:349-353`）。因此原版 FFmpeg 报
`No usable encoding entrypoint found for profile VAProfileHEVCMain (17)` 是预期行为；
HEVC Main 出现在 `vaQueryConfigProfiles` 是因为**解码**支持（`cc_rs_caps_profiles` 同时看
`supports_decode` 与 `encode_entry`）。

**带 opt-in 的实测**（候选包 `de4494bc…`，boot `5dfa51f9…`，`testsrc2` 1920×1080p30 60 帧，
CBR 8M／GOP30／`-async_depth 1`／`-slices 1 -sei 0`）：

1. FFmpeg 取得 `VAEntrypointEncSlice (6)`，并提示
   `Driver does not support some wanted packed headers (wanted 0xd, found 0)`；
2. 1920×1080 输入：首帧 `vaBeginPicture` 返回 **`6 (invalid VASurfaceID)`**。原因是
   `encode::input_geometry_status` 的非 UHD 分支只承认「上下文尺寸 == 表面尺寸」或
   「H.264 High 1088 上下文 + 1080 输入」这一对；HEVC 被拒。注：宿主用例 `encode_uhd_only_accepts_completed_upload`
   （`src/va_driver/submit/tests.rs:292-294`）断言的是 **HEVC 不支持 UHD**
   （`encode_profile_supports_uhd` 只含 H.264 High／JPEG），并非这条 1088/1080 几何对；
   早先把该断言误记为「HEVC 在 1080p 几何返回 SURFACE」，此处更正；
3. 把输入与上下文都设为 1920×1088 后 `vaBeginPicture` 通过，但首帧 `vaEndPicture` 返回
   **`10 (attribute not supported)`**，0 包输出、rc=251。

**结论**：实验路径仍缺两块——(a) 承认原版 FFmpeg 的 HEVC 上下文/表面几何对（需同步改上述
宿主断言）；(b) 让 HEVC 的参数/码流校验接受无 packed headers 的原版 FFmpeg 输出（此前只验过
显式 PPS 的私有请求）。之后还要按 AGENTS 做完整验证（实际输出 profile/level、VPS/SPS/PPS、
GOP、全帧严格软解）才能考虑从 opt-in 提升。当前默认不开放符合「未验证组合不默认上报」。

#### HEVC Main 编码实验路径：阻塞链与不可放宽的合同（调查结论，2026-12-07）

调查手段：临时 env 门控诊断（`CEDAR_ENC_HEVC_TRACE`／`CEDAR_ENC_GEOM_TRACE`）加
`observe-writer.so` 探针，共三个诊断包（`hevc-exp.deb`／`hevc-nal.deb`／`hevc-pps.deb`）。
**诊断代码与临时放宽已全部回退**，工作区恢复（宿主 `rust-check-submit`+`rust-check-encode`
rc=0）；采用包仍为 `de4494bc…`。

阻塞链（1920×1088 输入、`LIBVA_CEDARC_HEVC_ENCODE_EXPERIMENTAL=1`）：

1. **几何**：FFmpeg 的 HEVC 上下文是 **1920×1088**；1080 输入时 `ctx=1920x1088
   surf=1920x1080` 被 `input_geometry_status` 拒绝（非 UHD 只承认「上下文==表面」或
   「H.264 High 1088+1080」）。1088 对齐输入可通过。
2. **`validate_hevc`**：FFmpeg 送来的参数**只有 `pic_init_qp=30` 违反钉值 26**；
   `amp=1`、`sao=0`、`cu_qp_delta=1`、`loop_filter_across_slices=1`、CTU 32（`min_cb=0`/
   `cb_delta=2`）、TB（0/3）、transform_depth 3/3、`merge=5`、`collocated=255`、`hier=0`、
   `pps=0`、`slice_type=2`、`coding_type=1`、`nal_type=19`、GOP 30/30/1、单片 2040=60×34
   全部满足合同。
3. 临时放宽 `pic_qp` 后 `vaEndPicture` 变为 **`24 (ENCODING_ERROR)`**。探针显示 SDK 侧全部
   rc=0（`VideoEncCreate`／`VideoEncInit`／`AddOneInputBuffer`／`VideoEncodeOneFrame` 5.8 ms／
   `GetOneBitstreamFrame`／`FreeOneBitStreamFrame`），失败来自驱动自己的包校验
   `cc_encode_validate_video_packet` → `check_nals` → `hevc_pps`。
4. **SDK 实际产出**：关键帧包含 VPS(32, 24 B, valid)、SPS(33, 33 B, valid)、PPS(34, 9 B)。
   PPS RBSP `c0 f2 84 89 03 32 40` 解析为：7-bit 组（dependent_slice／output_flag／
   extra_slice_header_bits／sign_hiding／cabac_init）=**1**（合同要求 0）、
   `pps_cb_qp_offset`／`pps_cr_qp_offset`=**8／8**（合同要求 0）、`init_qp_minus26`=**0**、
   `cu_qp_delta_enabled`=1／depth=1、`five`=0、`bad`=false。

**不可放宽的理由**：客户端请求 `pic_init_qp=30`，而 SDK 产出的 PPS 是
`init_qp_minus26=0`（QP 26）——**客户端的 QP 请求被静默忽略**。放宽 `pic_qp` 钉值会放行
与客户端请求不一致的码流，属 AGENTS 明令禁止的「放宽实际 PPS/QP 合同」；放宽 `hevc_pps`
的 7-bit 组与色度 QP 偏移同样需要先按实际输出完成完整验证（profile/level、VPS/SPS/PPS、
GOP、全帧严格软解），而 QP 不一致本身已构成合同偏差。

**结论**：在标准客户端下支持 HEVC Main 编码，除非 SDK 侧改为尊重客户端 `pic_init_qp`
（厂商 SDK 行为，不在本仓库可控范围），否则会产出与请求不一致的码流。实验路径维持
opt-in 且不开放；`pic_qp` 钉值与 `hevc_pps` 合同保持原样。

#### AVC High UHD 自有路径 `rc=251` 的扩样统计（2026-12-07）

累计 88 次运行（`encode-regress-1`…`-4`、`avcuhd-flake-1`、`avcuhd-flake-2`），2 次失败
（**2.3%**）：`encode-regress-1`（全用例 2 轮，基线包首轮 43 帧）与 `encode-regress-3`
（`/dev/shm` 输入 2 次批量的候选包，37 帧、耗时 21.4 s）。两个大样本仪器化批次
（`avcuhd-flake-1` 24 次、`avcuhd-flake-2` 40 次，合计 64 次）**零失败**。

仪器化结果：每次运行前后 `CmaFree` 恒为 **54,528 kB**（首轮 53,760 → 54,528），成功运行中
无可见下降；`CmaTotal` 65,536 kB，即其他消费者常驻约 11 MB，自有 UHD 三块 12,533,760 B
约 37.6 MB，余量约 16 MB。板上 `/dev/dma_heap` 只有 `linux,cma` 与 `system`（无
`reserved`），sysfs 不暴露堆空闲量，`/proc/zoneinfo` 的 `nr_free_cma` 13,440 页与 `CmaFree`
一致。

**结论（现状）**：失败未复现到带仪器的样本，因此**无法**判定是「动态表面池超过 3 块」还是
「CMA 余量／最大连续块不足」。两次失败都出现在 ≤4 次的小批次、且是各自环境变化后的第一批
（新 harness、输入迁到 `/dev/shm`）。运行器已记录每次运行前后的 CMA 与失败时的 VA 报错行，
后续一旦抓到样本即可定因；在此之前不改动态池或 `vaDestroyImage` 限速。

#### MJPEG UHD 编码的最终分账（采用包 `de4494bc…`，trace-5）

`observe-writer.so` 追迹（60 帧，span 2,631.2 ms）中 `vaEndPicture` 内**未被探针覆盖**的时间：

| 段 | 中位／帧 | 合计 | 占 span |
| --- | ---: | ---: | ---: |
| 首个 SDK 调用之前 | 0.426 ms | 27.3 ms | 1.0% |
| 子调用之间（含 `copy_packet` 的 ~756 KB 拷贝） | 0.789 ms | 52.1 ms | 2.0% |
| 末个 SDK 调用之后（`validate_packet`＋`coded_publish` 拷贝＋commit＋释放包） | 1.385 ms | 99.5 ms | 3.8% |
| `VideoEncodeOneFrame`（VE2 硬编） | 32.655 ms | 1,970.7 ms | 74.9% |

**驱动可控合计约 6.8%**；其中可移除的主要是**两次 ~756 KB 拷贝**（SDK→Cedar 包、Cedar 包→coded
buffer），按实测带宽估算约 0.4–0.6 ms／帧（≈1–1.6%）。其余为 VE2 硬编（74.9%）、SDK 内部
flush／取放包，以及客户端的 12.5 MB／帧上传 memcpy、读文件与写包——这些在文档口径的
FFmpeg 命令下不可由驱动消除。

**与原生的差距构成**：原生 26.94 fps ≈ 37.1 ms／帧；本驱动 VE2 单项已 32.8 ms／帧，
即原生在 VE2 之外只有约 4.3 ms／帧，而本路径 VE2 之外约 11 ms／帧（上传 ~5 ms 含客户端
memcpy、读 ~9 ms 部分重叠、写 ~3.4 ms、End 内非 VE2 ~4.6 ms）。因此剩余约 21% 差距主要来自
**客户端软件上传与 I/O**，不是驱动可继续压缩的部分。

#### Coded packet 所有权转移与 lazy capacity（2026-12-10，实板否决）

候选保留「先校验原包」合同，把校验通过的 malloc-owned packet 直接转移给
`VACodedBufferSegment`，并让 `vaCreateBuffer(VAEncCodedBufferType)` 只保留
逻辑 capacity。它理论上移除第二次 compressed-AU 复制和一份未使用 backing。

同一 boot `fbd3aa60…` 的 stock FFmpeg MJPEG 3840×2160 Q50、
每轮600帧、最后300帧尾窗共做9对交错。候选组中位/最慢
`26.510／25.856 fps`，基线 `26.056／25.481 fps`，逐对提升中位
**+1.468%**、最慢 **−1.413%**，7/9为正。18轮全部600/600，
每轮133,199,720 B、整段 SHA-256
`ce9f39773340d932310ffda6df186b93aed1beb1bee8daa44c052956178993cf`，
严格软解全部通过。中位未达到稳定2%门槛且存在负向对，源码已撤回。
候选包仅保留为 `coded-packet-lazy-rejected-20261210.deb`，SHA-256
`dfafa51c…`。最终包恢复原 coded 复制/容量路径；
`make rust-check` 49/49，AArch64最终包 SHA-256
`2aa73940…`、驱动 `c8ffc584…`、Build ID `24ccc2b1…`。
最终包600帧 UHD JPEG、AVC/JPEG功能回归和 H.264 UHD framemd5 均通过，
相关证据在 `.qa/coded-packet-lazy-hil-20261210/`。

UHD imported PRIME/PRIME2 输入默认开放，限 H.264 High／JPEG Baseline
的 3840×2160 imported Native surface，并要求对象 pitch 3840、
UV offset 8,355,840、size 12,533,760。2026-12-10 已实现标准
`vaAcquireBufferHandle`／`vaReleaseBufferHandle`：前者为一次 acquire
复制一个 fd，后者关闭该 fd；精确 legacy PRIME 1
`VASurfaceAttribExternalBuffers` 通过同一 backing 重新导入，不做整帧复制。
`LIBVA_CEDARC_ENC_UHD_IMPORTED=0` 只作为诊断关闭项。
surface 生命周期 IOVA 复用沿用非 UHD imported 路径，`vaDestroySurfaces`
和 encoder close 仍负责退休。

render DMA-BUF 验收入口包为 `libva-cedarc_0.1.0-16_arm64.deb`
SHA-256 `04c36686…`，驱动 `4a0b8e4d…`、Build ID `ee18705a…`。
后续 surface `vaCopy` 与 Main10 reset-return 正式包为 SHA-256
`093492e4…`、驱动 `0f9e753d…`，保留同一编码路径。
开发容器 `make rust-check` 为 **63/63**，覆盖一 fd acquire/release、
默认开放与显式关闭、legacy PRIME 1 精确布局、transient/context binding 分离；
完整 codec/encoder 矩阵和
`make deb-audit` 均通过。板上使用未修改的 `/usr/bin/ffmpeg`，显式建立
DRM filter device：

```text
-init_hw_device drm=gpu:/dev/dri/renderD128
-init_hw_device vaapi=enc@gpu
-filter_hw_device gpu
format=nv12,hwupload=derive_device=vaapi,
hwmap=mode=read+direct,format=drm_prime,
hwmap=derive_device=vaapi:mode=read+direct,format=vaapi
```

这条路径不再从 VAAPI 反向派生 DRM。trace 中
`vaExportSurfaceHandle` 成功返回一个 fd、size 12,533,760、linear
modifier 0、两个 plane，offset 分别为 0 与 8,355,840、pitch 3840；
后续 `vaCreateSurfaces` 接收同一描述并交给 `h264_vaapi`。

初版 imported 路径在 60 帧后耗尽 64 个 surface 槽。根因是
`vaBeginPicture` 的 transient `bound` 从未在 `vaEndPicture` 清除，
FFmpeg 对已完成 imported surface 的 `vaDestroySurfaces` 持续得到
`SURFACE_BUSY`。当前实现拆分 `context_bound` 与 transient `bound`：
动态输入在 End 后释放，context 成员保持原 reference 语义直到
DestroyContext。

VE2 IOMMU 可用时，source image 和自有上传默认改用 system DMA-BUF，
不再占用三张 UHD CMA backing。system 分配失败时仍回退 CMA，精确 UHD
保留有限重试。最终包在未设置 `LIBVA_CEDARC_ENC_UHD_IMPORTED` 时用
stock FFmpeg 完成 **65/65** 与 **600/600**，码流 SHA-256
`4253391c…`、`29d03b2c…`，严格软解分别通过；VE2 IRQ `+65/+600`，
`CmaFree=29,664 kB` 前后不变，refcnt 回到 0。
历史 CMA-only 串行 imported 的 **18.513–18.738 fps** 不再代表当前默认路径。

以下为 system DMA-BUF 成为默认路径前的 CMA-only 历史结果。同一软件帧
分别走普通 `hwupload` 与 imported round-trip 时，2 帧输出
逐字节一致，SHA-256 `78c184f7…`，严格软解 2/2。确定性 60 帧各跑两轮时，
四个输出全部为 17,154 B、SHA-256 `c9769302…`，严格软解均 60/60。
早期未修复生命周期的两对尾速为普通 **33.049／33.326 fps**、imported
**19.885／19.104 fps**，两对为 **−39.83%／−42.68%**。该合成工况先把 CPU
像素 `hwupload` 到 CMA 再导出，imported 结果只用于诊断双 display
round-trip 成本，不代表已经拥有 DMA-BUF 的外部 producer。

同一 pipeline 的 stock `mjpeg_vaapi -async_depth 1 -global_quality 50
-huffman 1` 也已通过。3 帧普通/imported 输出均为 390,678 B、SHA-256
`5fe115d5…`，严格软解 3/3。三对 60 帧均为 7,813,560 B、SHA-256
`3cd69786…`，六轮全部严格软解 60/60，framemd5 SHA-256 `91142dc6…`。
JPEG imported 尾速为 **16.508／17.724／16.485 fps**；普通臂为
**9.818／16.214／16.542 fps**，其中一轮命中已知 MJPEG慢档，因此短窗不作
稳定 A/B 收益结论。修复后的 120 帧门为 imported **3/3**、普通 **1/1**，
四轮均为 15,627,120 B、SHA-256 `cdccd50a…`，严格软解全部 120/120；
最终包另通过 65 帧 imported H.264 冒烟。

`LIBVA_CEDARC_ENC_UHD_FORCE_PRIME1=1` 是默认关闭的 legacy fallback
诊断开关，只作用于 exact UHD imported source。开启后
`vaExportSurfaceHandle` 对该对象返回 `UNIMPLEMENTED`，stock FFmpeg 自动走
`vaDeriveImage → vaAcquireBufferHandle → DRM_PRIME →
VASurfaceAttribExternalBuffers → vaCreateSurfaces`。2 帧与 PRIME2 输出
同为 SHA-256 `78c184f7…`；两对 60 帧也逐字节一致，PRIME1 尾速差为
**+2.71%／+0.36%**。同一源 120 帧的 PRIME1/PRIME2 输出均 34,374 B、
SHA-256 `6dab32f2…`，严格软解 120/120；PRIME1 VE2 +120、CmaFree
回差 0。该路径不能同时开 `LIBVA_TRACE`，因为 libva 1.22 在 ESH 返回
`UNIMPLEMENTED` 后仍打印 FFmpeg 未初始化的 descriptor，trace 本身会崩溃。

system DMA-BUF 默认后，imported H.264 High UHD 的 VE2 encode/fetch
隔离默认启用，`LIBVA_CEDARC_ENC_UHD_IMPORT_ISOLATE=0` 可关闭。
65 帧和 600 帧四臂码流分别完全一致，600 帧严格软解 600/600；
串行尾速中位/最慢为 **20.140／19.951 fps**，隔离为
**28.536／27.741 fps**，最终默认臂 **29.290 fps**。历史 CMA-only
锁释放实验在 VE2 使用 imported backing 时触发连续 CMA 分配失败，2/3/4
面槽位、关闭 imported IOVA 缓存以及 2/8/16 帧预热均已撤回，
只保留作旧构建证据。证据在
`.qa/render-dmabuf-default-20261210/`、
`.qa/system-imported-uhd-isolate-20261210/`、
`.qa/renderd128-imported-uhd-20261210/` 与
`.qa/imported-transient-binding-20261210/` 与
`.qa/legacy-prime1-fallback-20261210/`。

#### AVC High UHD `rc=251`：flake‑3 结果与累计统计（2026-12-07）

`avcuhd-flake-3`（40 轮 × 2 包 = 80 次仪器化运行）**全部 rc=0／60 帧／SHA `593744fb…`／严格软解
ok**；中位 2,209 ms（采用包）／2,216 ms（基线包）；每次运行前后 `CmaFree` 仅在
**54,496–54,528 kB** 之间波动（≤32 kB），无失败样本。

累计（自有 UHD 路径）：

| 批次 | 运行数 | 失败 |
| --- | ---: | ---: |
| `encode-regress-1`（全用例 2 轮） | 4 | 1（基线，43 帧） |
| `encode-regress-2`（对调 3 轮） | 6 | 0 |
| `encode-regress-3`（`/dev/shm` 输入 1 轮） | 2 | 1（候选，37 帧、21.4 s） |
| `encode-regress-4`（6 轮） | 12 | 0 |
| `avcuhd-flake-1`（12 轮） | 24 | 0 |
| `avcuhd-flake-2`（20 轮） | 40 | 0 |
| `avcuhd-flake-3`（40 轮） | 80 | 0 |
| **合计** | **168** | **2（1.2%）** |

三个大样本仪器化批次（24＋40＋80＝**144 次**）**零失败**；两次失败都发生在 ≤4 次的小批次，且各自是
环境变化后的第一批（新 harness、输入迁到 `/dev/shm`）。

**结论（不变）**：仍未抓到带仪器的失败样本，因此**无法**判定是「动态表面池超过 3 块」还是
「CMA 余量／最大连续块不足」；成功运行中 CMA 无可见压力（恒约 54.5 MB，自有 UHD 三块约
37.6 MB，余量约 16 MB）。动态池与 `vaDestroyImage` 限速保持原样；运行器继续记录
`cma_before/after` 与失败时的 VA 报错行，供后续一旦复现时定因。

#### 内核更新后的编码回归与 `rc=251` 统计（2026-12-07，链-3）

链-3（`.qa/avc-1080p60-dmabuf-export/post-reboot-20261207-034000/`）在**新内核** boot
`c94da7a6-9ba0-4fe0-977f-f9ec85813b11`／kernel `6.6.98-23+implicit1+syncdedup1-aw2511` 上完成
门禁、编码回归、解码矩阵与 T2：

- 门禁通过（`/dev/cedar_dev_ve2`、render 节点、`media_procs=0`、VE IRQ ve0 450／ve2 0、`CmaFree` 54,008 kB）
- **编码回归与长期基线逐字节一致**：avc720 `da6757db…`、avc1080 `f2a23502…`、jpeg720 `642f3e1a…`、
  **avcuhd `593744fb…`（两包 rc=0／60 帧）**；hevc1080 两包 rc=218（HEVC Main 编码未上报，预期）
  → **新内核未引入编码回归**
- T2 触发复现（全新输入路径 + `CASES=avcuhd`）：2 次均 rc=0／60 帧（首个 44 s 为冷启动）→ 未复现

`rc=251` 累计更新：172 → **176 次运行 2 次失败（1.1%）**；仪器化运行 148 → **152 次零失败**，
仍无带仪器的失败样本 → 动态池与 `vaDestroyImage` 限速保持不变。

注意：板端在内核更新期间被多次重启并在**新旧内核之间切换**（`5dfa51f9…` 旧 → `36e52123…` 旧 →
`c94da7a6…` 新 → `b8eb47fc…` 旧）。链-3 的第 4 步（GstVA 归因）落在 `b8eb47fc…`（旧内核）上并被
重启打断，因此**跨 boot 的结果必须按 boot 归属解读**；内核最终稳定后需重跑一次完整验证
（已备好带逐步 timeout 的 `post-reboot-verify-v2.sh`）。

#### 链-4（v2，带逐步 timeout）的编码结论与 `rc=251` 统计（2026-12-07）

链-4 在 boot `b8eb47fc…`／kernel `6.6.98-23+implicit1-aw2511`（**旧内核**）上完成：

- 门禁通过；**编码回归与长期基线逐字节一致**（avc720 `da6757db…`、avc1080 `f2a23502…`、
  jpeg720 `642f3e1a…`、**avcuhd `593744fb…`**；hevc1080 两包 rc=218 预期）
- T2 触发复现 2 次均 rc=0／60 帧 → 未复现

`rc=251` 累计更新：176 → **178 次运行 2 次失败（1.1%）**；仪器化运行 152 → **154 次零失败**，
仍无带仪器的失败样本 → 动态池与 `vaDestroyImage` 限速保持不变。

本轮同时修掉两处自身问题：① `run-gstva-decode-tp.sh` 循环体末尾的 `[ $rc -ne 0 ] && tail …`
在 rc==0 时返回 1，叠加 `set -e` 使脚本在 default 变体后直接退出（`dmabuf` 变体从未执行）——
改为 `if … fi` 并显式 `return 0`；② 地址切换脚本会改写自身（bash 边读边执行导致运行期报错）——
现在跳过自身。**板端地址已统一为 `192.168.2.163`**（无需 HostKeyAlias，严格校验直接通过）。

#### `rc=251` 的三个仪器化样本与统计更新（2026-12-07，`avcuhd-flake-4`）

40 次仪器化运行中 **3 次失败**（采用包 2 次、基线包 1 次），签名完全一致：

| 包 | 帧 | 耗时 | `CmaFree` 前→后 | 失败点 |
| --- | ---: | ---: | ---:| --- |
| 采用 `de4494bc…` | 30 | 2,756 ms | 54,144→53,736 kB | `vaDeriveImage` surface 0x86 → `2 (resource allocation failed)` |
| 基线 `7eeccbd9…` | 25 | 16,670 ms | 53,488→53,600 kB | `vaDeriveImage` surface 0x72 → 同上 |
| 采用 `de4494bc…` | 21 | 1,148 ms | 53,600→53,736 kB | `vaDeriveImage` surface 0x62 → 同上 |

三次都发生在 **`hwupload` 的 `vaDeriveImage`**（不是编码/取包），且**运行前 `CmaFree` 均有
53.5–54.1 MB**，对自有 UHD 三块输入（约 37.6 MB）绰绰有余 → **排除「起始全局 CMA 余量不足」**。
两包都会失败（同一签名），说明与本会话的编码侧改动无关。

**累计统计**：178 → **218 次运行 5 次失败（2.3%）**；仪器化运行 154 → **194 次，其中 3 次失败**
（此前 154 次零失败）。本批失败率（7.5%）明显高于历史（约 1.1%），可能与当时板端环境
（另一会话同时在做内核相关工作、CMA 状态）有关。

**待判定的两个假设**（CMA 探针批次 `avcuhd-cma-probe-1` 正在采集）：① 输入池 3 块 **＋ FFmpeg
recon 面** 的合计瞬时需求超过可用 CMA；② **CMA 碎片化**（全局空闲 54 MB 但最大连续块
< 12,533,760 B）。探针记录运行期**峰值** `CmaFree`、ffmpeg 进程持有的 **dmabuf fd 并发数**
（输入池＋recon＋驱动缓存 dup）、以及失败时刻的 `/proc/buddyinfo` 与 `/proc/pagetypeinfo`。
**在定因前动态池与 `vaDestroyImage` 限速保持不变。**

#### CMA 探针结果：峰值 CMA 充足，指向碎片化（2026-12-07，`avcuhd-cma-probe-1`）

25 轮（采用包 `de4494bc…`，boot `b8eb47fc…`／旧内核）中 **2 次失败**（第 2、3 轮，均为
`vaDeriveImage` surface 0xd6 → `ALLOCATION_FAILED`）。仪器化数据：

| 指标 | 全部 25 轮 | 说明 |
| --- | --- | --- |
| 运行期最小 `CmaFree`（峰值占用） | **17,808 kB**（24 轮）／17,716 kB（1 轮） | 峰值占用约 46.6 MB（3 块输入 37.6 MB ＋ recon 等） |
| ffmpeg 进程最大 dmabuf/dma_heap fd 数 | **16**（全部 25 轮） | 输入池＋recon＋驱动缓存 dup＋heap 句柄 |
| 失败轮采样 | 53,488 → 30,048 → **17,808** → 17,808（fd 0→7→14→16→16） | 失败发生在峰值附近 |

**判读**：失败时仍剩 **17.8 MB**，而单次上传面分配只需 **12,533,760 B（12.24 MB）** → **总量足够**，
因此「输入池＋recon 合计需求超过可用 CMA」这一假设**不成立**（至少在总量层面）。剩下的主要解释是
**CMA 碎片化**：全局空闲 17.8 MB，但没有 ≥12.24 MB 的连续块。

**本轮证据的局限**：`/proc/buddyinfo` 快照是**运行结束后**抓的（不是失败瞬间），
`/proc/pagetypeinfo` 因权限不足未取到（`Permission denied`）。因此还需探针 v2：在采样循环内
同步抓 `buddyinfo`，并用 `sudo` 只读抓 `pagetypeinfo` 的 CMA 行，才能在**失败瞬间**确认最大连续块。

**累计统计**：218 → **243 次运行 7 次失败（2.9%）**；仪器化 194 → **219 次，其中 5 次失败**。

#### `rc=251` 根因：CAM 空闲充足但碎片化（2026-12-07，探针 v2 的 `pagetypeinfo` 证据）

探针 v2 在采样循环内用 `sudo` **只读**抓 `/proc/pagetypeinfo`（采样时刻正处于编码运行中）：

```
Node 0, zone   DMA, type   CMA    0  0  3  5  1  1  0  0  1  0  4
Node 0, zone Normal, type  CMA    0  0  0  0  0  0  0  0  0  0  0
Number of blocks type ... CMA:  Node 0, zone DMA = 32
```

- CMA 全部位于 **DMA zone**（Normal zone 的 CMA 空闲块为 0）；CMA 区共 **32 个 pageblock = 64 MB**
  （与 `CmaTotal` 65,536 kB 一致）。
- 运行期空闲 CMA 约 **18.6 MB**（4×order10=4 MB、1×order8=1 MB，加若干 order2–5 小块），
  **总量大于单次上传面所需的 12,533,760 B（12.24 MB）**。
- 但**最大连续空闲块只有 order 10（1,024 页 = 4 MB）**；12.24 MB 需要 3,060 页的**物理相邻**连续区间，
  碎片化时不存在 → `vaDeriveImage` 分配失败（`VA_STATUS_ERROR_ALLOCATION_FAILED`）。

**结论**：`rc=251` 的根因是 **CMA 碎片化**，不是总量不足：峰值时自有 UHD 三块输入（37.6 MB）＋
FFmpeg recon 面等占用约 46.6 MB，剩余约 18 MB 分散为 4 MB 级块。失败与包无关（两包同样出现）、
与本会话编码侧改动无关。

**候选缓解（尚未实施，需各自验证）**

1. **分配失败时等待并重试**：`vaDeriveImage` 为上传面分配失败时，先等待编码器空闲／租约归还
   （使一块 12.24 MB 释放并可能与相邻块合并），有限次重试后再返回 `ALLOCATION_FAILED`——把瞬时
   碎片化失败变成短等待，不改变池策略。
2. **降低峰值占用**：例如把输入池从 3 块降到 2 块，释放 12.24 MB 连续空间（会牺牲吞吐，需评估）。
3. **提前预留**：编码器打开时在 CMA 尚未碎片化时预留第 4 块（提高峰值占用，但避免中途分配）。

在任一方案验证前，**动态池与 `vaDestroyImage` 限速保持不变**。探针 v2（30 轮）仍在采集失败瞬间的
连续性快照以进一步确认。

#### 探针 v2（30 轮，运行期内同步抓连续性）：0 次失败（2026-12-07）

`avcuhd-cma-probe-2`（采用包 `de4494bc…`，boot `b8eb47fc…`／旧内核）**30 轮全部 rc=0／60 帧**，
`sha=593744fb…` 与长期基线一致；**未出现失败瞬间快照**（本批无失败）。但每轮指标与探针-1 完全一致：

| 指标 | 30 轮全部 |
| --- | --- |
| 运行期最小 `CmaFree` | **17,808 kB**（每轮相同） |
| ffmpeg 最大 dmabuf/dma_heap fd 数 | **16**（每轮相同） |
| 每轮采样数（含 buddyinfo + `sudo` 只读 pagetypeinfo） | 96–112 |

**对根因判定的意义**：成功轮的峰值总空闲量（17,808 kB）与失败轮**完全相同**，而单次上传面分配需要
12,533,760 B（12.24 MB）→ 成功/失败的差异**不可能来自总量**，只能是**连续性**（失败瞬间没有
≥3,060 页的物理相邻区间）。这与运行中 `pagetypeinfo` 的快照（`Node 0, zone DMA, type CMA
0 0 3 5 1 1 0 0 1 0 4`，最大连续块 order 10 = 4 MB）一致。

**局限**：探针 v2 在无失败时按设计删除了板端暂存（`trap … rm -rf`），因此成功轮的**运行期**
连续性样本未留存；失败瞬间的连续性快照本批没有产生。缓解方案验证时将改用保留样本的探针。

**累计统计**：243 → **273 次运行 7 次失败（2.6%）**；仪器化 219 → **249 次，其中 5 次失败**。

#### `rc=251` 缓解：上传面分配的有限重试（已实现，2026-12-07）

**根因**（见上）：`vaDeriveImage` 为上传面申请一个物理连续的 CMA 区间（UHD 为 12,533,760 B），
失败时**并非总量不足**（峰值仍剩约 17.8 MB），而是 **CMA 碎片化**——运行中
`pagetypeinfo` 显示 `Node 0, zone DMA, type CMA 0 0 3 5 1 1 0 0 1 0 4`，最大连续空闲块仅
order 10（4 MB）。

**改动**（`src/va_driver/upload.rs`，仅 `derive_image` 入口；`derive` 语义不变）：

- 新增 `derive_retry(d, surface, image, encode_uhd, allocate, attempts, pause, guard)`：仅当
  `derive` 返回 `VA_STATUS_ERROR_ALLOCATION_FAILED` 时重试，最多 `UPLOAD_ALLOC_ATTEMPTS = 8` 次；
  其余状态立即返回。
- 每次重试之间**释放全局锁**等待：先 `wait_encoder_timeout(d, guard, 12 ms)`（等在飞的 VE2 帧结束），
  再 `sleep 4 ms`（让客户端归还上传租约），然后重新取锁。等待期间锁被释放，因此归还租约/结束编码的
  线程可以推进并释放、合并 CMA。
- 最坏额外延迟约 **112 ms**（7 次等待 × 16 ms），**只在分配失败的路径上**；持续失败仍返回
  `ALLOCATION_FAILED`，不改动态池上限（≤3）与 `vaDestroyImage` 限速。
- `derive` 在分配失败时不改动任何状态（`last_id`、`backing`、`upload`、`image` 均未写入），
  因此重试是幂等的；每次尝试都会重新做 `find_surface`/`eligible`/`have_ids` 校验。

**离线验证**（开发容器，干净 `RUST_CHECK_DIR`）：`make rust-check-submit rust-check-encode` rc=0；
完整 `cargo test --lib` **46 passed / 0 failed**，含新用例
`upload_allocation_failure_retries_then_recovers_or_reports`（前两次分配失败、第三次成功 → 返回 0、
`last_id` 不泄漏；持续失败 → 3 次尝试后仍返回 `ALLOC`、状态不变）。

**候选包**：`libva-cedarc_0.1.0-16~uploadretry1_arm64.deb`（`.qa/avc-1080p60-dmabuf-export/upload-retry.deb`，
419,228 B，SHA `8c9a2ae5f059bd62`，驱动 `.so` `6260f89586c677cf`；采用包 `.so` 为 `64db6ed775738667`）。
板测结果见下节。

#### 上传面重试候选的板测结果（2026-12-07，同 boot `b8eb47fc…`／旧内核）

候选包 `8c9a2ae5…`（`~uploadretry1`）对采用包 `de4494bc…`，同一主机锁批次：

**1) 全量编码回归（3 轮 × 2 包）——无回归，逐字节一致**

| 用例 | 新包 SHA | 采用包 SHA | 判定 |
| --- | --- | --- | --- |
| avc720 | `da6757db…` | `da6757db…` | 一致，`strict_decode=ok` |
| avc1080 | `f2a23502…` | `f2a23502…` | 一致，`strict_decode=ok` |
| jpeg720 | `642f3e1a…` | `642f3e1a…` | 一致，`strict_decode=ok` |
| avcuhd | `593744fb…` | `593744fb…` | 一致，`strict_decode=ok` |
| hevc1080 | rc=218 | rc=218 | 两包同为既有预期（HEVC Main 编码阻塞） |

**2) avcuhd 30 轮 A/B（60 次）——两包均 0 失败**：统计功效不足（按历史约 2.6% 期望约 1.5 次），
**不能作为缓解有效的证据**，也不再继续采样。

**3) 强制分配失败（holder 持有 `/dev/dma_heap/linux,cma` 6×4 MiB，`CmaFree` 29,952 kB）**

| 包 | 三轮结果 | 耗时 |
| --- | --- | ---: |
| 新包 | `rc=251` @ 帧 9／4／4 | 683／497／452 ms |
| 采用包 | `rc=251` @ 帧 32／5／4 | 1,344／512／466 ms |

两包签名相同（`vaDeriveImage` → `2 (resource allocation failed)`），**新包未挂死、未自旋、仍返回
`ALLOCATION_FAILED`**，耗时与采用包同量级（重试上界约 +112 ms 未造成可见拖长）；holder 退出后
`CmaFree` 回到 53,640 kB，板端无残留。

**判定（诚实结论）**

- 改动**安全且无回归**：回归逐字节一致；必然失败时仍有界返回错误；离线确定性用例覆盖
  「瞬时失败后恢复」。
- **板端收益未获证实**：自然失败 60 次 0 次；强制压力测试中内存被真实占用，等待无法创造内存，
  因此该实验只能验证失败契约，**不能**证明「碎片化瞬时失败被重试救回」。
- 保留该改动于工作区（未提交）：只在失败路径生效、不影响吞吐与输出；其收益可在后续正常运行中
  **顺带观察**，不再为它做专门采样。

#### 上传重试的收益实测：0 次救回，尝试次数 8 → 2（2026-12-07）

用临时 instrumentation（`LIBVA_CEDARC_UPLOAD_RETRY_TRACE=1`，测量包 `bd91b1b321180480`，
**源码已还原**）跑 60 轮 AVC High UHD 自然工况（同 boot `b8eb47fc…`）：

```
SUMMARY rounds=60 ok=59 rc_nonzero=1 retry_started=7 recovered=0 failed=1
round=1 rc=251 frames=57 elapsed_ms=47573 retry_started=7 recovered=0 failed=1
      cedarc upload retry: outcome=failed attempts=8 surface=246
```

- 抓到 **1 次自然分配失败**：重试路径确实被触发（7 次重试＝8 次尝试），**8 次全部失败、0 次救回**；
- 该轮耗时 **47.6 s**（正常约 2.2 s；历史无重试的失败轮为 1.1–16.7 s）——失败路径被放大约 8 倍
  （CMA 分配在真实耗尽时本身很慢，重试把它乘了 8）。

**决定：保留机制但把 `UPLOAD_ALLOC_ATTEMPTS` 由 8 降到 2**（一次「等编码器空闲 12 ms + 4 ms」后的重试）：

- 离线用例仍覆盖「瞬时失败后恢复」与「持续失败仍返回 `ALLOCATION_FAILED`」；
- 强制失败复测（holder 持有 24 MiB CMA，包 `e9f9c2b3…`）：`rc=251`、耗时 498／1,302 ms，
  仍有界返回、未挂死；
- 收益至今**未证实**（自然失败 1 次、重试 0 次救回）；保留 1 次重试是为瞬时碎片化留一次机会，
  同时把失败路径的放大倍数限制在 2 倍。

#### MJPEG UHD 编码的驱动可控分账复核：上传映射（2026-12-07）

既有分账把驱动可控部分记为约 6.8%。用临时 instrumentation（`LIBVA_CEDARC_UPLOAD_MAP_TRACE=1`，
测量包 `361825c4…`，**源码已还原**）对 60 帧 MJPEG Baseline UHD（输出 45,356,610 B，与长期基线
逐字节一致）逐项计时：

| 操作 | 次数 | 单次 | 合计 | 占整轮 2,829 ms |
| --- | ---: | ---: | ---: | ---: |
| `mmap`（`upload_map`） | 60 | 81.8 µs | 4.9 ms | 0.2% |
| **`munmap`（`upload_munmap`）** | 60 | **1,779 µs** | **106.8 ms** | **3.8%** |
| DMA sync（start＋end） | 120 | 562 µs | 67.5 ms | 2.4% |
| **合计** | | | **179.2 ms** | **6.3%** |

第二轮为 `munmap` 2,047 µs/次、`sync` 618.9 µs/次，合计约 7.1%——与「驱动可控约 6.8%」吻合。

**读法**：主导项是 **`munmap`**（每次约 1.8–2.0 ms，12.24 MB 区域的页表拆除＋TLB 击落），
`mmap` 几乎免费；DMA sync 是 `vaMapBuffer2`／`vaUnmapBuffer` 合同要求的同步括号，**不可缓存**。
上传路径目前**没有任何映射缓存**——每次 `vaMapBuffer2` 都重新 `mmap`、`vaUnmapBuffer` 都 `munmap`。

**可优化空间（未实施）**：按 surface 缓存上传映射（键＝fd 身份＋尺寸），`vaMapBuffer2` 仍做
sync start、`vaUnmapBuffer` 仍做 sync end，只缓存 mmap/munmap；失效点必须是 backing 释放、
surface 销毁、fd 变更与驱动收尾。预期可回收约 3.8–4.3%（`munmap`）＋ 0.2%（`mmap`），
另可能连带省掉客户端写入时的首次缺页开销（未测）。需要的验证：编码回归逐字节一致
（avc720／avc1080／jpeg720／avcuhd／jpeg-uhd）、map/unmap 合同用例（缓存命中/失效/释放）、
以及同 boot 交错 A/B。

#### 上传映射缓存：已实现、实测无收益、已回退（2026-12-07）

上节分账显示 MJPEG UHD 的驱动可控 6.3% 中 `munmap` 占 3.8%（每次 1.8–2.0 ms）。据此实现了
按 surface 保留一个 CPU 视图的缓存（键＝fd＋size；`vaMapBuffer2`／`vaUnmapBuffer` 仍按合同开合
DMA sync 括号；`drop_upload_cache()` 在每处 `cc_surface_drop` 之前与 `cleanup_uploads` 收尾调用），
宿主新增缓存合同用例，`cargo test --lib` 53 passed、门禁 rc=0。

**板端结果**

- 编码回归 **5 用例逐字节一致**（avc720 `da6757db…`、avc1080 `f2a23502…`、jpeg720 `642f3e1a…`、
  avcuhd `593744fb…`，均 `strict_decode=ok`；hevc1080 两包同为 rc=218 预期）；
- MJPEG UHD 输出字节保持 **45,356,610**；
- **两包交错 A/B（6 轮）无收益**：采用包中位 2,826 ms（2,815–2,868），缓存包中位 2,828 ms
  （2,807–2,867），**中位 −0.0%，缓存包仅 2/6 轮更快**。

**结论与处置：已回退。** 分账里量到的 `munmap` 时间**不在关键路径上**（与 VE2 编码重叠），
因此省掉它不改变整轮耗时；而缓存会引入映射生命周期风险（任一失效点遗漏即可能留下陈旧视图）。
回退后树保持已验证状态：25 µs 轮询、`UPLOAD_ALLOC_ATTEMPTS=2`、Phase 1 默认门控均在，
`cargo test --lib` **52 passed**、门禁 rc=0。

**给后续的读法**：驱动函数内计时（分账）不等于整轮收益；**任何改动都必须用交错 A/B 验证端到端**。
本会话已有两例（显示归还按租约标记、上传映射缓存）都是分账指标改善但端到端无收益或更慢。
MJPEG UHD 3 轮（字节须保持 45,356,610）、与采用包的 A/B。

#### 验证链 v2 首次完整执行中的编码两步（2026-12-07，同 boot 基线）

boot `b8eb47fc…`／kernel `6.6.98-23+implicit1-aw2511`，pkg=0＝当前树 `current-tree.deb`（`850f19d204790abe`），
pkg=1＝会话开始时的基线 `jpeg-owned-gate.deb`（`de4494bc…`）；两包驱动均为已验证构建。

| 工况 | pkg=0 | pkg=1 | 码流 SHA | 严格软解 |
| --- | --- | --- | --- | --- |
| avc720 | rc=0 · 60 帧 · 30,946 ms（含 746 MB 重传） | rc=0 · 60 帧 · 1,884 ms | `da6757db5a522eee`（两包一致） | ok |
| avc1080 | rc=0 · 60 帧 · 1,000 ms | rc=0 · 60 帧 · 977 ms | `f2a2350217c5c4a1`（一致） | ok |
| jpeg720 | rc=0 · 60 帧 · 760 ms | rc=0 · 60 帧 · 730 ms | `642f3e1ab4f5bfc4`（一致） | ok |
| hevc1080 | **rc=218 · 0 字节** | **rc=218 · 0 字节** | `e3b0c442…`（空） | **FAIL** |
| avcuhd | rc=0 · 60 帧 · 2,308 ms | rc=0 · 60 帧 · 2,301 ms | `593744fb73cf9a69`（一致） | ok |

`trigger-t2`（rc=251 触发复现，独立输入路径强制重传 746 MB）：avcuhd 两包均 rc=0、SHA 同为
`593744fb73cf9a69`，pkg=0 3,200 ms（含重传）对 pkg=1 2,319 ms。

**hevc1080 编码在两包上完全相同地失败**，与既有记录一致（SDK：ctx 1920×1088 对 1080 输入、
`pic_init_qp=30` 对钉值 26、`hevc_pps` 拒绝 SDK PPS、忽略客户端 QP），**不是本次改动的回归**。
本次运行前板端 `/dev/shm` 输入暂存已清理，故编码回归与 T2 两步各自重新上传了 746 MB 输入。

#### 新内核上的编码回归与 T2 复测（2026-12-07，boot `08f1b4af…`／kernel `6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511`）

链 `post-reboot-20261207-142328` 的 encode-regress（rc=0，103 s，含 746 MB 重传）：

| 工况 | pkg=0（当前树 `850f19d2…`） | pkg=1（基线 `de4494bc…`） | SHA | 严格软解 |
| --- | --- | --- | --- | --- |
| avc720 | rc=0 · 60 帧 · 46,952 ms（含重传） | rc=0 · 60 帧 · 661 ms | `da6757db5a522eee`（一致） | ok |
| avc1080 | rc=0 · 60 帧 · 970 ms | rc=0 · 60 帧 · 1,003 ms | `f2a2350217c5c4a1`（一致） | ok |
| jpeg720 | rc=0 · 60 帧 · 700 ms | rc=0 · 60 帧 · 627 ms | `642f3e1ab4f5bfc4`（一致） | ok |
| hevc1080 | **rc=218 · 0 字节** | **rc=218 · 0 字节** | 空 | **FAIL**（既有 SDK 阻断，非回归） |
| avcuhd | rc=0 · 60 帧 · 2,281 ms | rc=0 · 60 帧 · 2,280 ms | `593744fb73cf9a69`（一致） | ok |

链内 T2（独立输入路径强制重传）**两包同 rc=251**：`Failed to create image for surface 0x1: 20
(the requested function is not implemented)` → `hwupload -5`。**复测（同 boot／同内核）两包均 rc=0**：
60 帧、SHA 同为 `593744fb73cf9a69`、严格软解 ok（2,460／2,343 ms）。该次 rc=251 与同时段解码失败的
瞬时干扰同源（板端 dmesg 有另一会话的 HDMI/显示重配），不是新内核回归。

##### 完整链通过记录中的编码两步（`post-reboot-20261207-151327`，同 boot `08f1b4af…`／同内核）

- encode-regress（rc=0）：avc720 627／661 ms、avc1080 970／935 ms、jpeg720 732／729 ms、avcuhd 2,209／2,184 ms，
  四工况两包 SHA 完全一致（`da6757db…`／`f2a23502…`／`642f3e1a…`／`593744fb…`）且严格软解 ok；
  hevc1080 两包同 rc=218（既有 SDK 阻断，非回归）。
- T2（rc=0）：avcuhd 两包 rc=0、60 帧、SHA `593744fb73cf9a69` 一致、严格软解 ok
  （pkg=0 10,403 ms 含 746 MB 重传，pkg=1 2,211 ms）。⇒ 14:23 那次两包 rc=251 确认为瞬时干扰。

##### MJPEG UHD 编码在新内核上的复测（2026-12-07，boot `08f1b4af…`／kernel `…+syncdedup1+dmabatch2-aw2511`）

`run-jpeg-uhd-ab.sh 5`（两包逐轮交错；复用 `/dev/shm/cedar-jpeg-uhd-input` 暂存输入，无 746 MB 重传）：
10 次全部 rc=0，输出均 **45,356,610 B**（与原生逐字节一致）。

| 包 | 五轮 elapsed_ms | 中位 | 中位 fps |
| --- | --- | ---: | ---: |
| a＝`current-tree.deb`（`850f19d2…`） | 2,716／2,861／2,858／2,798／2,758 | 2,798 | **21.444** |
| b＝`jpeg-owned-gate.deb`（`de4494bc…`） | 2,815／2,815／2,716／2,719／2,754 | 2,754 | 21.786 |

a 仅 1/5 轮更快、中位慢 1.6% ⇒ **两包在噪声内等价**（都含 JPEG IOVA 缓存＋熵扫描＋自有表面限定）。
绝对值 21.4–21.8 fps 与旧 boot 的 20.921／21.209 一致（+1～3%，在重复测量波动内）；
对原生 26.94 fps（旧 boot 实测）的差距约 **−19%～−20%**（旧 boot 记为 −21%）⇒ **新内核未改变该差距**，
也未改变「驱动可控 6.3% 不在关键路径」的既有结论。

##### 原生 MJPEG UHD 基准在当前 boot 的复测（2026-12-07，boot `08f1b4af…`／kernel `…+syncdedup1+dmabatch2-aw2511`）

旧 boot 的 26.941 fps 来自配对 HIL（`.qa/encode-mjpeg-64m-paired-hil.uBc705La`，boot `9737f7dd…`）；其板端 stage
（`$HOME/cedarc-matrix.1PsXNXgO`）已不存在，且 `run-paired.py` 把 boot 钉死、私有 VA 臂 `encode_prime` 本地也已无，
故整套配对**无法直接复跑**。改为只跑**原生臂**（`build/native_mjpeg`，aarch64；依赖 `libvencoder.so`／`libMemAdapter.so`／
`libavutil.so.59`；heap `/dev/dma_heap/linux,cma`；输入为进程内生成的 60 帧交替两图）：

| 轮 | rc | frames/returned | payload | IRQ ve0/ve2 | 输出 SHA256 | fps |
| --- | --- | --- | ---: | --- | --- | ---: |
| 1 | 0 | 60/60 | 45,356,610 | 0 / +60 | `35a4344c…3d87` | 23.443 |
| 2 | 0 | 60/60 | 45,356,610 | 0 / +60 | `35a4344c…3d87` | 23.747 |
| 3 | 0 | 60/60 | 45,356,610 | 0 / +60 | `35a4344c…3d87` | 23.731 |

中位 **23.731 fps**（最慢 23.443）；三轮输出 SHA 与历史配对 HIL 的 `expected=35a4344c…` **完全一致**（内容同一）；
板端 `refs=0`／`media=0`，暂存已清理。

**差距口径修订**：同 boot、同内容下，当前树包（官方 FFmpeg＋`hwupload`，746 MB 文件输入）中位 **21.444 fps**
对原生 **23.731 fps** → **−9.6%**。旧文档的 **−21%** 是「旧 boot 的 VA 20.921／21.209」对「旧 boot 配对原生 26.941」
跨 boot 相减的结果，而本次原生在同 boot 上只有 23.731（比旧 boot 低约 12%）。
**边界不同不可算倍速**：原生计时含 SDK 输入归还与取放包、输入进程内生成并用 vendor external fd；VA 侧为官方 FFmpeg
读 746 MB 文件＋`hwupload`＋flush 到 EOF；两者都排除填充、写结果、校验与收尾。

##### MJPEG UHD 编码分账在新内核上的复测（2026-12-07，boot `08f1b4af…`／kernel `…+syncdedup1+dmabatch2-aw2511`）

`observe-writer.so`（LD_AUDIT）追迹一次 60 帧 MJPEG UHD（当前树包 `850f19d2…`，输出 **45,356,610 B**，
`elapsed_ms=2864`），并用**同一分析器**与历史 `jpeg-uhd-trace-5`（旧 boot、采用包 `de4494bc…`）对比：

| 指标 | trace-5（旧 boot） | 本次（新内核） | 变化 |
| --- | ---: | ---: | --- |
| 追迹 span（含启动事件） | 2,783.2 ms（46.386 ms/帧） | 2,811.1 ms（46.852） | +1.0% |
| VE2 `VideoEncodeOneFrame`（n=60） | 32.845 ms/帧（70.8%） | 32.784（70.0%） | −0.2% |
| `__EncAdapterMemFlushCache`（n=315） | 4.283（9.2%） | 4.175（8.9%） | −2.5% |
| `DMA_BUF_IOCTL_SYNC`（n=316） | 4.249（9.2%） | 4.140（8.8%） | −2.6% |
| `driver_dma_sync`（n=120） | 1.281（2.8%） | 1.351（2.9%） | +5.5% |
| `driver_munmap`（n=60） | 2.066（4.5%） | 2.191（4.7%） | +6.0% |
| `vaMapBuffer`（n=120） | 1.540（3.3%） | 0.705（1.5%） | −54% |
| `av_read_frame`（n=61） | 9.598（20.7%） | 9.482（20.2%） | −1.2% |
| `vaEndPicture` 未覆盖：首个 SDK 调用前／子调用之间／末个调用后 | 0.303／0.379／1.665 ms/帧 | 0.387／0.407／1.641 | ≈ |
| 驱动可控候选（未覆盖＋munmap＋IOVA get/free） | 4.519 ms/帧（9.7%） | 4.722（10.1%） | +4.5% |

**结论：拆分在新内核上仍成立**——VE2/SDK 约 70%、缓存 flush 约 8.9%、DMA-BUF 同步约 8.8%、`driver_munmap` 约 4.7%、
驱动可控候选约 10%，各项与旧 boot 相差 ≤0.5 pp（`vaMapBuffer` 反而减半）。因此与原生的剩余差距仍属
**SDK 内部与客户端上传/读写**：既不是新内核引入的回归，也没有出现新的驱动侧杠杆。

**口径说明**：本分析器的 span 含启动事件，故百分比与旧文档按 2,631.2 ms span 算出的 74.9%／6.8% 不同；
此处只做**同一分析器的新旧对比**，不复用旧百分比。

#### HEVC Main 编码 `rc=218` 根因取证（2026-12-07，boot `08f1b4af…`，驱动 `5f766d0c…`）

**更正**：此前把 HEVC Main 编码归为「SDK 能力不足（两包同 rc=218）」——**该归类错误**。
同包、同输入（1920×1080 testsrc2→NV12，60 帧）、同一 ffmpeg 管线（`-vaapi_device /dev/dri/renderD128
-vf format=nv12,hwupload -c:v hevc_vaapi -profile:v main -level:v 4 …`）的对照：

| 条件 | rc | ffmpeg 关键日志 | 结论 |
| --- | ---: | --- | --- |
| 默认（不设开关） | **218**（=−38 `AVERROR(ENOSYS)`） | `No usable encoding entrypoint found for profile VAProfileHEVCMain (17)` | **我方驱动不上报该 profile 的编码入口**——`src/va_driver.rs:355-360` 把 `CC_CAP_ENC_HEVC` 门禁在 `LIBVA_CEDARC_HEVC_ENCODE_EXPERIMENTAL=1` 之后（另需 `cc_encode_available()`：VE2＋CMA 可访问）。属「未验证组合不默认上报」策略，**不是 SDK 能力不足** |
| `LIBVA_CEDARC_HEVC_ENCODE_EXPERIMENTAL=1` | **251**（=−5） | `Failed to begin picture encode issue: 6 (invalid VASurfaceID)` → `Encode failed: -5` | 过了能力门禁后，**`vaBeginPicture` 返回 `VA_STATUS_ERROR_INVALID_SURFACE`(6)**——实验路径本身有驱动侧缺陷 |

**代码层候选（已读代码，尚未用诊断构建定位到具体条件）**：`begin()`（`src/va_driver/submit.rs:75-96`）
在编码路径返回 `SURFACE` 的条件为 `s.is_null()`、`(*s).enc_reconstruction_owner != 0`、
`((*s).hevc_main8_target && !hevc8)`（编码时 `hevc8 = decoding && …` 恒为 false，但该标志只在**解码**
上下文置位）、或 `encode::input_geometry_status(d, s, None) != 0`。后者只有三条接受路径：UHD 专属分支、
`target_size_matches(input, w, h, **CC_CODEC_H264**)`（H.264 下要求精确相等）、以及只对
`VAProfileH264High`＋1920×1088 上下文／1920×1080 输入的特例——**没有 HEVC Main 编码的几何接受路径**。

⇒ 结论：HEVC Main 编码缺口 = ① 我方 opt-in 策略（默认不上报，正确）＋ ② 实验路径的驱动侧缺陷
（`vaBeginPicture` 报 INVALID_SURFACE）。**不因此上报该能力**；修复需要先定位具体条件，再按规范做完整
验证（实际输出验 codec/profile/level/帧型 GOP/参数集、全帧严格软解、IDR 携带 VPS/SPS/PPS 且单一 IDR slice）。

##### `vaBeginPicture` INVALID_SURFACE 的具体条件（诊断构建，已撤销）

诊断构建 `hevcencprobe.deb`（驱动 `d433d095…`，`LIBVA_CEDARC_ENC_BEGIN_TRACE=1`）在
`LIBVA_CEDARC_HEVC_ENCODE_EXPERIMENTAL=1` 下跑同一条 ffmpeg 管线，追迹为：

```
ENC_SURF_TRACE format=1 w=1920 h=1080 n=1 nattrs=2      ← 输入表面（可见尺寸）
ENC_SURF_TRACE format=1 w=1920 h=1088 n=1 nattrs=2      ← 重建表面（1088 行）
ENC_CTX_TRACE profile=17 entrypoint=6 encode=true w=1920 h=1088 n_targets=0
ENC_BEGIN_TRACE target=1 found=true decoding=false profile=17 ctx=1920x1088 surf=1920x1080
              fd=7 owner=0 main8t=false imported=false upload_state=2 leased=false
              enc_input=true geo=6 exact_h264=false
```

⇒ **唯一命中的条件是 `encode::input_geometry_status(d, s, None) == SURFACE(6)`**；
`s.is_null()`、`enc_reconstruction_owner`、`hevc_main8_target` 全部排除（`found=true`、`owner=0`、`main8t=false`）。
机制：ffmpeg 把 HEVC 上下文按 **1920×1088** 对齐，而 hwupload 的输入表面保持 **1920×1080**；
`target_size_matches(s, w, h, **CC_CODEC_H264**)` 在 H.264 下要求**精确相等**（其它 codec 才允许 32 对齐填充）
⇒ `exact_h264=false`；随后的兜底特例要求 `(profile, w, h) == (VAProfileH264High, 1920, 1088)`
⇒ HEVC Main（17）被拒。表面本身是**已完成的合法上传**（`upload_state=2`＝CmaReady、`imported=false`、
`enc_input=true`、`fd=7`），只是几何门禁没有 HEVC 路径。

⇒ 修复方向：把「1920×1088 上下文 ＋ 1920×1080 输入」这一形状对 HEVC Main 也接纳，并沿用同样的证明
（非 imported、CmaReady、`upload_encode_input`、backing 布局与 `upload_layout` 一致）；
**之后必须按规范做完整验证**（实际输出核对 codec/profile/level/帧型 GOP/参数集、全帧严格软解、
IDR 携带 VPS/SPS/PPS 且单一 IDR slice、P 使用已接受 PPS、`cc_va_enc_validate_packet()` 门禁），
验证完成前**仍不上报该能力**（默认仍由 `LIBVA_CEDARC_HEVC_ENCODE_EXPERIMENTAL` 门禁）。

诊断已撤销；撤销后重建的驱动 SHA `5f766d0c…` 与已验证的 `vp8reuse.deb` 逐字节一致。

#### HEVC Main 编码：完整根因链（2026-12-07，驱动 `8909dd36…`）

1. **默认**：`No usable encoding entrypoint found for profile VAProfileHEVCMain (17)` → `rc=218`（−38 ENOSYS）。
   根因：`src/va_driver.rs:355-360` 把 `CC_CAP_ENC_HEVC` 门禁在 `LIBVA_CEDARC_HEVC_ENCODE_EXPERIMENTAL=1` 之后
   （另需 `cc_encode_available()`：VE2＋CMA 可访问）⇒ **策略性不上报**，非 SDK 能力不足。
2. **实验开关下**（诊断构建定位）：`vaBeginPicture` 返回 `INVALID_SURFACE`(6) ——
   `input_geometry_status()` 没有 HEVC 路径：`target_size_matches(..., CC_CODEC_H264)` 要求精确相等，
   而 ffmpeg 的 HEVC 上下文按 1920×1088 对齐、输入表面保持 1920×1080；兜底特例只对
   `VAProfileH264High`＋1920×1088 生效。
3. **实验性补上该几何分支后（已回退）**：失败推进到 `vaEndPicture` 返回 `ATTR_NOT_SUPPORTED`(10) ——
   `validate_hevc()`（`src/va_encode.rs:270`）只接受**极窄参数子集**：`profile_idc==1`、`chroma==1`、
   无 seq/pic/slice options、`amp==0`、`sao!=0`、`min_cb_log2_minus3==0`、`cb_log2_delta==2`、
   `min_tb_log2_minus2==0`、`tb_log2_delta==3`、`transform_depth_inter/intra==3`、单 slice、
   IDR NAL 19/20 或 P NAL 1、`current.flags==0`、`collocated_idx==0xff`、`cu_qp_delta!=0`、
   `loop_filter_across_slices!=0`、`hierarchical_level_plus1<=1`、`pps_id==0`、**`pic_qp==26`**、
   `merge_candidates==5`、`sao_luma==sao==sao_chroma`、参考列表校验。ffmpeg `hevc_vaapi` 的参数落在子集外
   ⇒ **预期拒绝，不是缺陷**。

⇒ 结论：HEVC Main 编码**维持不上报**；几何分支无端到端价值（失败只是从 begin 推到 end）已回退，
树回到已验证状态（重建驱动 SHA `8909dd36…` 与 `getimage.deb` 一致；`cargo test --lib` 53 passed、
`rust-check-submit` 22 passed）。要验证该路径，需要**能精确发出受支持子集参数的客户端**（专用 QA 编码客户端），
而非 ffmpeg 默认参数。

#### 编码侧复核（最终树 `getimage.deb`，驱动 `8909dd36…`，2026-12-07，boot `08f1b4af…`）

**编码回归**（`run-encode-regress.sh 1 getimage current-tree`，含 UHD owned-path）：`avc720`／`avc1080`／`jpeg720`／`avcuhd`
两包**输出字节与 SHA 完全相同**（`da6757db…`／`f2a23502…`／`642f3e1a…`／`593744fb…`）且 `strict_decode=ok`；
`hevc1080` 两包仍 `rc=218`（默认不上报）⇒ **编码路径未受解码侧三项改动与 `vaCreateImage`／`vaGetImage` 影响**。

**MJPEG UHD 同 boot 两包交错 A/B**（5 轮，60 帧，两臂均 45,356,610 B、SHA `35a4344c509f6ec3`、`strict_decode=ok`、`irq_ve2=60`）：

| 包 | 驱动 | 5 轮 fps | 中位 |
| --- | --- | --- | ---: |
| base `current-tree` | `039723c3…` | 21.023／20.675／21.292／20.972／21.194 | **21.023** |
| cand `getimage` | `8909dd36…` | 22.338／21.224／21.763／20.862／22.002 | **21.763** |

cand 4/5 轮更快、中位 +3.5%——但改动全在解码侧（映射缓存只作用于只读租约；编码客户端不调用 create/get image），
**无机制可解释，按噪声处理，不计为收益**。

**`observe-writer` 追迹分账**（getimage）对比历史（`jpeg-uhd-trace-20261207-155053`，同一分析器）：

| 项 | 本次 (getimage) | 历史 |
| --- | ---: | ---: |
| span | 3,102.8 ms（51.713 ms/帧） | 2,811.1 ms（46.852 ms/帧） |
| **VE2 `VideoEncodeOneFrame`** | **32.812 ms/帧** | 32.784 ms/帧 |
| `__EncAdapterMemFlushCache` | 4.198（n=315） | 4.175（n=315） |
| `DMA_BUF_IOCTL_SYNC` | 4.163（n=316） | 4.140（n=316） |
| `driver_munmap` | 1.749 | 2.191 |
| `driver_dma_sync` | 1.084（n=120） | 1.351（n=120） |
| `vaMapBuffer2` / `vaMapBuffer` | 0.766（n=60） | 0.705（n=120） |
| 驱动可控候选 | **4.050 ms/帧（占 span 7.8%）** | 4.722（10.1%） |

span 差异来自**客户端 I/O**（`av_interleaved_write_frame` 11.362 对 3.459 ms/帧），非驱动；**VE2 编码调用基本相同**。
⇒ **无新的驱动侧杠杆**；−9.6%（21.444 对同 boot 原生 23.731 fps，计时边界不同）仍由 VE2≈32.8 ms/帧＋客户端读写主导。

#### HEVC Main 编码：专用 QA 客户端把参数门禁跑通，失败推进到 SDK 编码调用（2026-12-07）

**客户端**：`.qa/avc-1080p60-dmabuf-export/hevc_enc_qa.c`（规格见同目录 `hevc-enc-client-SPEC.md`）。
`dlopen` libva、1920×1080、3 表面（input＋两个交替重建）、每帧 derive→map→memcpy→unmap 上传、
逐帧 seq/pic/slice/coded 缓冲、IDR＋P 交替参考。驱动强制的 4 处偏差：coded buffer 不能进 `vaRenderPicture`
（`add()` 对它返回 `UNSUPPORTED_BUFFERTYPE`，改由 `pic.coded_buf` 关联）；首帧需额外
`VAEncMiscParameterFrameRate`（`validate_config` 要求 `fps != 0`）；`fps ≤ 30`；`frames ≤ 58`（gop ≤ 60）。

**规格的两处反了（由临时诊断构建定位后修正）**：`validate_hevc` 的拒绝条件是
`|| r.amp == 0` ⇒ **`amp_enabled_flag` 必须为 1**；`|| r.sao != 0` ⇒ **`sample_adaptive_offset_enabled_flag` 必须为 0**，
且 `slice_sao_luma_flag`/`slice_sao_chroma_flag` 必须等于它（**0**）。

**修正后的实测**：参数门禁**全部通过**（追迹无 `reject=`），SDK 打开 H265 编码器
（`cedarc <H265EncOpen:7240>: init mutex_overlay`），`vaEndPicture` 变为
**`VA_STATUS_ERROR_ENCODING_ERROR(24)`**、`irq_ve2=1`——即失败已从「我方参数校验」推进到 **SDK 编码调用本身**；
SDK 日志级别 5 下无显式错误行。

⇒ 结论：HEVC Main 编码的**参数子集已可满足**（我方 `validate_hevc` 不再是阻断点），当前阻断在 SDK 侧编码调用；
后续候选：1080 vs 1088 对齐（H.264 路径用 1088 上下文）、码率/帧率/GOP 组合、输入 pitch/布局、重建/参考缓冲设置。
**仍维持不上报**。诊断已彻底撤销：重建驱动 SHA `8909dd36…` 与已验证的 `getimage.deb` 一致；
`cargo test --lib` 53 passed、`make rust-check-submit` 22 passed。

##### SDK 侧 `ENCODING_ERROR(24)` 的低成本变体探针（2026-12-07，全部无效）

客户端已参数化（`HEVC_QA_WIDTH/HEIGHT/FPS/BITRATE/LEVEL/ALL_IDR`），用已验证的 `getimage.deb` 驱动逐个复跑：

| 变体 | 结果 |
| --- | --- |
| base 1920×1080／30fps／8Mbps／level 120 | `VA_STATUS_ERROR_ENCODING_ERROR(24)`，`irq_ve2=1` |
| **1920×1088**（H.264 路径常用的 1088 对齐） | `ENCODING_ERROR(24)`，`irq_ve2=1` |
| 25fps／4Mbps | `ENCODING_ERROR(24)`，`irq_ve2=1` |
| 15fps／2Mbps | `ENCODING_ERROR(24)`，`irq_ve2=1` |
| level 93 | `ATTR_NOT_SUPPORTED(10)`，`irq_ve2=0`（被我方 `validate_config` 的 level/码率组合更早拒绝） |
| **全部 IDR**（无 P/参考） | `ENCODING_ERROR(24)`，`irq_ve2=1` |

⇒ 失败**与几何对齐、码率/帧率、参考帧处理均无关**：参数门禁（`validate_hevc`）已全部通过、SDK 也打开了 H265 编码器
（`H265EncOpen`），但编码调用一律返回 `ENCODING_ERROR`。下一步应在我方**编码桥**（`cc_va_enc_*` → CedarC
`H265Enc*`／`VideoEncodeOneFrame`）加临时诊断，抓取**原始 SDK 返回码与失败的具体 API**。
**仍维持不上报 HEVC Main 编码能力。**

##### 阻断点已定位到我方码流校验器：SDK 产出的是合法可解的 HEVC Main IDR（2026-12-07）

编码桥临时追迹（`submit_held`，已撤销）显示 **SDK 侧全部成功**：
`check_input_ready=0` → `GetVeIommuAddr=0xb7c00000`（对齐/溢出检查通过）→ `set(ForceKeyFrame)=0` →
`AddOneInputBuffer raw=0` → **`VideoEncodeOneFrame raw=0`** → `AlreadyUsedInputBuffer raw=0`（身份匹配）→
`ValidBitstreamFrameNum=1` → **`GetOneBitstreamFrame raw=0`**。

把 SDK 产出的包 dump 出来离线分析（40,246 B，`key_frame=true`、`pending_key=true`、`headers_valid=false`、`pps_id=0`）：

```
annexb NALs: 4
order: VPS@1 SPS@29 PPS@66 IDR_W_RADL@79
ffprobe: hevc, Main, 1920, 1080, level 120
strict_decode=ok
```

⇒ **SDK 产出的是完全合法、可严格软解的 HEVC Main IDR**（VPS→SPS→PPS→单个 IDR slice，profile/尺寸/level 与请求一致），
而我方 `cc_va_enc_validate_packet` → `cc_encode_validate_video_packet` → **`check_nals` 拒绝了它**（`reject=check_nals`）
⇒ 阻断点已从 SDK 转到**我方自己的码流校验器**（`src/encode_packet.rs:408 check_nals` 及其 `hevc_vps`/`hevc_sps`/`hevc_pps`/
slice 头检查）。下一步：在 `check_nals` 内加临时追迹定位具体子检查，并**在不放松合同的前提下**与 SDK 实际输出对齐
（不得改标签、不得改写厂商输出头、不得因未请求 packed headers 而放宽 PPS/QP/色度/CU/SPS 合同）。
**仍维持不上报 HEVC Main 编码能力**；两处临时诊断已撤销（`src/` 无残留），重建驱动 SHA 与已验证的 `getimage.deb` 一致。

##### HEVC Main 编码：SDK 旋钮、编码器固定字段与剩余唯一阻断（2026-12-07）

**更正此前结论**：「SDK 产出合法可严格软解的 HEVC Main IDR（`strict_decode=ok`）」用的是弱检查
（`ffmpeg -v error -xerror`，未加 `-err_detect explode`、未计帧）。按项目规范的强检查
（`-xerror -err_detect explode` ＋ 计帧）重测后结论如下。

**SDK 旋钮（`VENC_IndexParamH265Trans` / `VENC_IndexParamH265Sao`，均 `result=0`）**：

| 变体 | PPS `pps_cb/cr_qp_offset` | SPS `sample_adaptive_offset_enabled_flag` | 强检查 |
| --- | --- | --- | --- |
| base（SDK 默认） | -4 / -4 | 1 | 1 帧，explode **ok** |
| `Trans.chroma_qp_offset=0` | **0 / 0** | 1 | 1 帧，explode **ok** |
| `Sao` 双 0 | -4 / -4 | **0** | **0 帧，explode FAIL** |
| 两者 | 0 / 0 | 0 | **0 帧，explode FAIL** |

⇒ 色度 QP 旋钮可按请求设置；**SAO 关闭会让 SDK 产出非法 slice 头**（比 SAO 开启少 2 位，末尾
`alignment_bit_equal_to_one=0`），整流 0 帧可解 ⇒ 接受子集必须是 **SAO=1**。

**编码器固定、无法按请求设置的字段**（SDK 公开头 `vencoder.h` 无对应旋钮）：`amp_enabled_flag=0`、
`sps_temporal_mvp_enabled_flag=1`、`strong_intra_smoothing_enabled_flag=1`、
`max_transform_hierarchy_depth_inter/intra=1/1`、`diff_cu_qp_delta_depth=1`（`cu_qp_delta_enabled_flag=1` 时）。

**本轮改动（不放宽任何合同）**
- `src/cedar_encoder.rs`：HEVC 显式设置 `VENC_IndexParamH265Trans{transform_skip=0, chroma_qp_offset=0}`
  与 `VENC_IndexParamH265Sao{1,1}`，按接受的子集请求（原先 SDK 默认写 -4/-4）；
- `src/va_encode.rs::validate_hevc`：接受子集收紧为编码器实际输出（`amp=0`、`sao=1`、`seq_options` 仅
  `strong_intra_smoothing`/`sps_temporal_mvp` 为 1、transform 层级 1/1、`pic_options` 仅
  `diff_cu_qp_delta_depth` 为 1）；H.264 校验器未动；
- `src/encode_packet.rs`：**新增**输出校验——SPS 的 CB/TB 尺寸、transform 层级、scaling_list、amp、sao、pcm、
  短时 RPS（含预测集）跳过 + `long_term_ref_pics_present_flag=0`、`sps_temporal_mvp=1`、
  `strong_intra_smoothing=1`，以及 PPS 的 `cu_qp_delta_enabled_flag=1` 与 `diff_cu_qp_delta_depth=1`；
  这些字段此前**完全不检查**（解析器与 `ffmpeg trace_headers` 逐位对齐：bitpos 206/207 + 16 位 NAL 头 = 221/222）；
- `mk/cedar-encoder-abi.mk`：绑定白名单加 `VencH265TranS`/`VencH265SaoS`。

**验证（仅临时绕过 cabac 位时全流程成立；该绕过已撤销）**
`ffprobe` = `hevc/Main/1920x1080/level 120`；`-xerror -err_detect explode` 严格软解 **ok**；**8 帧**；
帧型 `I + 7×P`；IDR = `VPS@1 SPS@29 PPS@66 IDR_W_RADL@77`（单一 IDR slice）；P 帧各 1 个 `TRAIL_R` 且
`slice_pic_parameter_set_id=0`；流中无中途参数集；客户端输出与逐包 dump 拼接**字节一致**。
不绕过时：请求链路全部成功（`vaCreateBuffer`×4 / `vaBeginPicture` / `vaRenderPicture` 均 SUCCESS），
只有 `vaEndPicture` 返回 `VA_STATUS_ERROR_ENCODING_ERROR(24)`，离线对照显示**唯一**不符项是
`pps.flags7`（`cabac_init_present_flag=1`）。

**剩余唯一阻断（需决策）**：`cabac_init_present_flag=1`。libva `VAEncPictureParameterBufferHEVC.pic_fields`
**不暴露**该字段（客户端无法请求），SDK 公开头**没有任何 cabac 字段**（无旋钮），而它是合法 HEVC 语法；
我方校验器要求该 7 位组全 0。

**仍不上报 HEVC Main 编码能力**（默认仍由 `LIBVA_CEDARC_HEVC_ENCODE_EXPERIMENTAL=1` 门禁）。
宿主门禁：`cargo test --lib` 53 passed、`make rust-check-submit` 22 passed；最终树驱动 SHA `f94e095461714594`。

##### 新树（驱动 `f94e095461714594`）编码回归 A/B：与已验证基线逐案一致（2026-12-07）

本轮改动涉及编码路径（`cedar_encoder.rs`／`encode_packet.rs`／`va_encode.rs`／绑定白名单），因此在**同一 boot**
（`08f1b4af…`／kernel `6.6.98-23+…`）与同一确定性输入上，用 `run-encode-regress.sh` 做基线包
（`getimage.deb`，驱动 `8909dd36459ec801`）对 新树包（驱动 `f94e095461714594`）的 A/B：

| case | 基线包 | 新树包 | Annex B SHA（两包相同） | 严格软解 |
| --- | --- | --- | --- | --- |
| avc720 | rc=0 · 60 帧 · High/1280×720 | rc=0 · 60 帧 · High/1280×720 | `da6757db5a522eee` | ok |
| avc1080 | rc=0 · 60 帧 · High/1920×1080 | rc=0 · 60 帧 · High/1920×1080 | `f2a2350217c5c4a1` | ok |
| jpeg720 | rc=0 · 60 帧 · Baseline/1280×720 | rc=0 · 60 帧 · Baseline/1280×720 | `642f3e1ab4f5bfc4` | ok |
| hevc1080 | **rc=218 · 0 字节** | **rc=218 · 0 字节** | 空（`e3b0c442…`） | 预期（HEVC Main 未上报） |
| avcuhd | rc=0 · 60 帧 · High/3840×2160 | rc=0 · 60 帧 · High/3840×2160 | `593744fb73cf9a69` | ok |

四个 SHA 与此前记录的基线完全相同 ⇒ **已验证的 AVC High／JPEG 编码路径未回归**，HEVC Main 编码仍按预期不上报。
（单次计时：avc1080 新树包 6035 ms 对基线 980 ms，属单轮计时离群；输出字节与 SHA 完全一致，功能回归口径不取计时。）

##### 门禁修复：编码路径离线测试对齐新接受子集（2026-12-07）

本轮 `validate_hevc` 收紧后，`make rust-check-encode`  initially **失败**（既有 C 测试按旧子集构造），已按新合同更新测试
（不改任何生产逻辑，驱动二进制不变）：
- `tests/test_va_encode.c`：请求夹具改为编码器实际输出的子集（`amp=0`、`sao=1`、`strong_intra_smoothing=1`、
  `sps_temporal_mvp=1`、`max_transform_hierarchy_depth=1/1`、`diff_cu_qp_delta_depth=1`、slice SAO 双 1）；
  合成 `hevc_sps`/`hevc_pps` 常量重新按位生成（分析器 `FAILS: (none)`，`ffmpeg trace_headers` 解析干净且字段值正确；
  SPS profile 字节仍在 index 6、IDR NAL 头字节仍在 index 4，故测试既有的两处篡改仍按预期被拒）；
- `tests/test_cedar_encode.c`：mock 增加 `VENC_IndexParamH265Trans`（`transform_skip=0`、`chroma_qp_offset=0`）与
  `VENC_IndexParamH265Sao`（双 1）两个 case。

门禁结果：`cargo test --lib` **53 passed**、`make rust-check-submit` **22 passed**、`make rust-check-encode` **rc=0**
（`VA encode parameter/packet tests passed` / `owned UHD IOVA cache: PASS` / `cedar encoder software contract: PASS`）。
`make rust-check-codecs` 仍 **rc=2**，原因与本轮改动无关：开发容器内没有 `ffmpeg`
（`mk/check-codecs.mk:92` → `FileNotFoundError: 'ffmpeg'`），属既有环境缺口。
重建驱动 SHA 仍为 `f94e095461714594`（仅 `tests/` 改动）⇒ 上表板测 A/B 结论对最终树成立。

##### H.264 Baseline/CB/Main 编码未开放的**精确根因**（2026-12-07，离线复现）

> 本节保留历史根因。2026-12-10 的 `0.1.0-17` 已把可严格软解的
> BP/CB/Main 1080p completed-upload 子集接入标准 `EncSlice`。标准外部客户端
> 使用结构包校验，独立严格验证器只保留为内部诊断入口。当前状态见上方总表和
> [CAPABILITIES](CAPABILITIES.md#h264-baseline--constrained-baseline--main标准-encslice)。

原 HIL 留存的原生 CedarC（无 VA）BP/MP 1080p L4.2 单 IDR 码流可完整复现失败：
`cat sdk_headers.h264 raw_packets.h264` 后 `ffmpeg -v error -xerror -err_detect explode` 在**首图 MB (0,0)**
报 `top block unavailable for requested intra mode -1` / `error while decoding MB 0 0`（0 帧）。

该报错来自 ffmpeg `libavcodec/h264_parse.c: ff_h264_check_intra4x4_pred_mode()`：

```c
static const int8_t top[12] = { -1, 0, LEFT_DC_PRED, -1, -1, -1, -1, -1, 0 };
if (!(top_samples_available & 0x8000)) {          /* 上邻块不可用 */
    for (i = 0; i < 4; i++) {
        int status = top[pred_mode_cache[scan8[0] + i]];
        if (status < 0) { av_log(... "top block unavailable for requested intra mode %d", status);
                          return AVERROR_INVALIDDATA; }
```

⇒ 码流在 **MB(0,0)（无上邻块）请求了 Intra_4x4 模式 0（Vertical）或 3–7**，这些模式在无上邻块时没有合法回退
（`top[]` 为 -1），**属不合规码流**。两路头部本身合规：BP `66/constraint_set0=1/level 42`、PPS CAVLC、无 8×8；
MP `77/constraint_set1=1/level 42`、PPS CABAC、无 8×8；均 `frame_mbs_only=1`、`max_num_ref_frames=1`、
crop bottom=4（1088→1080）。

**并非 SDK 全局缺陷**：同仓库留存的 CedarC CB 码流可严格软解——`.qa/2idr.h264`（CB 320×240 L1.1）与
`.qa/rust-hil-h264-4k.MBz9Wt/first.h264`（CB 4096×2304 L5.1）。它们的 SPS 与失败流差异明显：
`pic_order_cnt_type=2`（失败流为 0）、`log2_max_frame_num_minus4=0`（失败流为 8）、**无 crop**（失败流 crop bottom=4）、
`pic_init_qp_minus26=-3/-4`（失败流为 0）。

⇒ 结论：1080p L4.2 BP/MP 的不合规是 **SDK 编码器在该配置下的缺陷**，不是我方参数转译或约束标志问题；
要开放 Baseline/CB/Main，需先做**参数/几何扫描**（QP、RC、是否 1088 行＋crop、分辨率）找出 SDK 能产出合规码流的子集，
再按规范完整验证。**在此之前维持不上报**（且不得以 High 代替）。

##### H.264 BP/CB/Main：按用户指示准备替换板端 `libvenc_codec.so`（2026-12-07，**尚未应用**）

用户指示：把目标板编码库替换为主机 `~/Downloads/libvenc_codec.so.1` 即可解决 H.264 Main/Baseline 编码。
核对：该文件 SONAME 为 `libvenc_codec.so`（与板端 `/usr/lib/aarch64-linux-gnu/libvenc_codec.so` 同名），
依赖 `libcdc_base.so`／`libVE.so`／`libMemAdapter.so`／`libvenc_base.so`，aarch64、511,992 B、SHA `b533fd8428db5c63`；
板端原库 507,848 B。我方驱动 `NEEDED` 为 `libvdecoder.so`／`libvideoengine.so`／`libMemAdapter.so`／`libvencoder.so`。

替换脚本（`/tmp/opencode/venc-codec-swap.sh`）已就绪并**三次尝试均未应用**：
1. 板锁未取得（板子正在重启）；2. 准入闸门拒绝（uptime 58.34 s < 60 s）；3. 板锁未取得（板子正在重启）。
脚本只在准入通过后才写 `$TARGET.new` 并 `mv -f` 原子替换，原库备份到 `~/backups/libvenc_codec.so.orig-<sha16>`，
失败路径会删除 `.new`；**未修改或重打包厂商库**，也未留下半完成状态（最后一次核对因板端拒绝连接未能执行）。

**板端不稳定（本轮最重要的新事实）**
- 本会话内 boot 连续变化：`08f1b4af…` → `0e7a742a…` → `229d43af…` → `416feab4…`，每次 uptime 仅 18–134 s；
  内核也从 `6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511` 变为 `6.6.98-20+hwperf2-aw2511`（**启动项在变**）。
- 当前 boot 上 **`cedar_dev_ve0`（解码）中断线不存在**，只有 `cedar_dev_ve2`（编码）。
  早前 `decseg` 诊断在同一 boot 上也只列出 `cedar_dev_ve2`。
  ⇒ **这解释了 ffmpeg VAAPI 解码的段错误**（驱动加载与初始化正常、软件解码 rc=0，但解码器没有 VE0 可用）；
  解码侧验收在当前 boot 上无法进行。
- 无 pstore/dmesg 可读（`panic=0`、`panic_on_oops=1`），重启原因无法从日志确认。

**下一步（需板端稳定）**：准入通过后应用替换 → 复跑原生 BP/MP 1080p L4.2 单 IDR 并做严格软解
（此前失败点为 MB(0,0) 的 Intra_4x4 模式无合法回退）→ 若通过，再走 VA 侧（需临时上报实验 profile＋注册验证器）
并按规范完整验证（profile/level/帧型 GOP/参数集、全帧严格软解）→ 通过后才谈上报。**当前仍不上报。**

##### VA 侧 H.264 Baseline/CB/Main 的板外前置（2026-12-07，**临时门控，默认关闭**）

**结构性结论**：外部 VA 客户端**无法**注册驱动内验证器——`native/ffi/driver.map` 只导出
`__vaDriverInit_1_22`（其余 `local: *`），而 `cc_va_enc_set_h264_verifier(enc, verify, opaque)` 需要**内部编码器句柄**。
因此项目文档里「实验 profile 提交前注册独立严格解码器」的机制**只对内部/anchor 代码可用**；
板端 QA 客户端只能走「临时门控放宽验证器要求 + **离线**严格验证实际输出」。

**临时门控** `LIBVA_CEDARC_H264_ENCODE_EXPERIMENTAL=1`（三处等价实现，移除时一并删）：
- `src/va_caps.rs::encode_entry`：在 `ENC_H264` 可用时上报 `H264_BASELINE`／`H264_CB`／`H264_MAIN` 的 `EncSlice`
  （`dimensions(encode)` 仍为 1080p 默认上限，**不声明 UHD**）；
- `src/va_encode.rs::validate_h264`：`experimental && verifier == 0` 的拒绝改为受门控控制；
- `src/cedar_encoder.rs`：`cc_encode_open` 的 `-ENOTSUP` 与 submit 的 `None => err(EPROTO)` 同样受门控控制。
默认（门控关闭）行为与既有测试完全一致。

**离线测试**：`tests/test_va_encode.c::test_h264_experimental_gate()` 断言门控关闭时仍 `UNSUPPORTED`、
开启时 Baseline 无验证器被接受且 `verify_experimental_h264 == NULL`、关闭后 Main 再次 `UNSUPPORTED`。
门禁：`cargo test --lib` **54 passed**、`make rust-check-submit` **23 passed**、`make rust-check-encode` **rc=0**
（`VA encode parameter/packet tests passed` / `owned UHD IOVA cache: PASS` / `cedar encoder software contract: PASS`）。

**板端 QA 客户端**（已交叉编译，待板端可用）：`.qa/avc-1080p60-dmabuf-export/h264_exp_enc_qa.c`
（`H264_EXP_PROFILE=baseline|cb|main`、`H264_EXP_WIDTH/HEIGHT/FRAMES/LEVEL/BITRATE`），沿用项目已验证的
H.264 请求字段形状，IDR-only 对齐原生失败工况，经已验证的 derive+map 上传路径写确定性图案，
把 Annex-B 写到文件供**离线**核对（严格软解、profile/level/constraint 标志、参数集、帧型）。
候选包：`/tmp/opencode/h264exp.deb`（deb `01eb126052a4f8ac`、驱动 `2663bc21fa7d27c4`）。

**仍不上报**：门控只用于诊断；即使板端跑通，也必须先按规范完成完整验证（实际输出 profile/level/帧型 GOP/参数集、
全帧严格软解）并**移除门控**后才谈上报。

##### H.264 Baseline/CB/Main 编码：**用户提供的 `libvenc_codec.so` 确认修复不合规**（2026-12-07）

用户指示的库为主机 `~/Downloads/libvenc_codec.so.1`（SONAME `libvenc_codec.so`、511,992 B、SHA `b533fd8428db5c63`）。
`libvencoder.so` 按**裸 soname** 引用 codec 库，且两库 SONAME/NEEDED 完全一致、依赖（`libcdc_base`／`libVE`／`libMemAdapter`／`libvenc_base`）
板端齐备 ⇒ 可用 `LD_LIBRARY_PATH` 免 root 生效；`LD_DEBUG=libs` 实测 `calling init: /home/radxa/.cedar-venc-new/libvenc_codec.so`。
（系统安装仍需 root：`sudo` 要密码，原库已备份 `~/backups/libvenc_codec.so.orig-9b22f6db1f55b645`，系统库未被改动。）

**同一 QA 客户端（`.qa/.../h264_exp_enc_qa.c`，1920×1080、30 帧、GOP 30、IPPP）两侧对照**：

| profile | 系统库 `9b22f6db…` | 用户库 `b533fd84…` |
| --- | --- | --- |
| Baseline | `vaEndPicture` OK 但**严格软解失败**（`left block unavailable for requested intra4x4 mode -1`，MB 0 0） | **严格软解 ok，30 帧** |
| Constrained Baseline | 同上失败 | **ok，30 帧** |
| Main | 同上失败 | **ok，30 帧** |

**用户库下的完整核对**（`ffmpeg -v error -xerror -err_detect explode` ＋ `ffprobe -count_frames` ＋ `trace_headers`）：

| profile | 严格软解 | 帧数 | ffprobe | 帧型 | 头部 | NAL 结构 |
| --- | --- | --- | --- | --- | --- | --- |
| Baseline | ok | 30 | h264 **Baseline** 1920×1080 L4.2 | I + 29 P | `profile_idc=66`、`constraint_set0=1`、**CAVLC**、`frame_crop_bottom_offset=4`、`max_num_ref_frames=1` | 1 帧 `SPS+PPS+IDR`，29 帧纯 slice |
| Constrained Baseline | ok | 30 | **Constrained Baseline** 1920×1080 L4.2 | I + 29 P | `66`、`cs0=1`+`cs1=1`、CAVLC | 同上 |
| Main | ok | 30 | **Main** 1920×1080 L4.2 | I + 29 P | `77`、`constraint_set1=1`、**CABAC** | 同上 |

⇒ **H.264 Baseline/CB/Main 编码在标准 VA-API 接口内已可产出合规码流**，前提是板端使用该 `libvenc_codec.so`。
**仍不上报**，原因与待办：
1. 板端系统库仍是 `9b22f6db…`（不合规）；替换需 root（`sudo` 密码），属板端系统变更。
2. 能力当前只在**临时门控** `LIBVA_CEDARC_H264_ENCODE_EXPERIMENTAL=1` 下可见，必须换成正式机制。
3. 驱动内验证器**外部客户端无法注册**（`driver.map` 只导出 `__vaDriverInit_1_22`，且需要内部句柄），而我方包校验器只查
   SPS/PPS/slice 头、**查不出 MB(0,0) 这类不合规** ⇒ 需要一个能拦住「厂商库不合规」的机制（例如首 MB 预测模式一致性检查）
   才能安全上报，否则在坏库上会静默产出不可解码码流。
4. 替换后还需复跑 High/JPEG 编码回归确认无回归。
（板端当前 boot `daa80413…`，`cedar_dev_ve0` 仍缺失 ⇒ 解码侧无法验证；编码侧 VE2 正常。）

##### 「拦住 MB(0,0) 类不合规」的守卫：**实测证明手写方案不安全**（2026-12-07）

为替换临时门控，评估了「驱动内解析首 MB 的 Intra_4x4 预测模式并按邻块可用性校验」的方案，
用本轮真实语料（用户库好码流 × 3 profile、系统库坏码流 × 3 profile，均 1920×1080／30 帧）离线验证：

- 解析链（slice 头 → `mb_type` → 16 个 `prev_intra4x4_pred_mode_flag`／`rem_intra4x4_pred_mode`）与
  `trace_headers` 对齐（`slice_qp_delta=4` 一致），`mb_type=0`（I_4x4）。
- 按规范修正后（`luma4x4BlkIdx` 为 **Z 序**、预测模式须由**邻块模式**推导、`LEFT_DC_PRED=9`／`TOP_DC_PRED=10`）：
  - **坏码流**：正确报出 `blk2 mode1@0,4`、`blk10 mode4@0,12`（左邻不可用），与 ffmpeg
    `left block unavailable for requested intra4x4 mode -1` **完全吻合**；
  - **好码流（真实解码器接受、严格软解 ok）**：模型却判 `blk1 mode7@4,0`、`blk4 mode7@8,0`（上邻不可用）**非法** ⇒ **误报**。

⇒ 我方无法在不具备内嵌严格解码器的情况下，把「上邻可用性」规则复现到与真实解码器一致；
**任何基于手写规则的首 MB 守卫都会拒绝合规码流**（比不开放更糟）。仅「左列规则」在本语料上与 ffmpeg 一致，
但其普适性未经验证，且会静默漏掉「上邻」类缺陷。

**历史结论（已由 2026-12-10 标准入口取代）**：不实现手写 MB 守卫。
当时可选路径为：
A. 驱动内嵌最小严格解码器（重）；
B. 保持「显式 opt-in 诊断门控 + 不上报」，并在文档写明其风险（板端厂商库不合规时会静默产出不可解码码流）；
C. 仅左列的部分守卫（普适性未验证，不建议）。
另：驱动内验证器外部客户端无法注册（`driver.map` 只导出 `__vaDriverInit_1_22`，且需内部句柄），
我方包校验器只查 SPS/PPS/slice 头，查不出 MB 层不合规。

##### 历史记录：H.264 Baseline/CB/Main 曾按厂商库合规假设上报（2026-12-08）

> **当前状态。** 2026-12-10 的 `0.1.0-17` 已重新按用户决定把已验 1080p
> 子集接入标准 `EncSlice`。代码执行结构包校验，不强制外部客户端注册
> `cc_va_enc_set_h264_verifier()`。以下保留历史验证过程。

**决定（用户）**：① 用 `sudo`（口令由用户提供）把板端 `/usr/lib/aarch64-linux-gnu/libvenc_codec.so` 替换为
`~/Downloads/libvenc_codec.so.1`；② **代码不再做守卫、静默认该库合规**，仅以文档记录该依赖。

**代码变更（临时门控已移除）**
- `src/va_caps.rs::encode_entry`：`ENC_H264` 可用时上报 `H264_HIGH | H264_BASELINE | H264_CB | H264_MAIN` 的 `EncSlice`
  （`dimensions(encode)` 仍为 1080p 上限，不声明 UHD）；
- `src/va_encode.rs::validate_h264`：去掉「实验 profile 必须有验证器」的拒绝；
- `src/cedar_encoder.rs`：`cc_encode_open` 不再返回 `-ENOTSUP`；submit 在无验证器时直接接受，
  **结构化包校验（`cc_encode_validate_video_packet`）仍然执行**。该行为在
  2026-12-10 的 `0.1.0-17` 标准入口中恢复并保留。
- 离线测试同步：`test_h264_experimental()` 增加「无验证器即成功且 `verify_experimental_h264 == NULL`」路径；
  `experimental_profiles()` 的无验证器 open 由 `-ENOTSUP` 改为成功。门禁：`cargo test --lib` **54**、
  `rust-check-submit` **23**、`rust-check-encode` **rc=0**。

**板端安装与验证（boot `d305ba81…`、kernel `…dmabatch2-aw2511`，无任何 env 门控）**
- 安装前 SHA `9b22f6db1f55b645` → 备份 `~/backups/libvenc_codec.so.orig-9b22f6db1f55b645`；
  安装后 SHA `b533fd8428db5c63`（511,992 B，SONAME `libvenc_codec.so`）；
  运行时 `LD_DEBUG=libs` 实测 `calling init: /lib/aarch64-linux-gnu/libvenc_codec.so`（系统路径）。
- 三个 profile 各 1920×1080／30 帧／GOP 30（IPPP）：`vaEndPicture` 全部 OK，`RESULT: PASS`；
  **严格软解（`-xerror -err_detect explode`）ok、30 帧**；`ffprobe` 分别
  `Baseline`／`Constrained Baseline`／`Main` 1920×1080 level 42；帧型 I + 29 P；
  IDR 帧带 `SPS+PPS`、其余 29 帧为纯 slice；头部 `66/cs0=1/CAVLC`、`66/cs0=1+cs1=1/CAVLC`、
  `77/cs1=1/CABAC`，均 `frame_crop_bottom_offset=4`、`max_num_ref_frames=1`。

**回归（同 boot、同输入，基线包 `getimage.deb` 对 新包 `8a8ee972b78d28ee`）**
`avc720 da6757db5a522eee`／`avc1080 f2a2350217c5c4a1`／`jpeg720 642f3e1ab4f5bfc4`／`avcuhd 593744fb73cf9a69`
**两包 SHA 完全一致且与历史基线相同**，`strict_decode=ok`；`hevc1080` 两包同为 `rc=218`（未上报，预期）
⇒ 厂商库替换与能力上报**未引入回归**。

**已知限制**：码流 MB 层合规性依赖板端 `libvenc_codec.so`；旧库会产出不可解码码流而我方包校验器**查不出**
（只查 SPS/PPS/slice 头）。手写首 MB 守卫经实测会误拒合规码流，故不实现。驱动内验证器外部客户端无法注册。

##### H.264 Baseline/CB/Main 编码的扩展工况验证（2026-12-08）

在已安装 `libvenc_codec.so`（`b533fd8428db5c63`）的板端（boot `d305ba81…`）上，用同一 QA 客户端扩展到
720p 与多 IDR，并核对 UHD 边界：

| 工况 | 严格软解 `-xerror -err_detect explode` | 帧数 | `ffprobe` | IDR 数 | 参数集帧 |
| --- | --- | --- | --- | --- | --- |
| Baseline / CB / Main，1280×720，30 帧，GOP 30 | ok | 30 | Baseline／CB／Main，1280×720，L4.2 | 1 | 1（首帧 SPS+PPS+IDR） |
| Baseline / CB / Main，1920×1080，30 帧，**GOP 8** | ok | 30 | 同上 1920×1080 | **4** | **4**（每个 IDR 带 SPS+PPS） |
| Baseline / Main，3840×2160 | — | — | `vaCreateContext` = **19** `VA_STATUS_ERROR_RESOLUTION_NOT_SUPPORTED` | — | — |

头部：`66`/`cs0=1`/CAVLC、`66`/`cs0=1`+`cs1=1`/CAVLC、`77`/`cs1=1`/**CABAC**，均 `level_idc=42`、
`frame_crop_bottom_offset=4`、`max_num_ref_frames=1`。⇒ 上报范围（≤1920×1088、不声明 UHD）与实际行为一致。

**历史验证器门禁的实板复核（2026-12-08，boot `e2d6d911…`，已被 2026-12-10 标准入口取代）**：
包 SHA-256 `d63ecd871ac4750e243a9bc9e961dc71b7dae18d635795e2de0456841a23bed0`、
驱动 SHA-256 `e469e792d550ae972dbf7e18fbe558ad24333e74dc97b0cc5f815310d15d8ecd`。
`vainfo` 中 H.264 Baseline／Constrained Baseline／Main 只有 `VAEntrypointVLD`，只有
H.264 High 同时有 `VLD` 与 `EncSlice`。同包 AVC High 720p 与 JPEG 720p 各 60/60，
严格软解 rc=0，输出 SHA 仍为 `da6757db5a522eee`／`642f3e1ab4f5bfc4`，VE2 各 `+60`。
实验 profile 的普通客户端请求在提交前失败，VE2 IRQ 不变。

**解码侧补充观察**：当前板端 `/dev/cedar_dev_ve0` 节点与其 IRQ 均不存在（`sunxi_ve` 已加载、无模块参数、
设备树无 `*ve*` 节点；`/boot` 有 11+ 个内核配置），因此硬件解码不可用；本会话的认可客户端
（`ffmpeg -hwaccel vaapi … -c:v wrapped_avframe -f null`）在该状态下**干净回退并成功**（rc=0、150 帧、
0 解码错误），不再出现早期 boot 上的段错误。解码性能定位与解码侧能力验收仍需带 VE0 的启动项。

##### MJPEG UHD 编码的同窗口交错 A/B（2026-12-08）：快路径已高于文档值，但存在 ~50% 概率的秒级停顿

口径：文档配方（3840×2160、15 fps 输入、60 帧、`-vf format=nv12,hwupload -c:v mjpeg_vaapi -async_depth 1
-global_quality 50 -huffman 1 -f mjpeg`），输入为已预热的 746,496,000 B 紧密 NV12（`/dev/shm`），
同 boot `d305ba81…`，基线包（驱动 `8909dd36…`）对当前包（驱动 `02dc40f2d1502d67`）交错三轮。

| 输出目标 | 轮 | 基线包 | 当前包 |
| --- | --- | --- | --- |
| 落盘（`$HOME`） | 1 | 22.659 fps | **2.958** |
| | 2 | **2.452** | 20.033 fps |
| | 3 | **3.525** | 21.521 fps |
| `/dev/shm`（tmpfs） | 1 | 22.338 fps | 21.731 fps |
| | 2 | **7.344** | **2.206** |
| | 3 | **9.881** | 21.591 fps |

- **六次输出 SHA 全部相同**（`35a4344c509f6ec3`，60 帧）⇒ 正确性一致，与包版本和输出目标无关。
- **快路径 21.6–22.3 fps（两包一致）已高于文档记录的 19.942／最慢 19.543 fps**；`submit_held` 的 IOVA 缓存 key
  已覆盖 `owned_input && JPEG_BASELINE`（且正常流程不触发 `retire_upload_mapping`），文档里「JPEG UHD 每帧
  get/free 3.52 ms」的分账**很可能已过时**，需用计数器复核。
- **停顿不是落盘 I/O**（改写 `/dev/shm` 后仍出现），也**不是驱动版本差异**（慢轮在两包间随机交替）；
  幅度为整轮 +6 s 至 +27 s（约 +100–450 ms/帧），出现率约 50%（12 次里 6 次）。
  这与文档记录的「输入长尾」（`av_read_frame` 侧，4.330／4.627 fps 的慢轮）同类，但本次输入已在 tmpfs 且预热。
- **结论**：在停顿未归因前，MJPEG UHD 编码的同窗口成对/交错吞吐比较无法给出可信 A/B 结论；
  下一步用既有分账探针 `.qa/avc-high-uhd-start-stop/probe/observe-writer.so`
  （`CEDAR_ENCODE_TIMING_LOG`，含 `.cpu`/`.reply_sem` 行）在含慢轮的一批上归因，
  并复核 IOVA get/free 次数与 `VideoEncodeOneFrame` 时长；同时确认该停顿是否也出现在原生 CedarC 路径。

##### MJPEG UHD 编码分账复核（2026-12-08，`observe-writer.so` ＋ `CEDAR_ENCODE_TIMING_LOG`）

同 boot `d305ba81…`、当前包（驱动 `02dc40f2d1502d67`）、文档配方 60 帧，四轮追踪（均为快轮，span 2,590–2,831 ms）：

| 事件 | 次数/轮 | 合计 | 每次 | 单次最大 |
| --- | ---: | ---: | ---: | ---: |
| `VideoEncodeOneFrame`（VE2） | 60 | 1,957–1,991 ms | ≈33 ms/帧 | 35.2–36.6 ms |
| **`VideoEncoderGetVeIommuAddr` / `FreeVeIommuAddr`** | **3 / 3** | 2–4 ms | — | ≤2 ms |
| `AddOneInputBuffer` | 60 | 1.2–1.4 ms | 0.02 ms | ≤0.13 ms |
| `GetOneBitstreamFrame` / `FreeOneBitStreamFrame` | 60 / 60 | 47–67 / 48–67 ms | ≈0.8–1.1 ms | — |
| `driver_munmap` | 60 | 64–118 ms | 1.1–2.0 ms | ≤4.4 ms |
| `DMA_BUF_IOCTL_SYNC` | 316 | 231–298 ms | 3.9–5.0 ms/帧 | ≤2.2 ms |
| `__EncAdapterMemFlushCache`（SDK） | 315 | 233–300 ms | 3.9–5.0 ms/帧 | ≤2.3 ms |
| `av_read_frame` | 61 | 566–684 ms | 9.4–11.4 ms | 16.7–27.1 ms |
| `vaEndPicture` 未被探针覆盖 | — | 105–139 ms | **≈1.8–2.3 ms/帧** | — |

**结论**
- 文档记载的「JPEG UHD 每帧 IOVA `get`/`free` 3.52 ms（6.4%）」**已过时**：3 槽 IOVA 缓存对
  **JPEG Baseline UHD 已生效**（每轮仅 3 次 get + 3 次 free），该杠杆已经实现。
- 剩余驱动侧只有 `vaEndPicture` 未覆盖 ≈2 ms/帧 ＋ `driver_munmap` ≈1.5 ms/帧（另有与 SDK 共享的
  `DMA_BUF_IOCTL_SYNC`），相对 VE2 硬编 ≈33 ms/帧很小；快路径 21.6–22.3 fps 高于文档 19.942 与此一致。
- **秒级停顿在 4 轮追踪中未复现**（`VideoEncodeOneFrame` 单次最大 36.6 ms、`av_read_frame` 最大 27.1 ms，
  无离群值），而在未追迹的交错 A/B 中约 50% 出现。追迹本身可能改变其触发条件，
  下一步应改用**轻量旁线程采样**（如 `.cpu`/`.reply_sem` 之外的 `/proc/<pid>/stat` 周期采样，
  或 `observe-edge.so` 多轮）在**未追迹**的慢轮上定位停顿落点，再判断是否波及原生 CedarC 路径。

##### MJPEG UHD 停顿：未追迹旁线程采样（2026-12-08，6 轮，**未复现**）

用 root 采样器（每 200 ms 读 `/proc/<pid>/task/*/{stat,wchan,stack}`、`CmaFree`、VE2 IRQ）在**未追迹**的
文档配方轮次上跑 6 轮：全部快轮（2,677–2,751 ms，≈21.8–22.4 fps）。连同 4 轮追迹，**最近 10 轮 0 次停顿**
（此前同 boot 的交错 A/B 窗口内约 50%）。

快轮基线（round 1）：

| 项 | 观测 |
| --- | --- |
| 线程状态 | 62×`S`、3×`R`、3×`D` |
| `wchan` | 58×`futex_wait_queue`、5×`_compat_cedardev_ioctl`（sunxi_ve）、5×`0` |
| 内核栈首行 | `futex_wait_queue`(59)、`_compat_cedardev_ioctl+0x10d0/0x1658 [sunxi_ve]`(4)、`__mod_memcg_lruvec_state`、`__do_fault`、`cpu_switch_to` |
| `CmaFree` | **min 17,808 kB ／ max 54,296 kB** |
| VE2 IRQ | 1710 → 1762 |

**假设（待慢轮验证）**：停顿可能与 **CMA 压力**相关——快轮内 `CmaFree` 已跌到 ~17.8 MB（单个 UHD 表面
12.5 MiB），若慢轮叠加碎片或其它占用，我方 `UPLOAD_ALLOC_ATTEMPTS`／`wait_encoder_timeout` 的重试与等待
可产生秒级停顿；另一种可能是 `_compat_cedardev_ioctl`（sunxi_ve）阻塞，那样会**同样波及原生 CedarC 路径**。

**下一步**：保留采样器直到出现慢轮并对照上表；若慢轮显示分配重试，则给我方分配路径加临时计数
（`LIBVA_CEDARC_...` 门控）确认；原生路径是否受影响需另建原生客户端复测。

##### MJPEG UHD：原生 CedarC ↔ VA 同窗口交错与同口径分账（2026-12-08）

**参考客户端修复（`.qa/encode-native-mjpeg-uhd/native_mjpeg.c`）**：本 boot 的 `/dev/dma_heap/`
只有 `linux,cma` 与 `system`，无 `reserved`；客户端原先硬编码 `reserved` 直接失败
（`first_failure=open_reserved_cma errno=2`）。已按驱动同一回退顺序改为
`reserved → linux,cma → default_cma_region`，并把尺寸检查从 `== FRAME_BYTES` 放宽为
`>= FRAME_BYTES`（`linux,cma` 按页取整：`lseek(SEEK_END)=12,443,648` 对 `12,441,600`）。
另用本地 SHA-256 替换 libavutil 依赖（容器无 libavutil 头），并加 `VideoEncodeOneFrame` 内部计时。
**输入哈希已独立核对**：板端打印 `pattern=0 → 8b676e42…`、`pattern=1 → 782126c0…`，
与主机按同一填充公式用 numpy+hashlib 独立计算的结果逐位一致。

**同窗口交错（4 对，boot `d305ba81…`，驱动 `02dc40f2d1502d67`，`libvenc_codec b533fd8428db5c63`）**

| 臂 | 4 轮 | 压缩净荷 |
| --- | --- | --- |
| 原生 CedarC | 27.305 / 27.772 / 27.741 / 27.576 fps | 45,356,610 B |
| VA（原版 FFmpeg） | 21.277 / 21.179 / 22.148 / 21.452 fps | 45,356,610 B |

**同口径分账**

| 项 | 原生 | VA |
| --- | ---: | ---: |
| `VideoEncodeOneFrame` 合计 | **1,905.5–1,921.4 ms**（31.76–32.02 ms/帧） | **1,957–1,991 ms**（32.6–33.2 ms/帧） |
| 单次最大 | 32.9–33.7 ms | 35.2–36.6 ms |
| 计时器内非编码开销 | ≈240–290 ms（≈4.2 ms/帧） | — |
| 客户端读入 746 MB rawvideo | 不计入（2 个预填 dma-buf） | **569–584 ms**（只读轮次实测，9.5–9.7 ms/帧；与探针 `av_read_frame` 566–684 ms 吻合） |
| 落盘 45 MB | 计时器停止后 | 计入进程墙钟 |

**结论**
- 硬件编码项两臂只差 **≈0.6–1.4 ms/帧（2–4%）**，输出净荷字节完全相同。
- 表观 **≈−21%**（VA 21.5 对原生 27.5 fps）**主要由计时边界与客户端读入造成**：
  VA 减去只读轮次后为 2,145–2,316 ms，与原生计时器 2,160–2,197 ms **在噪声内相等**；
  原生臂不付 746 MB 读入、且计时器不含落盘。
- 因此驱动侧可归因的差距只有 SDK 调用内 ≈0.6–1.4 ms/帧；其余属原版 FFmpeg
  `rawvideo → hwupload` 软件上传路径（与已验零拷贝 PRIME2 直导路径分开记）。
- **历史原生数字不可直接对比**：旧原生臂跑在 `/dev/dma_heap/reserved` 上，本 boot 无该堆，
  现原生臂改用 `linux,cma`（页取整）。文档中的 −9.6%／−21% 均基于旧原生臂，须按本节重算。
- 停顿：最近窗口出现 **≈+0.6–0.8 s** 的小停顿（3,507 ms、3,393 ms 两轮），未再出现 +6～+27 s；
  旁线程采样基线（`CmaFree` min 17,808 kB、`_compat_cedardev_ioctl`）仍适用。

##### HEVC Main 编码：PPS 校验按接口可表达性收窄（决定 B，2026-12-08）

`encode_packet.rs::hevc_pps()` 原先把 PPS 前 7 位一次性要求全 0，其中第 7 位
`cabac_init_present_flag` 在 VA-API 无对应字段、SDK 也无旋钮，本编码器固定输出 1，
因而整包被 `check_nals` 拒绝（`rc=218`）。按 B 收窄为：**只对客户端可请求的位保持严格**
（`dependent_slice_segments_enabled_flag`、`sign_data_hiding_enabled_flag`，两者由
`validate_hevc()` 钉为 0）；`cabac_init_present_flag` 改为接受。`output_flag_present_flag`
与 `num_extra_slice_header_bits` 同样不可请求，但**仍钉 0**，因为 `check_nals()` 的 slice
前缀解析不跳过 `slice_reserved_flag[]`／`pic_output_flag`（放宽会引入错位风险，且当前不阻塞）。

**验证（boot `5e8d63b1…`、kernel `…dmabatch2+schedwq1-aw2511`、驱动 `0455b84cc8f61c18`、
`libvenc_codec b533fd8428db5c63`，`LIBVA_CEDARC_HEVC_ENCODE_EXPERIMENTAL=1`）**

| 项 | 结果 |
| --- | --- |
| QA 客户端 `hevc_enc_qa`（1920×1080、30 帧） | **rc=0**、30 帧、662,807 B、`Main,1920,1080,120`、**strict_decode=ok**、NAL `[1:29 19:1 32:1 33:1 34:1]` |
| 原版 FFmpeg `hevc_vaapi`（同参数） | **仍失败**：`Failed to begin picture encode issue: 6 (invalid VASurfaceID)` |
| 回归 avc720 / avc1080 / jpeg720 | SHA `da6757db5a522eee` / `f2a2350217c5c4a1` / `642f3e1ab4f5bfc4` 与文档基线逐位一致，60 帧、strict_decode=ok |

**结论**：B 关闭了驱动内部阻断——已验子集下的 HEVC Main 编码现在产出合法、严格可解的码流
（1 IDR + 29 P，VPS/SPS/PPS 齐备）。**标准客户端（原版 FFmpeg）路径仍被
`vaBeginPicture` 的 `VA_STATUS_ERROR_INVALID_SURFACE` 阻断**，这是与 B 无关的独立缺口，
下一步需定位 FFmpeg 传入的 surface 组合与本驱动已验子集的差异。
HEVC Main 仍保持显式 opt-in（`LIBVA_CEDARC_HEVC_ENCODE_EXPERIMENTAL`），未上报。

##### 原版 FFmpeg `hevc_vaapi` 1080p 仍被拒：根因定位（2026-12-08）

决定 B 之后，标准客户端路径仍失败。临时 env 门控诊断（`LIBVA_CEDARC_ENC_DEBUG`，**已撤销**，
重建驱动 SHA 回到已验证的 `0455b84cc8f61c18`）给出实际值：

```
[ccdbg] begin_picture ctx=10 profile=17 ctx_wh=1920x1088 target=1 decoding=false
        found=true image_owned=false recon_owner=0 main8_target=false geom=6 surf_wh=1920x1080
```

- `profile=17` = `VAProfileHEVCMain`；**上下文 1920×1088**（FFmpeg 把高度对齐到宏块/CTU 栅格），
  **输入 surface 1920×1080**（`hwupload` 保持可见尺寸）；`geom=6` 即
  `encode::input_geometry_status()` 返回 `VA_STATUS_ERROR_INVALID_SURFACE`。
- `src/va_driver/submit/encode.rs` 对该用法**只给了 H.264 High 的例外**
  （`((profile,width,height) != (VAProfileH264High,1920,1088) || (w,h) != (1920,1080) → SURFACE`），
  HEVC Main 无对应例外，所以 `vaBeginPicture` 直接拒绝。
- 该例外不只是一个门控：它依赖「At End, Finish projects the validated SPS crop into both
  dimensions」（`encode.rs:69`），而 `validate_hevc()` 要求 `seq_height == 上下文高度` 且无 crop
  投影。**因此 HEVC 需要等价的 crop 投影 + 重新完整验证**，不是一行放宽。

**测量纪律提醒**：本批我把 `h264_vaapi` 误写进 `-f hevc` 复用器，avc1080 报 `rc=139` 段错误——
属 harness 错误，**不是驱动回归**（此前 avc1080 已验 rc=0、SHA `f2a2350217c5c4a1`）。

**板端 boot 不稳定**：连续批次各自拿到新的 boot id（`5e8d63b1…`→`902ec80e…`→`215bec30…`→
`027fdd3f…`，最后一次 uptime 仅 47 s），跨批次无法保持同 boot，**成对/交错性能比较必须落在
同一批次内**。此前 MJPEG UHD 与原生分账数字属旧 boot（`d305ba81…`）。

##### HEVC Main 编码标准客户端路径：几何门之后的完整阻断清单（2026-12-08）

**实验**（已撤回）：为 `(VAProfileHEVCMain, 1920, 1088)` 上下文 + 可见 `(1920,1080)` 输入加几何例外，
在 `submit()` 里把 `req.config/input` 投影到可见尺寸（VA-API HEVC 无 conformance-window 字段），
并让 `validate_hevc` 接受 seq 描述可见尺寸；另加临时 `LIBVA_CEDARC_ENC_DEBUG` 诊断。

**结果**：`vaBeginPicture` 的 `6 (invalid VASurfaceID)` **消失**，流程推进到 `vaEndPicture`，
被 `validate_hevc` 以 `10 (attribute not supported)` 拒绝。诊断一次性列出 FFmpeg 传参与我方已验子集的
**全部 7 处差异**（全部是客户端可请求字段）：

| FFmpeg 传值 | 我方已验子集 | 备注 |
| --- | --- | --- |
| `seq_opts` 全 0 | 必须含 `strong_intra_smoothing` + `sps_temporal_mvp` | 客户端可请求 |
| `amp=1` | 要求 `0` | 客户端可请求 |
| `sao=0` | 要求 `1` | 已实测：SAO 关会让 SDK 产出非法 slice 头 |
| `td=3/3`（transform depth） | 要求 `1/1` | 客户端可请求 |
| `pic_qp=30` | 钉 `26` | 已实测：SDK 忽略客户端 QP |
| `lf_slices=1` | 要求 `0` | 客户端可请求 |
| `pic_opts` 全 0 | 必须含 `diff_cu_qp_delta_depth` | 客户端可请求 |

**结论**：几何门只是第一道；标准客户端路径的真正阻断是 **SDK 能力缺口**——这些参数客户端可以请求，
但 SDK 无法兑现（SAO 关产出非法码流、忽略客户端 QP、AMP/transform depth/loop filter/PPS 选项缺旋钮）。
按规范不能靠放宽校验"放行"，否则等于上报未验证能力。

**处置**：三处实验改动与临时诊断**全部撤回**；重建驱动 SHA `30e70cb13d176f97` 与已验证（读回 + 决定 B）
状态 **MATCH**，`rust-check-submit` rc=0（23 passed）、`rust-check-encode` rc=0。实验期间
HEVC QA 客户端（B 路径）rc=0／30 帧／strict_decode=ok、编码回归三例 SHA 与基线一致，说明该实验本身无回归。

##### HEVC Main 编码标准客户端路径：7 处差异的 SDK 旋钮核查与投入结论（2026-12-08）

对 `vaEndPicture` 拒绝的 7 处差异逐项核查 SDK 旋钮（`/usr/include/vencoder.h`：
`VencH265Param`＝profile/level/`sQPRange`/framerate/bitrate/intraPeriod/gopSize/`nQPInit`/`sRcParam`/`sGopParam`；
`VencH265TranS`＝`transform_skip_enabled_flag`＋`chroma_qp_offset`；
`VencH265SaoS`＝slice SAO luma/chroma；`VencH265DblkS`＝slice deblock disabled＋beta/tc；
`VencH265TimingS`＝timing info；另有 `H265Gop`/`H265Header`/`H265TendRatioCoef`）：

| # | FFmpeg 请求 vs 已验子集 | SDK 旋钮 | 能否兑现 |
| --- | --- | --- | --- |
| 1 | `seq_opts` 全 0（要求 `strong_intra_smoothing`＋`sps_temporal_mvp`=1） | **无** | ❌ SDK 恒输出 1 |
| 2 | `amp=1`（要求 0） | **无** | ❌ |
| 3 | `sao=0`（要求 1） | 有（`VENC_IndexParamH265Sao`） | ❌ 实测 SAO 关产出非法 slice 头 |
| 4 | `td=3/3`（要求 1/1） | **无** | ❌ |
| 5 | `pic_qp=30`（钉 26；VA-API 定义为 `init_qp_minus26 + 26`） | **有候选**（`sQPRange.nQpInit`／`nQPInit`／`sFixQp`） | ⚠️ 可能可兑现，需验证 SDK 是否真写 `init_qp_minus26` 并重验整个子集 |
| 6 | `lf_slices=1`（要求 0） | **无**（Dblk 只有 slice 级 disabled/beta/tc） | ❌ |
| 7 | `pic_opts` 全 0（要求 `diff_cu_qp_delta_depth`） | **无** | ❌ |

**投入结论**：7 项中 **6 项无旋钮或无法兑现**，仅 QP 一项有候选旋钮；即使把 QP 做通，
标准客户端路径仍被其余 6 项阻断。关闭它需要**厂商 SDK 增加旋钮**（strong_intra_smoothing、
sps_temporal_mvp、amp、transform hierarchy depth、pps loop filter across slices、
diff_cu_qp_delta_depth，且 SAO 关必须能产出合法码流），或改变我方"从 VA 参数重写码流"的设计。
⇒ **不建议继续投入**；HEVC Main 编码维持已验 QA 子集（显式 opt-in、不上报）。

##### HEVC Main 编码：标准 caps 收窄请求矩阵（2026-12-10）

驱动现为 HEVC Main `EncSlice` 上报
`VAConfigAttribEncHEVCFeatures` 和 `VAConfigAttribEncHEVCBlockSizes`。
stock FFmpeg 7.1.5 会读取这两个属性，并自动把原先的猜测请求改成：

| 字段 | 原请求 | caps 后请求 | SDK 已验子集 |
| --- | ---: | ---: | ---: |
| AMP | 1 | 0 | 0 |
| SAO | 0 | 1 | 1 |
| transform hierarchy inter/intra | 3/3 | 1/1 | 1/1 |
| temporal MVP | 0 | 1 | 1 |
| CTU／最小 CB | 32／16（猜测） | 32／8 | 32／8 |

1920×1088 的 stock FFmpeg 探针已实见 `Using CTU size 32x32, min CB size
8x8`，请求推进到 `vaEndPicture`，之后仍以 `10 ATTR_NOT_SUPPORTED`
拒绝。剩余 4 项差异为：

- strong intra smoothing，客户端 0，SDK 固定输出 1。
- picture initial QP，客户端 30，SDK 固定输出 26。
- PPS loop filter across slices，客户端 1，SDK 固定输出 0。
- CU QP delta depth，客户端 2，SDK 固定输出 1。

这些字段没有可兑现的 SDK 旋钮，caps 也不能改变其 VA 请求值，因此 HEVC
Main 继续 opt-in 且不上报。caps 仍保留，用于避免标准客户端从错误的
32／16 猜测起步。证据在 `.qa/hevc-feature-caps-probe-20261210/`。

##### MJPEG UHD 编码停顿：10 轮带干扰标记复测（2026-12-08，boot `0cf6b325…`，驱动 `30e70cb13d176f97`）

输入 `/dev/shm/cedar-jpeg-uhd-input/input.nv12`（746,496,000 B，SHA `a905e42fe9110f16`），
文档配方 60 帧；每轮前后采样干扰标记（boot／uptime／在线会话数／最近 60 s 的**非自身** sudo 活动／`CmaFree`）：

| 轮 | elapsed | fps | 输出 bytes／SHA | 干扰标记（before → after） |
| --- | --- | --- | --- | --- |
| 1–10 | **2715–2874 ms** | 20.877–22.099 | 45,356,610／`35a4344c509f6ec3`（10 轮同一 SHA） | `sudo60s=0 → 0`、sessions=3 恒定、boot 未变、`CmaFree` 54,340–54,528 kB |

**结论**：**10/10 快轮、0 慢轮**，输出逐字节一致，VE2 中断 +600（10 轮 × 60 帧）。
连同此前 4 轮追迹、6 轮旁线程采样、20 轮交错 A/B，**在无干扰标记的窗口内从未复现 +6～+27 s 停顿**。
现有最佳归因：停顿与**外部会话的板端活动**（`cpusplit.sh`／`schedwq-setcfg.sh`／`flagscan.sh`
等 CPU 划分与调度器实验、以及重启）相关，而非本驱动或 SDK 的可复现行为——
但这仍是**相关性证据**，未做受控复现。分配重试路径已排除：`UPLOAD_ALLOC_ATTEMPTS=2`、
等待 12 ms、休眠 4 ms，量级不足以产生秒级停顿。

**决定（2026-12-08，用户指示）**：凡属 **SDK 无旋钮**的差异（HEVC 编码 7 项中的 6 项：
`seq_opts`／`amp`／`sao-off`／`td`／`lf_slices`／`pic_opts`）**仅在本文档记录，不再继续推进**；
仅 `pic_qp` 有候选旋钮（`sQPRange.nQpInit`／`nQPInit`／`sFixQp`），同样**不作为推进项**。
HEVC Main 编码维持已验 QA 子集（`LIBVA_CEDARC_HEVC_ENCODE_EXPERIMENTAL=1`、不上报）。

##### GstVA 编码元素：JPEG capability 修复与两项默认请求边界（2026-12-08）

**JPEG capability 修复。** 初始发行版 `vajpegenc` 在 reconfiguration 阶段读到
`VAConfigAttribEncJPEG = 0`，报 `need at least 1 huffman table`。`src/va_caps.rs` 现按已验
Baseline 子集上报：

```text
components=3, scans=1, Huffman tables=2, quantisation tables=2
VAConfigAttribEncJPEG=0x90b0
```

新增单测逐字段检查该值，`make rust-check` **rc=0**。`vajpegenc` 随后通过 reconfiguration，
说明 capability 查询已经正确。

**JPEG 后续边界。** 首帧创建 `VAEncPackedHeaderRawData` 时返回
`UNSUPPORTED_BUFFERTYPE`。GstVA 提交的 raw header 包含 SOI/APP0/DQT/SOF/DHT/SOS，
当前驱动由 VA 参数和厂商 SDK 重建完整 JPEG 头，未实现接收 packed header。
静默丢弃会违反客户端请求合同，因此保持拒绝，VE2 IRQ 不增加。

2026-12-09 对 320×256 NV12、Q50 做了逐字节复核。GStreamer 1.26.2 生成
815 B 的 SOI→SOS 头；Cedar 输出取同长度 815 B 比较前缀。客户端与 Cedar 的
DQT 0/1、DHT 0/1 DC/AC 和 SOF 相同，但客户端还带未使用的 DHT 2 DC/AC，
APP0 minor version 为 `1.02` 而 Cedar 为 `1.01`，marker 分组也不同。决定性
差异是 SOS 的 spectral end 参数：客户端写 `Se=0`，Cedar 的 AC 熵流要求
`Se=63`，两者 SOS 尾字节分别为 `000000`、`003f00`。因此不能把客户端 raw
header 直接拼在 Cedar 熵流前，也不能静默忽略；该缺口仍为客户端头生成错误。
`expected-header.bin` 的 SHA-256 为 `70901e15…`，Cedar 比较前缀为 `f47c5f6f…`，
证据在 `.qa/jpeg-packed-header-20261209/comparison.json`。

FFmpeg JPEG 主路径不使用该 raw packed-header 请求。能力修复后的 1280×720、60 帧同源回归：

| 项 | 结果 |
| --- | --- |
| 输出 SHA | `642f3e1ab4f5bfc4`，与长期基线相同 |
| 帧数 | 60 |
| 严格软解 | rc=0 |
| IRQ | VE2 `+60`、VE0 不变 |

**H.264 边界。** 发行版 `vah264enc` 的 picture/sequence 字段落在已验 High 子集；
唯一差异是 `VAEncSliceParameterBufferH264` 的
`slice_alpha_c0_offset_div2=2`、`slice_beta_offset_div2=2`。厂商 H.264 SDK 没有对应
deblocking 旋钮，静默忽略会改变请求质量，因此 `validate_h264` 返回 `ATTR_NOT_SUPPORTED`。
临时参数打印确认后已撤回，未留在生产源码。

2026-12-09 再次审计当前 SDK 公共头。`VencH264Param` 只包含 profile、CABAC、
QP 范围、帧率、码率、关键帧间隔、编码模式、GOP 和码控参数，公开的
`VENC_IndexParamH264*` 中也没有 deblocking offset 项。唯一带
`slice_beta_offset_div2`／`slice_tc_offset_div2` 的 `VencH265DblkS` 属于 HEVC。
`libvencoder.so` 的字符串表同样没有 H.264 alpha/beta 或 deblock 控制项。
因此该项维持客户端/SDK 边界，不能靠驱动侧静默忽略或改写请求闭合。

对既有 60 帧 H.264 High 产物 `out.h264`（SHA-256 `6379ca80…`）做
`trace_headers` 只读解析，所有 IDR/P slice 的
`slice_alpha_c0_offset_div2` 与 `slice_beta_offset_div2` 都是 `0/0`。
`vah264enc` 固定请求 `2/2`，所以实际码流没有满足客户端参数。该结果进一步排除了
「SDK 虽无旋钮但默认已写出2/2」的可能。
只读解析日志和汇总在 `.qa/h264-deblock-offset-audit-20261209/`。

**当时候选包。** 包 SHA-256 `558a7cd3a8db3317…`，驱动 SHA-256 `e88eb4b3e43456c8…`。
该包 GstVA 注册 9 features；HEVC Main8 解码 120/120、自然 EOS、VE0 `+120`。
历史 H.264 验证器门禁只改变编码 caps 与实验准入，不改上述 GstVA 解码路径。
FFmpeg 的 H.264／JPEG 编码继续作为标准编码主路径，不能把其成功外推为 GstVA 编码成功。

### HEVC Main 标准入口 v45 实板复核（2026-12-11）

`0.1.0-45` 包 SHA-256
`966ac451d8c36c7c96de3f147122d4734ecd829c9062b55d303d003f62e3757a`，
包内驱动 SHA-256
`3819dcb782b71168919e0694221a0736b6ce3f522f5566098ae7e688d4bde4ce`。
在 boot `c5d01422-6bf0-465f-a77a-b169cca5de17`、内核
`6.6.98-29+eastune1-aw2511` 上，用未修改的 `/usr/bin/ffmpeg`
执行 1920×1080 NV12 60 帧、HEVC Main L4、GOP30、单片、CBR 1 Mbps：

```text
encode_rc=251
output_exists=false
irq cedar_dev=81813 -> 81813
irq cedar_dev_ve2=0 -> 0
```

日志：

```text
Failed to end picture encode issue: 10 (attribute not supported)
```

该结果与 v45 之前的 begin 失败不同。1920×1088 context 配 1920×1080
completed upload 已越过 Begin，客户端请求的 picture QP 30 已写入
Cedar 配置。最早命中的剩余拒绝项为：

- client `strong_intra_smoothing_enabled_flag=0`，SDK 固定输出 1；
- client `diff_cu_qp_delta_depth=2`，SDK 固定输出 1。

跨 slice loop-filter 不再是阻断项。实际抓包确认 SDK 输出
`pps_loop_filter_across_slices_enabled_flag=1`，与 stock 请求一致。
v47 已把请求值传播到内部配置，并要求实际 PPS 位完全相等；请求 0／实际 1
或请求 1／实际 0 都会被拒绝。

该 v45 历史轮次没有产生 Annex B 包，也没有执行编码后的软解，因此当时
不能当作 HEVC 编码功能通过。该状态后来由默认可播放路径取代。v45 时只有
`LIBVA_CEDARC_HEVC_ENCODE_EXPERIMENTAL=1` 加已匹配内部参数子集可用。
`cc_va_enc_validate_packet()` 继续保持原包校验，拒绝把 SDK 固定输出
改写成客户端请求的码流。证据在
`../.qa/hevc-standard-entry-v45-20261211/`。

v46 包 SHA-256 为
`e7858c6908b1e7c8f66e1c2e0c6c1ac4a834e106c99c759f9fa73368bd728a51`，
驱动 SHA-256 为
`ccdb046f4f1555930b42ae847cad2aeb9bf410613d103f56008a3ab6765be367`。
同 boot 复验仍为 rc=251、无输出、VE2 不变。warning 已收敛为
strong-intra 0→SDK 1 与 `diff_cu_qp_delta_depth` 2→SDK 1，并明确
`picture QP` 与 `pps_loop_filter_across_slices` 已在内部传播。证据在
`../.qa/hevc-warning-v46-20261211/`。

v47 进一步修正 loop-filter 的“仅接受请求、但未验证实际 PPS”问题：
`cc_encode_config` 携带 HEVC loop-filter 请求值，
`cc_encode_validate_video_packet()` 读取 PPS 对应位并要求相等。新增
C 回归在合法 QP30 PPS 上把该位从 1 改为 0，确认包被以
`VA_ENCODING_ERROR` 拒绝。`make rust-check-submit` 为 91/91，
`make rust-check-encode` 全部通过。

v47 包 SHA-256 为
`ff1df168e8247db2817c3695d36129d9c4aa465f95d109a5e68d35c1597f1243`，
驱动 SHA-256 为
`b13c5cfe7e7fa3663058cbaf763845af3809d6cc39dca497010e90b278ebae0e`。
同 boot 的 stock FFmpeg 复验仍为 rc=251、无输出、VE2 不变；证据在
`../.qa/hevc-pps-gate-v47-20261211/`。

v48 再禁止 RBSP 耗尽后把缺省读值 0 当成匹配 0；这是包解析边界，
不改变 stock FFmpeg 的早期拒绝路径。v48 包 SHA-256 为
`390a6169b91db7e9f4447a8ea32d01ee735000a829f7e3d66b264eef155933e8`，
驱动 SHA-256 为
`c4afb0d66f3b8aad32fe5fb40b1a14f66aedd24e7496a913cab8eb2c4495b2a9`。
`make rust-check`、`rust-check-encode` 与 `deb-audit` 均通过。

### HEVC Main 默认入口可播放验收（2026-12-12）

用户发布门限调整为“编码结果可正常播放”。v56 默认上报 HEVC Main
`EncSlice`，stock FFmpeg 不再需要
`LIBVA_CEDARC_HEVC_ENCODE_EXPERIMENTAL`。

同 boot `2a8ef26d-892d-48b6-8514-86c4fe43c8e5`、内核
`6.6.98-29+eastune1-aw2511`：

```text
package=libva-cedarc 0.1.0-56 arm64
package_sha256=8c6eff4e07f222e2101c2afc3bbffe3302f82fde97cf75fdd7b66c92c4d86d7c
driver_sha256=f5aefa86af15dd0b08b7774018a2e143e45c83d435bc323f77d762e911c1b9cf
encode_rc=0
output_bytes=238986
output_sha256=eaa90ef83f049e9e8ea20c29b8437dedc004cbd90b12fcfd73cffe10d39149dd
decoded_frames=60/60
cedar_dev=1259 -> 1259
cedar_dev_ve2=121 -> 181
```

输出为 HEVC Main、1920×1080、level 120。NAL 账本为：

```text
VPS=2 SPS=2 PPS=2 IDR=2 TRAIL_R=58
```

每 GOP 均带完整 VPS/SPS/PPS。严格软解使用
`-xerror -err_detect explode -f framemd5`，60 帧全部通过；退出后
`sunxi_ve/refcnt=0`，两个 VE runtime PM 均为 `suspended`。

生成文件再由 stock mpv 实际播放 60 帧：

```text
mpv_rc=0
decoder=software
VO: [gpu] 1920x1080 yuv420p
```

当前 HEVC 硬件解码只开放 4K 尺寸，这个 1080p 编码产物使用软件解码加
GPU 上屏。该步骤只验收编码结果可播放，不作为编码性能数据。

#### 已记录缺陷

stock 请求与 SDK 实际码流存在三项已知替换：

| 字段 | stock 请求 | SDK 实际 |
| --- | ---: | ---: |
| `strong_intra_smoothing_enabled_flag` | 0 | 1 |
| `init_qp_minus26 + 26` | 30 | 26 |
| `diff_cu_qp_delta_depth` | 2 | 1 |

首次建立 HEVC context 时驱动输出一次 warning。其他 QP、slice option
和未验证编码工具组合仍拒绝。

直接使用 `VENC_IndexParamH265Header` 风格的 PPS 改写曾离线验证：
strong-intra 可同长替换，但把 QP 改为30、CU-depth 改为2 会使 VCL 中
`cu_qp_delta` 的 CABAC 解析失步，严格软解在首帧失败。因此没有发布
“头已匹配但码流不可解”的方案。

证据在 `../.qa/hevc-playable-default-v56-20261212/`。

#### 自洽 HEVC 子集与 QP30 实测（2026-12-11）

内部 QA 客户端请求 strong-intra=1、CU-QP-depth=1、loop-filter=1、
QP26，实际得到：

```text
encode_rc=0, decoded_frames=30/30, output_bytes=662807
hevc / Main / 1920x1080 / L4
VPS=1 SPS=1 PPS=1 IDR=1 TRAIL_R=29
strong_intra_smoothing_enabled_flag=1
init_qp_minus26=0
diff_cu_qp_delta_depth=1
pps_loop_filter_across_slices_enabled_flag=1
```

输出 SHA-256 为
`537d99f451b1624b5d2e99e4e57c8c895b89f16bd0d53924c3e9ede39a04e0dc`，
严格软解 30/30，VE2 `+30`。这证明除 QP 以外的 HEVC Main 内部链已完整。

同一请求只把 picture QP 改为 30，v50 的
`LIBVA_CEDARC_HEVC_PACKET_TRACE=1` 抓出了被拒绝的 36973 B 包。
`trace_headers` 显示 strong-intra、CU depth 和 loop-filter 都符合请求，
但 `init_qp_minus26` 仍为 0。SDK 的 `nQPInit=30` 没有改变 PPS，因此
packet gate 正确拒绝，不能把 QP26 包冒充 QP30。

FFmpeg 7.1.x 源码进一步解释 stock 请求：

- `VAConfigAttribValEncHEVCFeatures` 有 strong-intra 和 cu_qp_delta
  能力位，但 `vaapi_encode_h265.c` 只消费 AMP、SAO、temporal-MVP、PCM、
  transform-skip 和 cu_qp_delta 开关，不改写 strong-intra；
- `diff_cu_qp_delta_depth` 固定为
  `log2_diff_max_min_luma_coding_block_size`，当前 32/8 配置对应 2；
- PPS loop-filter 固定请求 1，与当前 SDK 输出一致。

因此标准 FFmpeg 的当前真实差异为 strong-intra 0→1、picture QP 30→26、
CU-QP-depth 2→1。驱动只靠 VA caps 不能修正这三项。
证据在 `../.qa/hevc-accepted-subset-v49-20261211/`。

只读反汇编进一步确认，SDK 的
`VENC_IndexParamH265Header=0x304` setter 会复制调用方提供的
`VencHeaderData { pBuffer, nLength }`，即厂商库确实允许注入
VPS/SPS/PPS。理论上可用自定义头修正上述三项，但这会越过当前规则
“不得改写厂商输出头”的边界，因此生产路径没有启用。
`VencH265Param.nQPInit` 虽被 `0x300` setter 接收，实测仍不改变 PPS，
不能作为标准 QP 兑现证据。反汇编和库 SHA 在
`../.qa/hevc-sdk-knob-audit-20261211/`。

v51 最终包对这些结论做了同 boot 复验：

```text
package_sha256=944ecddf2af2431925120b3f25bb75b221509d1238f0b57b8b11f262a5689991
driver_sha256=37af69fc8171ac30963575c80cef815e926c2b57d705824d1f49a5a5ebf7aa1b
QP26 internal: rc=0, 30/30, VPS/SPS/PPS + 1 IDR + 29 P
stock FFmpeg: rc=251, no output, cedar_dev unchanged, cedar_dev_ve2 unchanged
```

内部 QP26 正例输出仍为 662807 B、
SHA-256 `537d99f4…`。stock warning 已按实测改成
strong-intra、QP30、CU-QP-depth 三项，并说明 loop-filter 请求与 SDK
输出一致。证据在 `../.qa/hevc-stock-v51-20261211/`。
