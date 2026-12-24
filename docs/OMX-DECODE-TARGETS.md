# A733 OMX 与 GStreamer VA-API 解码对比

## 快速索引

- [当前能力缺口](CAPABILITY-GAPS.md)
- [v56 与 v57 的原版 FFmpeg 尾速、像素和实板测试条件](HIL-MATRIX.md)
- GstVA 标准客户端打通 → `grep -n "GstVA 标准客户端打通"`
- 六行解码差距的定稿归因 → `grep -n "六行差距的定稿归因"`
- ASP IOVA 复用＋四槽预测（移植与板测）→ `grep -n "ASP IOVA 复用＋四槽历史间隔预测：主树移植与板端验证"`
- P1 Main8 忙碌 IDR 延后绑定 → `grep -n "P1 HEVC Main8 忙碌 IDR 延后绑定"`
- H.264 8-bit UHD30 exact Baseline／CB／Main／High → `grep -n "H.264 8-bit UHD30 exact"`
- H.264 hardware maximum 4096×2304@30 → `grep -n "4096×2304@30"`
- AVC exact UHD 已归还 IOVA 映射复用与最终同客户端尾速 → `grep -n "AVC exact UHD 的已归还 IOVA"`
- H.264 1080p 多 picture 显示归还与重排长片提升 → `grep -n "H.264 1080p 多 picture 显示归还"`
- VP9 Profile 0 1080p60、精确 UHD60 映射复用与原装 OMX → `grep -n "VP9 Profile 0精确"`
- H.264 Annex B zero-search acceptance → `grep -n "zero-search"`
- HEVC Main10 I/P 普通构建 4→11 槽最终结果 → `grep -n "HEVC Main10 I/P 普通构建的已归还映射上限"`
- HEVC Main10 A1 重排 4→11 槽最终结果 → `grep -n "HEVC Main10 A1 重排4→11槽"`
- Jellyfin HEVC Main10／HDR10 UHD60 的 8bit／10bit 600 帧复核 → `grep -n "Jellyfin HEVC Main10／HDR10"`
- 当前 H.264 最终包的 Jellyfin HEVC 10bit／8bit 回归 → `grep -n "Jellyfin HEVC 10bit／8bit 当前最终包回归"`
- MJPEG 当前最终包／旧包 A/B／stock profile → `grep -n "MJPEG 客户端热点只读诊断"`
- MPEG-4 MP4 的 mpv `probe-info` 标准播放门 → `grep -n "MPEG-4 的 mpv 容器对照"`
- 最终包编码回归／补测 → `grep -n "最终包的编码回归\|最终包补测"`
- 板端重启归因与协调风险 → `grep -n "板端重启归因与协调风险"`
- 历史隔离产物的迁移结果 → `grep -n "隔离产物审计"`


两端使用同 SHA 片源。GStreamer 复测显式指定硬解元素，末端统一为
`fpsdisplaysink video-sink="filesink location=/dev/null" text-overlay=0 sync=0`。
表中保留截图的 15 行（11 个正向目标）和 12 行对照。4K 测点为 UHD 3840×2160。
旧版 `vaapi` 元素的补测列在同工况的 VA-API 单元格内。

## 复测入口

主机需 Python 3.11+、`ffprobe`、SSH 和 `flock`。按清单的文件名将原样片与逐帧参考放入
`samples/a733/`，也可用 `--media-dir` 指定其他目录。参考为每帧可见 NV12 字节的 SHA-256，
每行一个哈希。`tests/make_visible_reference.py` 生成软件解码参考，
HEVC Main10 和 VP9 P2 取原 10-bit 分量的高 8 位（`>>2`）。
MJPEG 和 MPEG‑4 压力片沿用清单中的硬件参考。软件解码的舍入可能不同，
生成脚本只创建新文件，已有路径会被拒绝。
板端需已安装待测 `libva-cedarc` arm64 包、兼容的 CedarC SDK、厂商 OMX 与 GStreamer 插件，
以及 Python 的 `gi.repository` 下的 Gst、GstVideo 和 GstAllocators。
[片源、SHA 和工况清单](../tests/omx-manifests/a733-gst.json) · [Debian 包构建与部署](DEBIAN.md)

```sh
python3 -B tests/a733_gst_matrix.py --plan-only
python3 -B tests/a733_gst_matrix.py --check-fixtures
python3 -B tests/test_a733_timing.py
python3 -B tests/a733_gst_matrix.py --run --board "$A733_SSH" --log-dir .qa/a733-gst-run
```

`A733_SSH` 填已授权 163 板的 SSH 目标。若 SSH 使用单独的 `known_hosts` 名称，传
`--host-key-alias`。可用 `--runtime-sha256` 传入已验板端文件的 SHA 清单锁定 SDK 和驱动。
该脚本用于复现原装 GStreamer 对照。需要指定对照包时传 `--deb PATH`，
板端从本轮暂存目录加载完整包内的驱动和 anchor。新驱动验收使用原版 FFmpeg。
脚本在本地解析 `--board` 的 IPv4 地址，用同一地址指定 SSH 主机和控制机 IP 锁。
拿锁后重新做板端准入，取回证据并清理暂存后释放。外层无需再加同一把锁。
`--case ID` 可重复指定工况，`--pixel-probes` 单跑有参考的线性 OMX 输出。
SSH 配置不在默认位置或本机默认配置不可用时，传 `--ssh-config PATH`；需要完全绕过用户配置时用 `/dev/null`。

现行板测规则只持有按远端 IP 命名的控制机锁。下文历史记录中的“双锁”或板端锁描述保留为当时证据。

功能轮核对自然 EOS、NULL、逐帧 PTS、可见尺寸、实际解码库、VE IRQ、READ 映射和 `filesink` 写入字节。
源 PTS 不全时保留记录。原装线性输出缺平面元数据时，计时后追加一次请求 `GstVideoMeta` 的像素轮。
AVC High、MJPEG 和 VP8 两端全程声明支持 `GstVideoMeta`。VA 功能轮确认 `filesink` 收到单个 `VAMemory`。
同片两路收齐帧时以 OMX／VA、VA／OMX、OMX／VA 交错测三轮。
在 `filesink` 输入 pad 记录单调时钟，取最后 `min(300, N // 2)` 个 buffer 间隔，
其中 N 是预期帧数。少帧、丢帧、计时不完整或未自然 EOS 的轮次不计分。
旧报告中的全程 fps 和 `avgfps @帧数` 只作历史诊断，不能与新尾速直接比较。
净荷峰值取 DTS 的 1 秒滑窗，无 DTS 时用 PTS。
裸 AVS 用序列头的 30 fps 核算净荷，提交原始包边界并保留时间戳缺失状态。
表中按实际协商显示可见尺寸。写入为零的 FPS 记为计数诊断，AFBC 保留表面字节吞吐。MPEG‑1／2／4
和 XVID 压力流按实际码率与帧率记录，仍需各自合规流来验规格。

证据目录包含 `comparison.md`、`report.tar.gz`、`board.log` 和 `ssh.rc`。退出码 0 表示收集完成，须逐行看结果。
退出码 75 表示准入或清理 HOLD。可从回包重新生成同一张表。

```sh
python3 -B tests/a733_gst_matrix.py --report .qa/a733-gst-run/report.tar.gz
```

### 客户端格式协商边界

**用户已明确禁止修改 VA 客户端。** 历史 GstVA／gstreamer-vaapi 私有补丁只作为
旧实验记录，不再登记、构建或用于当前验收。stock GstVA 1.26.2 对 Main10
和 VP9 P2 按 `YUV420_10` 协商，因此当前高 8 位像素验收使用原版 FFmpeg
标准 VA-API 读回，不要求客户端改 caps 或派生路径。

不同 sink 的 FFmpeg、原生 CedarC 和旧 OMX 结果见[历史记录](OMX-DECODE-HISTORY.md)。

## 163 板实测

2026-12-01，163 板使用 Tina 1.5.5 系统 SDK、私有 `libva-cedarc 0.1.0-15` arm64 包、
GStreamer `1.26.2-2` 和原装 gst-omx `1.18.3-1.1`。VA 侧启用上述两个私有插件。关闭全局 4K 自动缩放。
61 个路径条目使用 18 份固定 SHA 样片，41 项进入管线，完成 75 轮计时。OMX 有 16 项收齐帧，
逐帧验像素的 7 项累计 **1890/1890** 匹配。
主批 VA 的 9 条路径累计 **2460/2460** 帧匹配，含两次同源 VP9 P2。旧版 Main10 I/P 与 P2 用加入
高 8 位协商的同版插件补测，各 **120/120** 帧匹配。两项补测的六轮 fps 记在对应单元格，
回包见 `.qa/gst-va-repair/legacy-10bit-15-retry/`。每轮 `filesink` 写入量等于原表面大小之和。
XVID 576p B 帧样片有一个 AVI 时间空槽，源有 149 张实际图像，OMX 在 EOS 时交付了 150 个缓冲。

同一矩阵使用发行版插件时，`0.1.0-14` 已通过 `vah264dec`、`vajpegdec` 和 `vavp8dec` 的 **1050/1050** 帧，
回包见 `.qa/gst-va-repair/full-14/`。该包配板上原版 FFmpeg，对以上三项以及
Main10 I/P、VP9 P2、MPEG‑4 Simple 1080p、MPEG‑4 ASP 1080p 共匹配 **1890/1890** 帧，均自然 EOF。
见 `.qa/gst-va-repair/ffmpeg-14-drm-source/report.tar.gz`。
合入 `0.1.0-16` 的 MPEG‑4 路径用原版 FFmpeg 只读直映核对了 Simple 1080p、ASP 1080p 和
Simple 720×576，合计 **750/750** 帧与原装 OMX 的可见像素 SHA 一致。活树重建主包的 SHA-256 为
`6d92c09da18d7986a72be0c77a4a3ecb327081d114ef9cb6436cd35b0de7d974`，与实板功能轮使用的包逐字节一致。
576p25 对照片含 6 个 I 图、144 个 P 图，GOP 为 25。两路 150 个输出 PTS 与原片逐帧一致。
见 `.qa/gst-va-repair/ffmpeg-mpeg4-16/report.tar.gz`。

同一批 576p25 无读回计时按 VA／OMX、OMX／VA、VA／OMX 交错。原版 FFmpeg 使用
`wrapped_avframe -f null`，原装 OMX 使用 `fakesink`。每轮从子进程启动计至退出，
均交付 150 帧并自然结束，VE0 IRQ 增加 150，VE2 IRQ 不变。
见 `.qa/standard-va-576p/timing/report.tar.gz`。

MPEG‑4 Simple 1080p60 压力片含 11 个 I 图、289 个 P 图。无读回计时沿用相同的交错顺序和 sink，
同一 boot 下每轮交付 300 帧并自然结束，VE0 IRQ 增加 300，VE2 IRQ 不变。
见 `.qa/standard-va-1080p/timing/report.tar.gz`。

通用 ASP 1080p60 沿用同样的无读回计时，六轮均交付 300 帧并自然结束，VE0 IRQ 增加 300，VE2 IRQ 不变。
`xvid-generic-asp.avi` 的 300 个原始视频包均无 PTS。见 `.qa/standard-va-1080p/asp-timing/report.tar.gz`。

#### MPEG-4 ASP 1080p60 的解码等待和提交间隔

原始最慢轮为 VA `va-1` 的 2,988.401 ms（100.388 fps）和 OMX `omx-2` 的 2,665.446 ms
（112.552 fps），300 帧相差 322.956 ms。原回包只记录了进程墙钟。后续在另一次启动中
复用同一片源（`06df548e…`）、同一 `0.1.0-16` 主包（`6d92c09d…`）、原始命令和无读回
sink，交错采集三对诊断轮。每轮取得 300 次有 VE 等待的 `VideoEngineDecode`、300 次
`WAIT_VE_DE` 和 300 次 `FlushSbmData`。各轮交付 300 帧，自然 EOF/EOS，VE0／VE2 IRQ
增量 `+300/+0`，探针零丢样。

下表按 `CLOCK_MONOTONIC` 分摊诊断最慢轮的进程墙钟，两侧均为第 3 轮，单位 ms。

| 计时段 | VA | OMX | VA − OMX |
| --- | ---: | ---: | ---: |
| 进程启动至首次有 VE 等待的解码调用入口 | 186.297 | 325.504 | −139.207 |
| 300 次 VE 等待 | 2,089.206 | 2,090.264 | −1.057 |
| 这 300 次解码调用内的其余时间 | 49.079 | 26.805 | +22.274 |
| 上一帧解码调用返回至下一帧解码调用入口（299 段） | 697.166 | 154.611 | +542.555 |
| 最后一次有 VE 等待的解码调用返回至进程退出 | 24.849 | 161.105 | −136.256 |
| **进程总计** | **3,046.598** | **2,758.289** | **+288.309** |

三对交错轮的解码调用间隙差分别为 +494.416、+593.083、+542.555 ms。第 3 轮 VA 的
697.166 ms 中，从上帧解码返回到 `vaEndPicture` 返回占 158.874 ms，相邻 `vaEndPicture`
之间占 271.617 ms，下帧 `vaEndPicture` 入口到解码入口占 266.675 ms。此间的 IOVA GET/FREE
分别占 69.528／127.843 ms，合计 197.371 ms，已计入这三段。

以每个 AU 入队前的 `FlushSbmData` 返回至下一次 `FlushSbmData` 入口衡量提交间隔，
第 3 轮累计 VA 2,798.786 ms、OMX 2,199.455 ms。其中与 VE 等待重叠的时间分别为
2,082.262 和 2,083.232 ms，扣除重叠后分别为 **716.524 和 116.224 ms**。这一组数
是对同一墙钟的另一种划分。逐轮时间戳及复算结果见 `.qa/mpeg4-asp-standard-phases/hil-31/`
中的 `*.observe.jsonl`、`timed.jsonl` 和 `account.json`。

#### MPEG-4 ASP 1080p60 的 IOVA 租约

上述 ASP 样片含 5 个 I 图像和 295 个 P 图像。隔离包 `0.1.0-16~asp-iova1` 用原版
FFmpeg 提交 1920×1080 ASP VLD，在实际 FBM 绑定时记录解码目标和私有重复 fd 的
`dev/ino`、大小、pitch、UV offset、IOVA 和 VE handle。按绑定代际将同一 `(FBM, VideoPicture)`
的成功 `ReturnPicture` 和实际 `FbmReturnBuffer` 归还回调归入对应的 AU。
实验开关 `LIBVA_CEDARC_MPEG4_ASP_IOVA_REUSE=1` 只允许已完成、双侧归还并解绑的同一对象命中，
每个上下文最多保留 4 个已归还的空闲映射。

关闭复用的审计轮用 11 个 DMA-BUF 完成 300 张图。289 次再次选中同一对象时，前一笔
租约已完成双侧归还和解绑。298 笔 SDK 归还发生在绑定后的第 2 个 AU，AU 299、300
在关闭上下文的 reset 中归还。显示侧有 1 笔在当前 AU 归还，298 笔在下一个 AU 归还，
AU 300 的显示归还未在运行中发生。见 `.qa/mpeg4-asp-iova/hil-off-r3/off.leases.json`。

开启复用的独立功能轮使用 28 个 DMA-BUF，48 次命中均核实同对象、原映射仍有效、
旧租约双侧归还且先于新绑定完成解绑。例如 AU 12 沿用 AU 1 的 `dev/ino=9/28422`、
IOVA `0xf2000000`，显示侧在 AU 1 归还，SDK 在 AU 3 归还并解绑。该轮实际 GET/FREE
各 252 次，300 帧 1920×1080 可见 NV12 的 SHA-256 与同片原装 OMX 逐帧一致，
自然 EOF，FFmpeg 退出 0。原 AVI 的 300 个视频包均无 PTS。见
`.qa/mpeg4-asp-iova/hil-functional/on.leases.json` 和同目录的 `ffmpeg-xvid-generic-asp.avi.framehash.log`。

同一 boot 下交错运行关闭复用、开启复用和原装 OMX，各三轮。VA 使用同一实验包和
`wrapped_avframe -f null`，OMX 使用 `fakesink`。每轮从进程启动计至退出，均为 300 帧、
自然 EOF/EOS，VE0／VE2 IRQ 增量 `+300/+0`。

| 1080p60 ASP | 三轮 fps | 中位 fps | 最慢 fps |
| --- | --- | ---: | ---: |
| VA 关闭复用 | 101.096／101.901／100.818 | 101.096 | 100.818 |
| VA 开启复用 | 103.639／103.126／104.283 | 103.639 | 103.126 |
| 原装 OMX | 113.417／114.040／111.913 | 113.417 | 111.913 |

开启组每轮 GET/FREE 各 194／195／193 次，命中 106／105／107 次，关闭组每轮 GET/FREE
各 300 次。两臂 GET/FREE 错误均为 0。按同批最慢轮，开启组提高 **2.29%**，距原装
OMX 仍差 **8.787 fps**。包 SHA-256 为 `76e917ca098c8909c3c11141e7369b1bbcd10fe8f5e07f462d78815ffc8094dd`，
逐轮命令、墙钟及映射计数见 `.qa/mpeg4-asp-iova/hil-timing/timed.jsonl` 和 `comparison.json`。

**四个空闲映射的保留顺序。** 离线固定两份 300 AU 账本的对象请求和归还顺序，
仅在解码完成、SDK/显示均归还并解绑后的 AU 末尾选择保留项。按现行 slot 下标回放，
逐笔复现了功能轮全部 48 次命中及 252 次 FREE 的 AU 和阶段。下表每格为整片的 GET 次数，
含退出清理的 FREE 总数与 GET 相等。

| 四槽策略 | 无读回序列（11 个对象） | 像素功能序列（28 个对象） |
| --- | ---: | ---: |
| 现行顺序，优先保留低下标 slot | 193 | 252 |
| 满时优先保留较早归还的项，允许直接释放新归还项 | 172 | 248 |
| 用同对象最近一次绑定间隔预测下次绑定，优先保留预计先用的项 | 170 | 248 |
| 已知全部后续请求时的最少次数 | 167 | 248 |

预测策略把最近两次绑定的 AU 间隔加到最近一次绑定 AU。对象只有一次绑定记录时，以截至
当前出现过的不同对象数估计间隔。无读回序列实采时关闭了缓存，实测 GET/FREE 各 300 次；
表中的 193 次是同序列现行四槽策略的回放值。该序列仅调整保留顺序最多可再省 **26 次
GET 和 26 次 FREE**，预测策略省 23 次，优先保留较早归还项省 21 次。功能序列最多各省 4 次。

功能轮有 272 次同对象再绑定，其中 224 次发生在原映射 FREE 之后，48 次沿用原映射。
例如 `dev/ino=9/28440` 的 AU 10 租约在 AU 12 已双还并解绑，AU 16 才被释放，AU 21
再次绑定该对象。现行策略在原日志第 3402 行 FREE，随后第 3521/3522 行重新 GET/绑定；
优先保留较早归还项的回放在 AU 21 命中。复算命令为 `python3 -B .qa/mpeg4-asp-iova/replay-idle.py`。
两份逐 AU 释放和再绑定表及汇总见 `.qa/mpeg4-asp-iova/replay/`。正式三轮保存了各轮映射计数汇总。

#### MPEG-4 ASP 绑定间隔预测实板对照

隔离包 `0.1.0-16~asp-iova2` 在成功绑定后更新该对象的历史。每次回收时，从已完成解码、
双侧归还并解绑的候选映射中选取预计最早再次使用的四项。同一对象只有一次绑定记录时，
使用当前已见对象数估计间隔。每个上下文最多记录 32 个对象的历史，超过容量即回退到原槽位顺序。
旧、新策略都启用 IOVA 复用，新策略另设置 `LIBVA_CEDARC_MPEG4_ASP_IOVA_PREDICT=1`。

163 板功能轮使用 28 个 DMA-BUF，预测策略全程生效，四槽空闲上限内命中 54 次，
GET 和 FREE 各 246 次。按本轮真实请求和归还顺序独立回放，54 次命中的新旧租约配对和
246 次释放的 AU、阶段逐一吻合。标准 FFmpeg 的 300 次 `vaEndPicture` 全部成功，
300/300 帧可见 NV12 与原装 OMX 的逐帧 SHA-256 相同，进程自然 EOF。见
`.qa/mpeg4-asp-iova-predict/hil-functional/decision-check.json`。

同包、同 boot、无读回交错三轮的结果如下。GET 和 FREE 均为驱动目标映射的计数。

| 1080p60 ASP | 各轮 GET（FREE 同数） | 各轮 fps | 中位 fps | 最慢 fps |
| --- | --- | --- | ---: | ---: |
| VA 原槽位顺序 | 194／193／193 | 103.847／105.364／104.029 | 104.029 | 103.847 |
| VA 历史绑定间隔 | 171／171／171 | 103.371／105.169／104.103 | 104.103 | 103.371 |
| 原装 OMX | — | 113.161／112.742／111.065 | 112.742 | 111.065 |

三对中 GET 和 FREE 各减少 23／22／22 次，累计各减少 67 次（11.55%），映射与释放错误均为 0。
按每对的进程墙钟，预测策略依次多用 13.298、5.272 ms，少用 2.045 ms。
本批最慢轮降低 0.476 fps（0.46%）。九轮均交付 300 帧并自然结束。原始命令、环境、
运行时长及映射计数见 `.qa/mpeg4-asp-iova-predict/hil-timing/timed.jsonl` 和 `timing-summary.json`。

#### MPEG-4 ASP 预测策略的耗时分解

`0.1.0-16~asp-iova3` 复用上述六轮 VA 命令，同片、同包交错三对，以 `CLOCK_MONOTONIC`
记录驱动历史更新、候选扫描、排序和针对目标 DMA-BUF 的 GET/FREE。每个驱动 GET/FREE
均与同线程、同方向的唯一内层 VE ioctl 配对。相邻 `vaEndPicture` 间隔从上次返回计至
下次入口。六轮各交付 300 帧并自然 EOF，VE0／VE2 IRQ 各 `+300/+0`，两套记录零丢样。

| 每 300 帧，单位 ms | 第 1 对 | 第 2 对 | 第 3 对 |
| --- | ---: | ---: | ---: |
| 新策略排序本身，旧策略为 0 | 0.563 | 0.612 | 0.574 |
| 历史更新、候选扫描和排序合计，新减旧 | +1.496 | +1.602 | +1.530 |
| 目标 IOVA GET，新减旧 | −3.010 | −2.993 | −5.567 |
| 目标 IOVA FREE，新减旧 | −6.663 | −7.249 | −9.687 |
| 299 个相邻 End 间隔，旧 → 新 | 251.154 → 260.454 | 251.187 → 270.522 | 254.705 → 247.115 |
| 进程墙钟，新减旧 | +23.380 | +24.534 | −17.877 |

第 1 对的 299 个 End 间隔合计增加 9.300 ms，最后一个驱动时间戳至进程退出增加
22.072 ms。第 2 对的 End 间隔增加 19.335 ms。第 3 对的间隔缩短 7.590 ms，
与 IOVA 节省同向。预测策略扣除历史、扫描和排序后每轮仍净省约 8.2–13.7 ms，
约占进程墙钟 0.3–0.5%。采集包在上下文关闭及进程退出时输出时间戳，尾段含日志开销。
原三轮无探针的进程差为 +13.298／+5.272／−2.045 ms，仅有总墙钟。
逐阶段耗时、重叠区间及原始配对见 `.qa/mpeg4-asp-predict-phases/hil-phases/account.json`。

#### MPEG-4 ASP 预测策略的输入解码线程数

163 板复用 `0.1.0-16~asp-iova2` 和 `xvid-generic-asp.avi`，两臂均开启四槽历史间隔预测。
单输入线程组只在 FFmpeg 的 `-i` 前增加 `-threads:v 1`。单线程功能轮的 300/300 帧
1920×1080 可见 NV12 均与原装 OMX 参考的 SHA-256 相同，300 次 `vaEndPicture` 成功并
自然 EOF。20 个 DMA-BUF 上的 86 次命中和 214 次释放逐笔符合该轮绑定和双侧归还记录。
功能回包见 `.qa/mpeg4-asp-input-threads/hil-functional/decision-check.json`。

同包、同 boot 下按默认／单线程、单线程／默认、默认／单线程交错运行。以无探针
`wrapped_avframe -f null` 计时，从进程启动到退出。随后按相同顺序独立采集每个
`vaEndPicture` 的入口和返回时间。

| 输入解码线程 | 三轮吞吐（fps） | 中位／最慢（fps） | 每轮 GET／FREE | 三个诊断轮各 299 段相邻 End 间隙之和（ms） |
| --- | --- | ---: | ---: | --- |
| 默认 | 104.481／103.394／103.512 | 103.512／103.394 | 171／171 | 264.353／256.874／253.731 |
| 单线程 | 110.783／117.037／118.091 | 117.037／110.783 | 4／4 | 119.772／236.036／122.098 |

单线程最慢轮提高 **7.15%**。三对诊断轮的 End 间隙累计分别缩短 144.580、20.839、
131.633 ms。每轮调用 End 的线程数从 9 降至 1。无读回计时轮每轮映射命中数从
129 增至 296，两组均交付 300 帧并自然 EOF。逐轮命令、映射计数与间隙复算见
`.qa/mpeg4-asp-input-threads/hil-compare/input-thread-comparison.json` 和同目录 `timed.jsonl`。

单输入线程 VA 与原装 OMX 的同批对照沿用已验收的 ASP 样片、预测策略和两端原命令，
在 163 板同一 boot 内依次运行 VA／OMX、OMX／VA、VA／OMX。吞吐按 300 帧除以进程启动
至退出的墙钟计算。

| ASP 1080p60 | 第 1 轮 fps | 第 2 轮 fps | 第 3 轮 fps | 中位 fps | 最慢 fps |
| --- | ---: | ---: | ---: | ---: | ---: |
| 单输入线程 FFmpeg VA | 112.716 | 110.314 | 110.215 | 110.314 | 110.215 |
| 原装 `omxmpeg4videodec` | 113.136 | 113.013 | 113.608 | 113.136 | 113.013 |

按两侧最慢轮，VA 低 2.798 fps（2.48%）。每轮交付 300/300 帧，VA 自然 EOF、零解码错误，
OMX 自然 EOS、零丢帧，客户端退出码均为 0。六轮各自 VE0／VE2 IRQ 增量均为 `+300/+0`。
逐轮命令、墙钟和 IRQ 见 `.qa/mpeg4-asp-single-omx/hil-31/timed.jsonl`，汇总见同目录 `comparison.json`。

#### MPEG-4 ASP 单输入线程 VA 与原装 OMX 的分段计时

复用上述六轮原命令、片源、iova2 包和交错顺序，按同一单调时钟记录每个进程。以包含
`WAIT_VE_DE` 的 `VideoEngineDecode` 为一帧的硬解调用，启动段截止到首次调用入口，
退出段从末次调用返回开始。两侧各自最慢的诊断轮为 VA 第 1 轮和 OMX 第 3 轮。

| 300 帧，单位 ms | VA 单输入线程 | 原装 OMX | VA − OMX |
| --- | ---: | ---: | ---: |
| 进程启动至首帧硬解入口 | 228.545 | 277.830 | −49.285 |
| 300 次 VE 等待 | 2,103.951 | 2,087.161 | +16.789 |
| 300 次硬解调用内其余时间 | 57.092 | 28.109 | +28.983 |
| 299 段帧间硬解调用间隙 | 383.319 | 153.126 | +230.193 |
| 末帧硬解返回至进程退出 | 17.050 | 165.731 | −148.681 |
| **进程墙钟** | **2,789.957** | **2,711.957** | **+78.000** |

三对诊断轮的帧间硬解调用间隙差分别为 +233.463、+42.984、+226.348 ms，进程墙钟差为
+83.309、−146.689、+33.989 ms。VA 最慢诊断轮的 383.319 ms 中，236.104 ms 位于相邻
`vaEndPicture` 之间，138.612 ms 位于下一次 End 入口到硬解入口，8.603 ms 位于上帧
硬解返回到 End 返回。按两端共同的 SDK 入队前 `FlushSbmData` 标记计，从上次返回至
下次入口的累计时间扣除与 VE 等待的重叠后，最慢诊断轮为 VA 408.011、OMX 106.192 ms。
此为同一段墙钟的另一种划分。原无探针最慢轮差 67.398 ms（2.798 fps），仅记录了进程墙钟。
六个诊断进程各交付 300 帧并自然结束，VE0／VE2 IRQ 各 `+300/+0`，探针零丢样。逐轮
分账见 `.qa/mpeg4-asp-single-omx-phases/hil-phases/account.json`。

#### MPEG-4 ASP 相邻 End 之间的 VA 提交步骤

原诊断最慢轮累计 236.104 ms 的 299 段间隙只有 `vaEndPicture` 的入口和返回记录。
同包、同片、同一 FFmpeg 单输入线程命令补采三轮，在 `vaBeginPicture`、`vaRenderPicture`、
`vaCreateBuffer` 和 `vaDestroyBuffer` 的两端也记录单调时间戳。每轮均有 300 次 Begin、
600 次 Render、300 次 End 和 900 对缓冲创建与销毁。

| 每轮 299 段间隙，单位 ms | 第 1 轮 | 第 2 轮 | 第 3 轮（进程最慢） |
| --- | ---: | ---: | ---: |
| 上一 End 返回至下一 End 入口 | 124.476 | 187.149 | 243.708 |
| 其中，上帧 slice data 销毁返回至下帧 picture 参数创建入口 | 92.309 | 140.549 | 183.113 |
| 其中，创建 slice data 缓冲的调用内 | 12.267 | 17.297 | 22.076 |
| 其中，第二次 Render（提交 slice 参数和数据）的调用内 | 9.383 | 14.186 | 18.356 |

占比最大的区段在三轮中均为上帧 `vaDestroyBuffer(VASliceDataBufferType)` 返回至下帧
`vaCreateBuffer(VAPictureParameterBufferType)` 入口，占各轮间隙的 74.16%–75.14%。
本轮计时将这部分定位到两个 VA 调用之间。
第 3 轮从 End 返回至下一 Begin 入口共 215.178 ms；Begin 调用累计 6.538 ms，两次
Render 调用合计 19.347 ms。三轮均交付 300 帧，自然 EOF，VE0／VE2 IRQ 增量各 `+300/+0`，
采样零丢失。逐间隙账本及汇总见 `.qa/mpeg4-asp-va-submit-phases/hil-phases/va-*.gaps.jsonl` 和 `account.json`。

**两个缓冲调用之间的线程执行时间。** 同片同命令再次采集三轮，按已创建的缓冲 ID、
类型、VA context 和调用线程配对上帧 slice data 销毁返回和下帧 picture 参数创建入口。
在两端读取 `CLOCK_THREAD_CPUTIME_ID`，用紧邻每次读取的两个 `CLOCK_MONOTONIC` 时间戳
估计同一窗口的墙钟。各列为 299 个窗口的累计毫秒数。

| 轮次 | 两个 VA 边界间墙钟 | 扣除端点采样后的墙钟估计 | 解码线程 CPU | 调度记录中的离 CPU 时间 |
| --- | ---: | ---: | ---: | ---: |
| 1 | 94.488 | 92.549 | 92.542 | 0 |
| 2 | 149.926 | 146.848 | 146.824 | 0 |
| 3（进程最慢） | 186.162 | 181.954 | 181.937 | 0 |

第 3 轮 CPU 读数对应的累计墙钟范围为 180.668–183.241 ms，取中点后与线程 CPU 相差
0.017 ms。三轮各有 299 对完整的调度切出／切入记录，全部落在 `WAIT_VE_DE` 调用内，
与目标窗口重叠 0 ns。各窗口两端自愿和非自愿切换计数的增量也均为 0。该工况下，
两个 VA 调用之间的时间由解码线程在 CPU 上执行所占。线程 CPU 指标包含该线程在
FFmpeg、所调用的库和内核中的工作。此前的 183.113 ms 只有墙钟记录。
三轮各交付 300 帧、自然 EOF，VE0／VE2 IRQ 各 `+300/+0`，采样零丢失。
见 `.qa/mpeg4-asp-client-cpu/hil-phases/cpu-account.json`、`va-*.cpu-gaps.jsonl` 及原始观察日志。

**帧间 CPU 热点。** 同一原版 FFmpeg 和 ASP 码流下，以 251,003 ns 周期对该解码线程采集
用户态 CPU 调用链。离线按 TID、上下文、缓冲类型及 ID 匹配每轮 299 个窗口，只计入
两个线程 CPU 时钟读取之间的样本。首批三轮共 1,515 个窗内样本，`ff_mpeg4_frame_end`
占 1,187 个（78.35%）。省略帧指针使该函数的调用链只显示线程入口和叶函数，另三轮
补采现场 X30 并用匹配 ELF 的调用指令核实直接调用路径。

| 路径（X30 补采） | 窗内样本／1,347 | 占比 |
| --- | ---: | ---: |
| `ff_h263_decode_frame` → `ff_mpeg4_frame_end` | 1,057 | 78.47% |
| `ff_refstruct_pool_get` → `memset` → `__memset_zva64` | 80 | 5.94% |

`libavcodec.so.61.19.101` 的板端 SHA 和 Build ID `743d422a0cda32b9fa1fd1fc25e9928a2cbdcfec`
与符号文件对应。第一条路径的 1,057 个 LR 均回指 `ff_h263_decode_frame` 的 `bl` 调用点
`0x3d5b38`。其中 1,055 个采样 PC 落在 `ff_mpeg4_frame_end` 的逐字节扫描循环内，
对应 FFmpeg 的 `divx_packed` 分支查找 MPEG-4 VOP 起始码 `00 00 01 b6`。第二条路径中，
`ff_refstruct_pool_get` 的 `0x70fd70` 调用 `memset@plt`，采样 PC 位于 libc 的实现函数。
计数按样本 IP 的叶函数归属。perf 记录过采样限流，比例用于热点排序。两批六轮均
交付 300/300 帧、自然 EOF，每轮 VE0／VE2 IRQ `+300/+0`，无 ring 丢样。逐样本
时间戳、AU 与符号栈、各轮函数和路径分布在 `.qa/mpeg4-asp-window-stacks/{hil-phases,hil-lr}/`
的 `va-*.window-stacks.jsonl` 和 `stack-account.json`。

**逐包回放 packed VOP 扫描。** 对上述同 SHA 的 `xvid-generic-asp.avi`，逐包用
`ffprobe` 返回的偏移、长度和 SHA-256 核对 AVI 文件中的原始字节。流的 60 B extradata
与首包 VOP 前缀相同。按 1 起算，第 1、61、121、181、241 包均在包内偏移 31 的
user data 中带有 `DivX503b1393p`，偏移 48 的下一条为 `XviD0069`。FFmpeg 7.1.5 在解析
DivX 标签的 `p` 时设置 `divx_packed=1`，随后 59 个 P 包沿用该状态。

| 包类型 | 包数 | 已编码 VOP 数／包 | VOP 起始码包内偏移 | 帧末扫描起点（包内字节） | 含第二个 VOP 的包数 |
| --- | ---: | ---: | ---: | ---: | ---: |
| I | 5 | 1 | 60 | 66 | 0 |
| P | 295 | 1 | 0 | 7 | 0 |

独立解析 VOL/VOP 头后，300 个包的图像类型、量化值、头后剩余字节数和首宏块位偏移，
均与单输入线程 VA trace 中的对应记录相符。按匹配的 `ff_mpeg4_frame_end` 循环边界，
300/300 包都进入扫描并走到包尾，合计检查 **59,870,950 个候选字节位置**，触发缓存重排
0 次。上述 299 个帧间窗口覆盖前 299 包的 59,672,405 个候选位置。末包另外检查 198,545 个。
对这份已核实每包一个 VOP 的固定输入，这些查找均可省去。推广到其他流需要独立保证
每包至多一个 VOP。复算命令为 `python3 -B .qa/mpeg4-asp-packed-scan/check.py`，
逐包记录见同目录 `packets.jsonl`。

**原片与 packed 标志校正片。** 在原 AVI 的 5 个 I 包中将 `DivX503b1393p` 的末字节
改为 `n`，首包同时提供解码器的 60 字节 extradata。两文件都是 59,890,658 字节，对照的
SHA-256 为 `582322e19590f51e6e09e84015b5f2977da9b936a919da2431347f53064c8e0e`。
300 个 VOP 的完整字节、包偏移、长度、flags 和时序逐包相同。两片均无原始包 PTS，
DTS 为 0–299，时基为 1/60。两片时长均为 5 秒，视频包净荷平均为 95.799272 Mbps，
1 秒滑窗峰值为 97.824928 Mbps。FFmpeg 7.1.5 严格软解得到的 300 对显示帧逐帧 SHA-256 一致。
复现脚本与逐包记录见 `.qa/mpeg4-asp-packed-ab/fixture/`。

163 板用 `0.1.0-16~asp-iova2` 和原版 `/usr/bin/ffmpeg` 7.1.5 单输入线程做 A/B。
两片分别以只读直映取得 1920×1080 NV12，各自 300/300 帧可见像素与原片 OMX 参考逐帧匹配。
两组 framehash 的输出 PTS 均为 1–300（时基 1/60）。同一 boot、SDDM 持续运行，
按原／对、对／原、原／对的顺序计时，每轮按交付帧数除以进程墙钟计算。

| `wrapped_avframe -f null` 吞吐（fps） | 第 1 对 | 第 2 对 | 第 3 对 | 中位 | 最慢 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 原片 `p` | 117.065 | 110.009 | 110.637 | 110.637 | **110.009** |
| 校正片 `n` | 116.981 | 116.978 | 117.510 | 116.981 | **116.978** |

最慢轮吞吐增加 6.969 fps（6.34%），300 帧墙钟缩短 162.473 ms。逐对比较，校正片第 1 对
多用 1.847 ms，第 2、3 对分别少用 162.473 和 158.599 ms。六个计时进程均在 VAAPI 上交付
300 帧并自然 EOF，解码错误为 0，每轮 VE0／VE2 IRQ `+300/+0`，IOVA GET/FREE 均为 4/4。
本次测量反映校正输入标志后整个 FFmpeg 进程的变化。原片与原装 OMX 的同源对照仍见
`.qa/mpeg4-asp-single-omx/hil-31/`。本批原始计时与逐帧结果见 `.qa/mpeg4-asp-packed-ab/hil-ab/`。

#### ASP 校正片的 VA 与原装 OMX 同批对照

163 板在同一 boot（`09db2b8c-1f89-4142-af2a-ba0eb32f244d`）用上述校正片分别运行
原版 FFmpeg 7.1.5 单输入线程 VA 和 `omxmpeg4videodec`。原装 OMX 输出单个 DMA-BUF
中的 1920×1088 YV12，Y/V/U 步长分别为 1920/960/960。按实际 crop 取左上角
1920×1080，将可见色度按 UV 交错计算摘要，与本批 VA 只读直映 NV12 按显示顺序比较，
300/300 帧 SHA-256 相同。原 AVI 包 PTS 全缺。OMX 第 58 张输出的 PTS 重复，
300 张输出图像的摘要各不相同。

像素核验通过后，按 VA/OMX、OMX/VA、VA/OMX 交错运行。计时从创建客户端进程前到进程
退出后，每轮按实际交付帧数除以该墙钟计算。六轮均交付 300 帧，达到自然 EOF/EOS，
每轮 VE0/VE2 IRQ 增量均为 `+300/+0`。

| 无读回客户端（fps） | 第 1 对 | 第 2 对 | 第 3 对 | 中位 | 最慢 |
| --- | ---: | ---: | ---: | ---: | ---: |
| VA，`wrapped_avframe -f null` | 116.694 | 121.443 | 122.552 | 121.443 | **116.694** |
| 原装 OMX，`fakesink sync=false` | 113.316 | 112.739 | 112.691 | 112.739 | **112.691** |

按各自最慢轮，VA 比 OMX 高 **4.003 fps（3.55%）**，300 帧的进程墙钟分别为
2.570829 s 和 2.662151 s，相差 91.322 ms。本批逐帧记录、原始进程墙钟与清退记录见
`.qa/mpeg4-asp-unpacked-omx/hil-31/`。

#### HEVC Main 8-bit UHD60 同源对照

同源样片为 `candidate1.mp4`，SHA-256 `4d1d5870e8f42d49ab936812c2c79c78e0df23a2887cfa76d513b205057a828a`，
实际为 Main 8-bit、High tier L5.2、单片 I/P。两秒共 120 帧（2 I、118 P），PTS 与 DTS 均为 `i/60`。
视频包净荷平均 95.634288 Mbps，1 秒滑窗峰值 99.145784 Mbps。

163 板使用普通 `libva-cedarc 0.1.0-16` arm64 主包、原版 FFmpeg 7.1.5 和原装
`omxhevcvideodec`。两路同一 boot、同版 CedarC，各交付 120/120 帧并自然结束。
VA 导出单对象线性 PRIME2 NV12，Y/UV 步长均为 3840 B，UV 偏移为 8,355,840 B。
OMX 输出线性 YV12，存储为 3840×2176。按两路实际布局读取 3840×2160 可见区，
逐源 PTS 比较 NV12 顺序的 SHA-256，120/120 帧一致。

首次无读回 VA 轮使用 `-threads:v 1`，交付 60 帧后 `vaEndPicture` 返回 23。
FFmpeg 退出 251，VE0/VE2 IRQ 为 `+60/+0`，批次据此停止计时。功能和失败回包见
`.qa/hevc-main8-stock-omx-pair/hil-31/`。

复测采用 FFmpeg 默认输入线程，并在 `-i` 前加 `-extra_hw_frames 1`。两路重新通过
120/120 帧可见像素和源 PTS 核验后，按 VA/OMX、OMX/VA、VA/OMX 交错计时。
VA 用 `wrapped_avframe -f null`，OMX 用 `fakesink sync=false`，吞吐按交付帧数除以
客户端进程启动至退出的墙钟计算。六轮各交付 120 帧并自然结束，每轮 VE0/VE2 IRQ
为 `+120/+0`，板端清退完成。

| 无读回吞吐（fps） | 第 1 对 | 第 2 对 | 第 3 对 | 中位 | 最慢 |
| --- | ---: | ---: | ---: | ---: | ---: |
| VA | 49.811 | 50.087 | 49.833 | 49.833 | **49.811** |
| 原装 OMX | 36.633 | 36.145 | 36.679 | 36.633 | **36.145** |

按各自最慢轮，VA 比 OMX 高 13.666 fps（37.81%）。两路最慢轮均低于 60 fps。
VA 最慢轮耗时 2.409092 秒，超出 120 帧的两秒预算 409.092 ms。
逐帧核验、进程记录和清退回包见 `.qa/hevc-main8-stock-omx-pair/hil-pool1/`。

##### 单输入线程增加 `-extra_hw_frames 1`

沿用同片和普通 `0.1.0-16`。保留 `-threads:v 1`，按各自基线命令在 `-i` 前增加
`-extra_hw_frames 1`。像素轮在 3840×2160 可见区匹配原装 OMX 的 **120/120 帧**，
原始 PTS 一致，FFmpeg 自然 EOF、退出 0。普通无读回与审计轮均在第二个 IDR
（AU61，PTS 1 秒）返回 `VA_STATUS_ERROR_DECODING_ERROR (23)`，交付 60/120 帧，
FFmpeg 退出 251，VE0/VE2 IRQ `+60/+0`。

独立审计补采了普通包 `map_target` 中的 `fstat`。AU61 请求 `VASurfaceID=14`，
驱动查询的 fd 45 与 AU59 的 FBM fd 44 指向同一 DMA-BUF（`dev=9, ino=38139`，
12,533,760 B）。AU59 在其 End 内已完成显示侧归还。AU61 在绑定新 FBM 图和调用
`VideoEngineDecode` 之前就返回 23。进程清退期间，SDK 才以 `valid=0` 归还 AU59 的
同一 FBM 图。原始审计的第 904、910、927–931 行及离线对账见
`.qa/hevc-main8-one-extra/hil-target/{observe.jsonl,second-idr.json}`。
像素与普通无读回的回包见 `.qa/hevc-main8-one-extra/hil-one-extra/`。两批均已清退。

##### 第二个 IDR 的同 AU 绑定验证

隔离包 `0.1.0-16~main8-idr1` 保留 `-threads:v 1 -extra_hw_frames 1`。原版 FFmpeg
的独立像素轮交付 120/120 帧 3840×2160 NV12，逐帧匹配源 PTS 和原装 OMX 的可见像素，
自然 EOF。无读回审计轮交付 120/120 帧并自然 EOF。两轮 VE0／VE2 IRQ 均为 `+120/+0`。

审计确认 AU59 和 AU61 使用 surface 14 上的同一 DMA-BUF（`dev=9, ino=38637`）。
AU59 在自身 End 内归还显示侧。AU61 的 `VideoEngineDecode(eos=0)` 内，CedarC 归还
AU59，随后同一个 FBM 将该 DMA-BUF 绑定到 AU61。该次引擎调用返回
`KEYFRAME_DECODED`，AU61 的 `vaEndPicture` 返回 0。见
`.qa/hevc-main8-idr-defer/hil-idr1/handoff.json`。

同批 GStreamer 以 `qtdemux → h265parse → 解码元素 → fpsdisplaysink/filesink` 对照，
`vah265dec` 完成 120 次 `vaEndPicture`，原装 OMX 同样交付 120 帧。VA 的 `vaDeriveImage`
拒绝 Main8，导致 `filesink` 读取 0 B。原装 OMX 的 `filesink` 写入 1,504,051,200 B。
本批止于功能验证。诊断见同目录 `gst-va-pixels.pipeline.json` 和 `board.log`。

##### GStreamer Main8 同管线的像素与吞吐

隔离包 `0.1.0-16~main8-idr2` 为已完成的 Main8 表面开放 `vaDeriveImage` 和
`vaMapBuffer2(READ)`。VAImage 映射原线性 NV12 DMA-BUF，报告可见 3840×2160、
pitch 3840 B 和 UV 偏移 8,355,840 B。GstVA 的功能轮调用 `vaGetImage` 成功次数为 0。
原版 FFmpeg 复验同片 120/120 帧的可见像素、源 PTS 和自然 EOF。审计再次确认 AU59
双侧归还后，AU61 在同一次引擎调用内绑定同一 DMA-BUF（`dev=9, ino=38914`），End 返回 0。

GStreamer 1.26.2 两路共用 `filesrc → qtdemux → h265parse → capsfilter → 解码元素 →
fpsdisplaysink → filesink location=/dev/null`，关闭播放节拍。解码元素分别为 `vah265dec`
和 `omxhevcvideodec`，输出分别为原生 NV12 和 YV12。功能轮按实际步长和裁剪核对
120/120 帧可见像素及源 PTS。两路每轮交付 120 帧，`filesink` 均写入 1,504,051,200 B，
自然 EOS、零丢帧，VE0／VE2 IRQ 增量为 `+120/+0`。

三对按 VA／OMX、OMX／VA、VA／OMX 交错执行，全程 fps 为交付帧数除以客户端进程墙钟。

| GStreamer 解码元素 | 第 1 对 | 第 2 对 | 第 3 对 | 中位 | 最慢 | 末次 `avgfps @帧数` |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| `vah265dec` | 50.890 | 48.728 | 51.925 | 50.890 | **48.728** | 63.252 @96／59.401 @120／63.523 @96 |
| `omxhevcvideodec` | 36.344 | 36.419 | 36.298 | 36.344 | **36.298** | 71.479 @109／71.819 @109／71.241 @109 |

按最慢轮，VA 吞吐高 34.24%，两路全程吞吐均低于 60 fps。板端已清退。
逐帧、移交和计时证据见 `.qa/hevc-main8-idr-defer/hil-idr2/` 的 `pixel-comparison.json`、
`handoff.json`、`timing-summary.json` 和 `board.log`。

##### Main8 GStreamer 最慢轮工况的分段计时

沿用 `0.1.0-16~main8-idr2`、同片和 `va-2` 的 GStreamer `--timed` 命令，
仅给子进程加载审计器。补采与原轮同一 boot，SDDM 两批均处于运行状态、PID 不同。
补采轮交付 120/120 帧，`filesink` 写入 1,504,051,200 B，自然 EOS、退出 0，
VE0／VE2 IRQ `+120/+0`。审计保留 1,461 条事件，丢失 0，板端已清退。

原最慢轮墙钟为 2,462.659 ms，超两秒预算 462.659 ms。补采轮实测 2,449.153 ms，
超预算 449.153 ms。按 `CLOCK_MONOTONIC` 核对为以下互斥区间。

| 区间 | 累计墙钟（ms） |
| --- | ---: |
| 进程启动至首个 `vaBeginPicture` 入口 | 243.128 |
| 120 个 `vaBeginPicture` 入口至同 AU 的 `vaEndPicture` 返回 | 1,842.116 |
| 120 次 `vaSyncSurface` 至销毁该帧的派生 `VAImage` | 126.713 |
| 上述调用之间的其余时间 | 65.517 |
| 最后一帧派生图像销毁至进程退出 | 171.680 |

逐 AU 匹配解码 surface、派生图像 ID 和读回缓冲 ID。解码和读回区间重叠 0 ns。
首个 Begin 至末帧读回结束耗时 2,034.345 ms，前后的启动与收尾合计 414.808 ms。
首个 `vaInitialize` 在进程启动后 206.818 ms 进入。收尾中 38 次 IOVA FREE
耗时 18.005 ms，审计器写普通事件耗时 2.174 ms。

120 次 `vaEndPicture` 合计 1,828.063 ms，包含 120 次 `WAIT_VE_DE` 的
1,472.732 ms 和 126 次 `NO_BITSTREAM` 后实际执行的 2 ms 重试休眠 259.516 ms。
读回区间中，`vaMapBuffer2(READ)` 累计 76.215 ms，`vaUnmapBuffer` 累计 47.919 ms。
原始事件、逐 AU 明细和分段汇总见 `.qa/hevc-main8-gst-phases/hil-phases/` 的
`observe.jsonl`、`au-phases.jsonl`、`phase-summary.json` 和 `board.log`。

##### Main8 的 GStreamer 启动和退出阶段

在同一 boot 复用同片、同包和 `va-2` 的管线，在客户端内增加 `CLOCK_MONOTONIC` 时间点，
保留原 VA 审计器。同步总线回调记录管线状态和 EOS，原队列照常接收消息。本轮交付 120/120 帧，
写入 1,504,051,200 B，自然 EOS 并进入 NULL，VE0／VE2 IRQ `+120/+0`，已清退。
进程墙钟 2,314.928 ms，启动和收尾合计 357.474 ms。上一补采轮该合计为 414.808 ms，
两批 SDDM 均在运行，PID 不同。

| 事件（相对进程启动，ms） | 入口或发出 | 返回或收到 |
| --- | ---: | ---: |
| `Gst.init` | 177.367 | 193.923 |
| 创建管线 | 194.490 | 220.561 |
| `set_state(PLAYING)` | 224.256 | 227.232（`ASYNC`） |
| 管线发出 PLAYING 状态消息 | 317.467 | — |
| 管线发出 EOS 至主线程收到 EOS | 2,199.994 | 2,200.149 |
| `set_state(NULL)` | 2,208.021 | 2,247.367 |
| `get_state` 确认 NULL | — | 2,247.525 |

启动至首个 `vaBeginPicture` 为 242.384 ms，其中 GI 导入 91.981 ms。
`Gst.init` 和管线创建分别耗时 16.556 和 26.072 ms。首个 `vaEndPicture` 在
314.715 ms 返回，随后收到 PLAYING 状态消息。

末帧读回至退出为 115.090 ms。末帧读回结束至主线程收到 EOS 为 0.312 ms，
EOS 至调用 NULL 为 7.873 ms。`set_state(NULL)` 耗时 39.346 ms，包含
38 次 IOVA FREE 的 13.167 ms。`get_state` 耗时 0.152 ms。脚本退出前的最后一次
打点至进程退出为 66.646 ms，包含审计日志输出的 2.356 ms。
启动优先分解进程初始化与 GI 导入，收尾优先检查 NULL 确认后的进程退出阶段。
时间点与逐段复算见 `.qa/hevc-main8-gst-lifecycle/hil-lifecycle/` 的
`gst-lifecycle.json` 和 `lifecycle-summary.json`。

##### Main8 的 GStreamer C 与 Python 客户端对照

同一 boot 和 SDDM 进程内，两种客户端都用 `0.1.0-16~main8-idr2`、`candidate1.mp4` 和
GStreamer 1.26.2。两路共用 `filesrc → qtdemux → h265parse → capsfilter → vah265dec →
fpsdisplaysink → filesink location=/dev/null sync=false` 和 VideoMeta 分配请求。
实载 GstVA、驱动、anchor 和 CedarC 库的 SHA 一致。两路各验证 120/120 帧可见 NV12 的逐帧
SHA-256、原 PTS 及单块 VAMemory 的实际布局，均匹配此前的 Main8 功能基准。
十轮各交付 120 帧、写入 1,504,051,200 B、零丢帧，自然 EOS 后确认 NULL，
VE0／VE2 IRQ 每轮 `+120/+0`，板端已清退。

六轮计时按 Python／C、C／Python、Python／C 交错执行。全程 fps 以交付帧数除以
启动至退出的进程墙钟。逐帧哈希和 VA 审计均在独立轮采集。

| 客户端 | 第 1 对 | 第 2 对 | 第 3 对 | 中位 | 最慢 | 末次 `avgfps @帧数` |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| Python | 49.377 | 51.611 | 51.078 | 51.078 | **49.377** | 60.086 @92／63.175 @96／63.346 @96 |
| C | 56.977 | 52.951 | 56.643 | 56.643 | **52.951** | 63.101 @96／57.637 @117／63.210 @96 |

C 客户端的三对墙钟分别缩短 324.154／58.850／230.788 ms，最慢轮吞吐提高 7.24%。
C 最慢轮用时 2,266.241 ms，距 60 fps 的两秒预算还差 266.241 ms。

同一 VA 审计器另采一对 `--timed`，各保留 1,461 条事件，丢样 0。

| `CLOCK_MONOTONIC` 区间（ms） | Python | C |
| --- | ---: | ---: |
| 进程启动至首个 `vaBeginPicture` 入口 | 239.954 | 73.770 |
| 首个 `vaBeginPicture` 至最后一帧派生 `VAImage` 销毁 | 1,960.062 | 2,117.188 |
| 最后一帧派生 `VAImage` 销毁至进程退出 | 118.788 | 35.327 |
| 全程 | 2,318.804 | 2,226.286 |

这对审计轮的启动和收尾合计从 358.742 ms 降至 109.098 ms，缩短 249.644 ms。
同对审计中，C 轮从首个提交至末帧读回比 Python 轮长 157.126 ms，整轮短 92.518 ms。
逐帧验收、逐轮墙钟、审计原文和复算汇总保存在 `.qa/hevc-main8-gst-entry/hil-gst-entry/`，
对应 `pixel-comparison.json`、`timing-summary.json`、`*-audit.observe.jsonl`、`comparison.json`
和 `board.log`。

这对审计逐 AU 核对了 120 组 Begin／End 和同 surface 的 Sync／Derive／Map／Unmap／Destroy。
每个 AU 的提交区间和读回区间串行，重叠 0 ns。两路的引擎返回顺序逐 AU 一致。首 AU
各有 7 次 `NO_BITSTREAM` 及其后实际执行的 2 ms 休眠，其余 119 个 AU 各有 1 次。
每个 AU 在完成图像的引擎调用内各有 1 次 `WAIT_VE_DE`，返回值均为 1。

| 累计区间（ms） | Python | C | C − Python |
| --- | ---: | ---: | ---: |
| `vaBeginPicture` 入口至 `vaEndPicture` 入口 | 13.015 | 15.642 | +2.627 |
| `WAIT_VE_DE` | 1,465.471 | 1,476.112 | +10.641 |
| 引擎调用内除 VE 等待外的时间 | 53.018 | 61.157 | +8.139 |
| `NO_BITSTREAM` 后的实际休眠 | 259.359 | 260.052 | +0.694 |
| `vaEndPicture` 内引擎调用和休眠之外的时间 | 29.099 | 51.514 | +22.415 |
| `vaMapBuffer2(READ)` | 53.778 | 104.830 | +51.052 |
| `vaUnmapBuffer` | 34.165 | 65.526 | +31.362 |
| 读回其余时间（含 Map 返回至 Unmap 入口） | 1.938 | 3.282 | +1.344 |
| End 返回至 Sync 入口、Destroy 返回至下一 Begin 入口 | 50.219 | 79.071 | +28.852 |
| 首 Begin 入口至末次 Destroy 返回 | 1,960.062 | 2,117.188 | **+157.126** |

Map 和 Unmap 合计多 82.414 ms，占这对审计中段差值的 52.5%。C 轮从 AU34 起持续进入较慢区间，
Map／Unmap 中位耗时由 AU1–33 的 0.444／0.286 ms 升至 AU34–120 的 1.033／0.640 ms；
Python 在 AU34–120 的中位值为 0.448／0.284 ms。调用间隙增加的 28.852 ms 中，
26.631 ms 位于 Destroy 返回至下一 Begin 入口。

较早的 Python `va-2` 审计在同 boot、同片、同包、同审计器下也出现了同型变化。
AU1–70、AU71–108、AU109–120 的 Map／Unmap 中位耗时依次为 0.447／0.285、
1.037／0.640、0.446／0.285 ms，VE 等待中位耗时依次为 12.262、12.226、12.150 ms。
旧 Python 轮的 Derive 耗时也在 AU71–108 成段升高，AU109 恢复。证据见
`.qa/hevc-main8-gst-phases/hil-phases/au-phases.jsonl`。

157.126 ms 是这对审计在各自运行状态下的中段观测差，客户端入口的独立贡献待测。
探针记录 WAIT ioctl 和 VA API 的入口、返回墙钟，具体 CPU 核、频率、调度及
DMA-BUF CPU 同步与映射系统调用各自的耗时待分辨。离线复算入口为
`.qa/hevc-main8-gst-entry/account.py`，逐 AU 时间、差值和原始事件行号见回包目录
`audit-au-comparison.jsonl`。

##### Main8 固定 CPU 6 的三对审计

沿用同片、`0.1.0-16~main8-idr2`、同一 GStreamer 管线和两种客户端的
120/120 帧功能资格。Python 和 C 按 Python／C、C／Python、Python／C 交错采集。
六轮的客户端主线程、VA 提交和读回线程实测掩码均为 `[6]`。每轮交付 120 帧，
`filesink` 写入 1,504,051,200 B，自然 EOS 后确认 NULL，审计零丢样，
VE0／VE2 IRQ 增量为 `+120/+0`。全批同 boot、同 SDDM PID，板端已清退。

采样线程固定在 CPU 0，约每 10 ms 记录一次 `policy6/scaling_cur_freq`。
`policy6` 对应 CPU 6、7，governor 为 `performance`。1,175 个样本均为
2,002,000 kHz，覆盖每轮首个 Begin 至末次 Destroy，最长采样间隔 10.319 ms。
板上普通用户读取 `cpuinfo_cur_freq` 返回权限错误，本批频率证据为 `scaling_cur_freq`。

| 审计轮（执行顺序） | 进程墙钟（ms） | Map／Unmap 中位（ms） | 重试休眠次数 |
| --- | ---: | ---: | ---: |
| Python 1 | 2,114.976 | 0.451／0.288 | 45 |
| C 1 | 1,889.039 | 0.451／0.284 | 25 |
| C 2 | 1,788.277 | 0.452／0.284 | 1 |
| Python 2 | 2,052.295 | 0.451／0.285 | 3 |
| Python 3 | 2,079.742 | 0.451／0.285 | 13 |
| C 3 | 1,972.894 | 0.450／0.285 | 95 |

取既有两档之间的 0.750 ms（Map）和 0.470 ms（Unmap）为逐 AU 判别点。
720 个 AU 中，只有 C 第 1 轮的 AU1 同时达到两点，实测 0.771／0.485 ms。
六轮均未复现此前 C 的 AU34–120 或旧 Python 的 AU71–108 连续慢段。
三对 Map 加 Unmap 的累计差（C − Python）为 +1.365／+0.043／+0.042 ms。
各轮均有 120 次 VE 等待。第三对 C 的首提交至末帧读回多 146.451 ms，
其中 `NO_BITSTREAM` 后的实际休眠多 171.498 ms。

离线入口为 `.qa/hevc-main8-gst-entry/account-affinity.py`。原始审计、频率时间戳、
逐 AU 账本和汇总见 `.qa/hevc-main8-gst-entry/hil-gst-affinity/` 的
`*-audit-*.observe.jsonl`、`*.cpufreq.json`、`affinity-au-phases.jsonl`、
`affinity-summary.json` 和 `board.log`。

##### Main8 固定 CPU 6 的 VA 与原装 OMX 功能对照

用同一个 ARM64 C 客户端、同片和 `0.1.0-16~main8-idr2`，在同一 GStreamer 管线
只替换 `vah265dec` 与 `omxhevcvideodec`。保持 VideoMeta 请求和
`fpsdisplaysink → filesink location=/dev/null sync=false`，两路实测子进程掩码均为 `[6]`。
VA 功能轮通过 120/120 帧可见 NV12 像素 SHA、源 PTS、自然 EOS 及 NULL，
`filesink` 写入 1,504,051,200 B，VE0／VE2 IRQ 增量 `+120/+0`。原装 OMX 已协商
YV12 DMA-BUF 和两次 VideoMeta 请求，输出端口重配失败后退出 75，交付 0 帧，
IRQ `+0/+0`。功能门禁阻断三对计时。

同 boot 补采的端口日志使用相同原装 OMX 库、配置及 `GST_DEBUG=2,omx*:5`。
C 和 Python 两个入口各固定 CPU 6，均完成端口 1 的 10 个 12,533,760 B 缓冲分配，
等待端口使能约 2 秒后返回 `Timeout (0x80001011)`，各交付 0 帧。
同一 C 客户端继承默认 CPU 0–7 掩码的诊断轮收到 `EnablePort command complete`，
通过 120/120 帧可见 YV12 像素与源 PTS、自然 EOS 及 NULL，IRQ `+120/+0`。
首批及诊断均确认板端清退。

实测报告见 `.qa/hevc-main8-gst-entry/hil-va-omx-cpu6/` 与
`.qa/hevc-main8-gst-entry/hil-omx-cpu6-diagnose/` 的 `board.log`、逐轮 `*.pipeline.json`，
以及后者各轮的 `*.stderr.log` 和 `*.diagnostic.json`。

##### 原装 OMX 单核端口使能与缓冲表重建的时序

同一 C 客户端、原片及实载 OMX 库补采 `SendCommand`、命令队列、缓冲分配、
组件回调和控制线程的 perf 切换事件，以 `CLOCK_MONOTONIC` 归集。CPU 6 再次交付
0 帧、退出 75、VE0／VE2 IRQ `+0/+0`。默认 CPU 0–7 通过 120/120 帧可见像素、
源 PTS 和自然 EOS，退出 0、IRQ `+120/+0`。两轮均确认 NULL 及清退。

| 事件（相对 `PortEnable(1)` 调用入口，ms） | CPU 6 | 默认 CPU 0–7 |
| --- | ---: | ---: |
| 前一条 `PortDisable(1)` 完成回调返回 | +4.125 | −1.398 |
| `PortEnable(1)` 命令入队后，组件控制线程取队返回 | +4.159 | +0.027 |
| 第一次新缓冲分配返回 | +2.846 | +7.263 |
| 第十次新缓冲分配返回 | +29.649 | +56.388 |
| `PortEnable(1)` 完成回调入口 | 无 | +60.365 |
| GStreamer 等待使能的耗时 | 2,000.035，超时 | 3.893，收到应答 |

CPU 6 上，控制线程在前一条 `PortDisable(1)` 完成回调内被抢占 **4.664 ms**。
GStreamer 在该抢占区间提交 `PortEnable(1)` 并完成第一张新缓冲的分配。
后续 2 秒等待期间，控制线程切入 199 次。两轮的控制线程调度记录均覆盖相关窗口，
丢失、覆盖和格式错误计数为 0。

同 SHA 的 `libOmxVdec.so` 中，控制线程在 `controlStopPort` 发完完成回调并返回后，
才调用 `AwOmxVdecPortUpdateDefinitioin` 重建输出头表、清零 `nAllocSize`，再处理
已入队的 `PortEnable`。CPU 6 的第一张新缓冲因此在清零前完成登记，重建后的登记数
最多为 9，达不到 `nBufferCountActual=10`。`controlRestartPort` 每 10 ms 检查
`bPopulated`。GStreamer 先返回 `0x80001011`，组件在取队约 5.037 秒后回调
`0x80001014`（分配期间端口无响应）。默认亲和性轮在第一次分配前完成旧端口重建，
最后一次分配返回 3.977 ms 后收到启用完成回调。

逐事件行号、调度范围和复算见 `.qa/hevc-main8-omx-port/hil-port-r2/` 的
`port1-timeline.json`、`omx-*.port.jsonl`、`omx-*.sched.jsonl` 和 `board.log`。
离线入口为 `.qa/hevc-main8-omx-port/account.py`。

##### Main8 默认 CPU 掩码下的 VA 与原装 OMX 吞吐

同一 ARM64 C 客户端、`candidate1.mp4` 和 `0.1.0-16~main8-idr2`，两路均继承并实测
CPU 0–7 掩码。在同一 GStreamer 1.26.2 管线只替换 `vah265dec` 和 `omxhevcvideodec`。
功能轮按实际布局核对 VA 的 NV12 和 OMX 的 YV12，120/120 帧可见像素 SHA-256
匹配同一参考，源 PTS 与自然 EOS 均通过。

计时关闭逐帧探针，保留 VideoMeta 协商和 `fpsdisplaysink → filesink location=/dev/null sync=false`。
三对按 VA／OMX、OMX／VA、VA／OMX 交错执行。八轮各交付 120 帧，`filesink`
写入 1,504,051,200 B，零丢帧，均自然 EOS、确认 NULL、退出 0，VE0／VE2 IRQ
增量各为 `+120/+0`。全批同 boot、同 SDDM PID，板端已清退。

| 解码元素 | 第 1 对 | 第 2 对 | 第 3 对 | 中位 | 最慢 | 末次 `avgfps @帧数` |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| `vah265dec` | 52.746 | 56.570 | 54.336 | 54.336 | **52.746** | 57.167 @116／60.694 @92／58.561 @119 |
| `omxhevcvideodec` | 39.373 | 38.948 | 39.245 | 39.245 | **38.948** | 71.255 @109／71.184 @109／71.249 @109 |

全程 fps 以交付帧数除以进程启动至退出的 `CLOCK_MONOTONIC` 墙钟。按最慢轮，VA
高 35.43%。两路均低于 60 fps，最慢轮分别用时 2,275.041 ms 和 3,081.036 ms，
超两秒预算 275.041 ms 和 1,081.036 ms。

复测入口为 `.qa/hevc-main8-gst-entry/run-va-omx.py --default-affinity --locked`，
由控制机持原 HIL 外锁调用。证据见 `.qa/hevc-main8-gst-entry/hil-va-omx-default/` 的
`pixel-comparison.json`、`timing-summary.json`、逐轮 `*.clock.json` 和 `board.log`。

##### Main8 默认 CPU 掩码下的尾速

同片、同包、同一 GStreamer 管线和 CPU 0–7 掩码补测。两路使用同一 C 客户端，
各通过 120/120 帧可见像素、源 PTS 和自然 EOS。计时轮在第 60、120 张缓冲送入
`filesink` 时各读一次 `CLOCK_MONOTONIC`，两处源 PTS 分别为 983,333,333 ns 和
1,983,333,333 ns。尾速按两次交付间隔计 60 帧，计时窗从第 60 张开始，到第 120 张结束。

| 解码元素 | 第 1 对尾速 | 第 2 对尾速 | 第 3 对尾速 | 尾速中位 | 最慢尾速 | 同批全程最慢 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `vah265dec` | 57.823 | 57.070 | 63.718 | 57.823 | **57.070** | 54.603 |
| `omxhevcvideodec` | 74.110 | 70.295 | 70.058 | 70.295 | **70.058** | 38.942 |

各轮单位为 fps。原装 OMX 按最慢尾速通过 60 fps，VA 最慢尾速比目标低 2.930 fps。
从进程启动到第 60 张交付，VA 三轮为 1,082.438–1,111.749 ms，
OMX 为 2,082.385–2,094.912 ms。此区间包含启动和前 60 张的交付。

六轮保留同一 sink 和 VideoMeta 请求，关闭逐帧像素探针和 VA 审计。
八轮均交付 120 帧、写入 1,504,051,200 B、自然 EOS 后确认 NULL，VE0／VE2 IRQ
各为 `+120/+0`，已清退。复测入口为 `.qa/hevc-main8-gst-entry/run-va-omx.py --tail --locked`，
由控制机持原外锁调用。两处时间戳、逐轮结果和像素验收见
`.qa/hevc-main8-gst-entry/hil-va-omx-tail/`。

##### Main8 共同 CPU 6、7 掩码下的尾速

同片、同包、同一个原生 C 客户端和 GStreamer 1.26.2 管线，两路进程创建时
实测掩码均为 `[6, 7]`。VA 的 NV12 与原装 OMX 的 YV12 各通过 120/120 帧
可见像素 SHA-256、源 PTS 和自然 EOS。通过功能门禁后，按
VA／OMX、OMX／VA、VA／OMX 交错计时。尾速取 `filesink` 第 60 和第 120 张交付的
`CLOCK_MONOTONIC` 间隔，计 60 帧。

| 解码元素 | 第 1 对尾速 | 第 2 对尾速 | 第 3 对尾速 | 中位 | 最慢 | 末次 `avgfps @帧数` |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| `vah265dec` | 71.188 | 66.434 | 63.889 | 66.434 | **63.889** | 66.481 @102／64.191 @98／63.403 @96 |
| `omxhevcvideodec` | 72.461 | 72.143 | 72.363 | 72.363 | **72.143** | 74.328 @112／74.298 @112／74.444 @113 |

两路按最慢尾速均通过 60 fps。最慢尾窗分别为 939.133 ms 和 831.679 ms，
原装 OMX 的最慢尾速比 VA 高 8.255 fps（按未取整值计算）。
八轮均在同一 boot、同一 SDDM 进程下交付 120 帧并确认 NULL。每轮
`filesink` 写入 1,504,051,200 B，VE0／VE2 IRQ `+120/+0`，板端已清退。

复测入口为 `.qa/hevc-main8-gst-entry/run-va-omx.py --cpu-6-7 --locked`，持原外锁调用。
逐轮时间戳、像素验收和板端清退见 `.qa/hevc-main8-gst-entry/hil-va-omx-tail-cpu6-7/`
的 `timing-summary.json`、`pixel-comparison.json`、`*.clock.json` 和 `board.log`。

##### Main8 共同 CPU 掩码下的 VA／OMX 尾窗分账

沿用同片、同包、同一 C 管线和 CPU 6、7 掩码，以正式慢轮 `va-3`、`omx-2`
的命令各补采一次。VA 按同一 SBM 与环内 VCL 范围配对提交和有效发布。
原装 OMX 按源 VCL 指纹、长度和 NAL 类型配对发布，沿同一 FBM 图像的显示链
对齐成功引擎调用和交付。两路各对齐 120 个 AU 和尾窗的 61 个源 PTS。

| 第 60 至第 120 张交付的墙钟（ms） | VA | 原装 OMX | VA − OMX |
| --- | ---: | ---: | ---: |
| `WAIT_VE_DE`，各 60 次 | 732.377 | 748.731 | −16.354 |
| 常规重试实际等待，27／65 次 | 55.574 | 1.512 | +54.061 |
| 其余时间 | 90.707 | 70.662 | +20.044 |
| 尾窗 | 878.657 | 820.905 | **+57.751** |

补采尾速为 68.286／73.090 fps。正式慢轮的尾窗差为 107.454 ms。
按补采尾窗裁剪后，VE 等待和常规重试等待无时间重叠。
VA 的 27 次休眠中，有效发布成功返回后仍在休眠的累计为 55.215 ms。
OMX 的实见常规等待从 `libOmxVdec.so` 中 `__liDecode` 的返回偏移 `0x12f4c`
记录，尾窗 65 次均在同线程一次 `rc=5, eos=0` 后进入 `OmxTimedWaitSem(2 ms)`，
实耗中位 0.208 μs。

在尾段有后继的 59 个 AU 中，OMX 有 57 个在本 AU 进入 VE 等待前已发布下一个，
VA 为 0 个。当前 AU 有效发布返回至进入 VE 等待的中位数为 VA 0.092 ms、
OMX 41.604 ms。

两轮各交付 120 帧、自然 EOS 后确认 NULL、IRQ `+120/+0`，同 boot、同 SDDM PID，
审计零丢样，板端已清退。原始发布、重试等待、VE 和交付记录见
`.qa/hevc-main8-tail-pair/hil-tail-pair/` 的 `observe.log`、`observe.jsonl`、
`tail-pair-au.jsonl`、`tail-pair-summary.json` 和 `board.log`。

`gst-omx` 1.18.3 按 LGPL-2.1 提供插件源码，板上配置通过 `libOmxCore.so` 选择
`OMX.allwinner.video.decoder.hevc`，实际载入 `libOmxVdec.so`。手头 Tina 1.5.5 的
适配源码标注 Allwinner 保留权利，实载组件的对应构建和移植许可待确认。同批 VA／OMX
的 `libvdecoder.so`、`libawh265.so`、`libVE.so`、`libsbm.so` 和 `libfbm.so`
SHA 一致。原装 OMX 可直接服务 GStreamer 应用。若将其作为 VA 后端，还须证实它能绑定
指定表面、产出原生 NV12，并在 `vaEndPicture` 返回前确认当前 AU 完成。

##### Main8 VA 最慢尾速工况的逐 AU 分账

以正式慢轮 `va-2` 的片源、隔离包、C 管线和 CPU 0–7 掩码补采一次。诊断客户端记录
第 60 至第 120 张缓冲送入 `filesink` 时的单调时钟和源 PTS，同时启用 VA 审计。
两轮同 boot，SDDM 均在运行，PID 不同。正式慢轮的尾窗为 1,051.333 ms
（57.070 fps），补采尾窗为 1,055.577 ms（56.841 fps），超 60 fps 对应预算 55.577 ms。

核对 61 个交付点的源 PTS 和同一 AU 的 VA 调用。每个交付点都在该 AU 的
`vaEndPicture` 返回后、`vaSyncSurface` 之前。因此尾窗内包含 AU61–120 的提交解码和
AU60–119 的读回。读回范围由 surface、派生图像和缓冲 ID 核对。

| 尾段区间 | 累计（ms） |
| --- | ---: |
| 60 次 `WAIT_VE_DE` | 734.461 |
| 60 次 `NO_BITSTREAM` 后的实际休眠 | 123.942 |
| 读回（`vaSyncSurface` 至销毁派生图像） | 103.961 |
| 提交和解码的其余调用时间 | 45.471 |
| VA 调用间隙 | 47.743 |

VE 等待占尾窗 69.58%，单 AU 中位为 12.235 ms。每个 AU 各休眠一次，中位为
2.064 ms。同期 `vaMapBuffer2(READ)` 与 `vaUnmapBuffer` 合计 102.013 ms。
在本轮 AU1–22，这两项之和的单帧中位为 0.729 ms。从 AU23 起两项持续落入
此前观测到的慢档，尾窗中位为 1.697 ms。读回中位增加约 0.967 ms，和尾窗
平均每帧超预算的 0.926 ms 同量级。最长交付间隔为 AU61 的 20.853 ms，
60 个间隔均超过 16.667 ms。

补采交付 120 帧、写入 1,504,051,200 B、自然 EOS 后确认 NULL，VE0／VE2 IRQ
`+120/+0`，审计 1,461 条记录、丢样 0，板端已清退。
原始交付时间、读回事件和对账见 `.qa/hevc-main8-gst-tail-phases/hil-tail-phases/`
的 `va-2.pipeline.json`、`observe.jsonl`、`tail-au-phases.jsonl` 和 `tail-phase-summary.json`。

##### Main8 读回慢段的运行核与调用分账

同片、同包和同一 C 管线补采三轮，共用同一 boot 和 SDDM PID。默认 CPU 0–7 的
第一轮 120 次读回均在 CPU 6，第二轮首帧在 CPU 6，其余 119 次在 CPU 7。
两轮的诊断尾速分别为 63.587 和 63.358 fps。将诊断客户端固定到 CPU 5 后，
120 次均进入此前从 AU23 开始出现的读回慢档，尾速 57.169 fps。
板端 CPU 0–5 为 Cortex-A55，CPU 6–7 为 Cortex-A76。两簇的
`scaling_cur_freq` 在各轮前后分别为 1.794 和 2.002 GHz。

逐 AU 按同一 TID 和调用时间对齐 120 组 `mmap64 → READ START → READ END → munmap`，
核对 fd、映射地址、12,533,760 B 长度和返回值。下表为尾窗的 60 次读回（AU60–119）
中的单帧中位耗时。

| 调用 | CPU 6（μs） | CPU 7（μs） | 固定 CPU 5（μs） |
| --- | ---: | ---: | ---: |
| `mmap64` | 190.397 | 186.144 | 508.849 |
| DMA-BUF `READ START` | 273.979 | 262.060 | 525.453 |
| DMA-BUF `READ END` | 237.438 | 232.872 | 470.183 |
| `munmap` | 52.875 | 51.999 | 173.560 |
| `vaMapBuffer2(READ)` | 470.313 | 452.390 | 1,045.344 |
| `vaUnmapBuffer` | 294.021 | 289.454 | 651.993 |

CPU 5 相对 CPU 7 的尾窗 Map 加 Unmap 多 57.267 ms。其中 DMA-BUF 同步多
30.144 ms，`mmap64` 加 `munmap` 多 26.588 ms，其余多 0.535 ms。
perf 切换记录覆盖三个尾窗，共 1,709 条切换、丢样 0。三个尾窗的 Map 和 Unmap
调用内离核时间均为 0 ns。旧轮 AU23 的具体运行核仍缺同轮记录。

三轮各交付 120 帧、自然 EOS 后确认 NULL，VE0／VE2 IRQ 各 `+120/+0`，
均已清退。原始事件、CPU 拓扑和逐 AU 复算见 `.qa/hevc-main8-gst-readback/`
的 `hil-readback/`、`hil-readback-r2/`、`hil-readback-cpu5/`。
离线入口为同目录的 `account.py`，逐 AU 输出为 `readback-au.jsonl`。

##### Main8 同一 VA 线程的 CPU 7→5→7 对照

沿用同片、同包和同一 C 管线，在一轮内给 VA 线程的 `vaBeginPicture` 入口设置亲和性。
实测同一 TID 713658 在 AU1、AU23、AU81 分别切至 CPU 7、5、7。
三次均返回成功，掩码回读和 perf 切换与计划一致。120 个 AU 的提交及读回都在
各自指定的核上运行。

| 单次调用中位（μs） | AU1–22，CPU 7 | AU23–80，CPU 5 | AU81–120，CPU 7 |
| --- | ---: | ---: | ---: |
| `mmap64` | 182.395 | 509.498 | 183.541 |
| DMA-BUF `READ START` | 259.875 | 531.810 | 270.311 |
| DMA-BUF `READ END` | 234.583 | 481.290 | 234.999 |
| `munmap` | 52.416 | 174.729 | 51.771 |
| Map 加 Unmap | 734.205 | 1,713.450 | 753.871 |

Map 加 Unmap 在 AU22→23 从 737.122 μs 增至 1,672.284 μs，
在 AU80→81 从 1,709.242 μs 降至 759.205 μs。四项调用各自的 CPU 7 最大值
都低于 CPU 5 最小值。两段 CPU 7 的 62 个 AU 均在快档，CPU 5 的 58 个
AU 均在慢档。三段的 Map／Unmap 调用内离核时间均为 0 ns。

本轮交付 120 帧、自然 EOS 后确认 NULL，尾窗的 61 个交付点与源 PTS 一致，
VE0／VE2 IRQ `+120/+0`，1,947 条审计事件及 515 条 perf 切换均零丢样，已清退。
复测入口为 `.qa/hevc-main8-gst-readback/run.py --cpu-switch --locked`，持原 HIL 外锁调用。
迁核证据和逐 AU 复算见 `.qa/hevc-main8-gst-readback/hil-readback-switch/` 的
`observe.jsonl`、`omx-sched.jsonl`、`readback-au.jsonl` 和 `readback-summary.json`。

##### Main8 默认掩码下的只读 DMA-BUF 映射复用

隔离包 `0.1.0-16~main8-readmap1` 基于实测 `idr2`，在 VA 进程设置
`LIBVA_CEDARC_HEVC_MAIN8_READ_MAP_REUSE=1`。候选只在旧图已双侧归还、同一 backing
已实际绑定且新 AU 完成后复用只读 VMA。每次 CPU 读仍有独立的 READ START 和 END。

先用板上原版 FFmpeg 经 VA PRIME2／DRM 读回，**120/120 帧**像素及源 PTS 与原装 OMX
匹配，FFmpeg 自然 EOF。原 GStreamer 两路的功能探针各通过 120/120。VA 功能探针
实见每 AU 两次 `vaMapBuffer2(READ)`，共 240 对成功的 DMA-BUF READ START／END。
七个 backing 上有 **111 次跨 AU 复用**，实际 `mmap64` 和对应的 `munmap` 各 129 次。
120 个 AU 均通过 FBM 双侧归还核验，退出时读回 VMA 余量为零。

首批审计将解码器后续复用同一虚址的 `munmap` 计入了已结束的读回 VMA。用原始三份
跟踪按生命周期、backing 和 FBM `pData0` 分离后，重算通过。计时复用该功能门禁，
重新在双锁内核同 boot、包、运行库和配置。功能批和计时批的 SDDM PID 分别为
808898、817421，六轮使用同一个计时批 SDDM 实例。

原 GStreamer C 客户端在默认 CPU 0–7 掩码下，按 VA／OMX、OMX／VA、VA／OMX 执行。
尾速从 `filesink` 第 60 到第 120 张交付的间隔计 60 帧。

| 解码元素 | 第 1 对尾速 | 第 2 对尾速 | 第 3 对尾速 | 中位 | 最慢 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `vah265dec` | 59.630 | 59.157 | 59.111 | 59.157 | **59.111** |
| 原装 `omxhevcvideodec` | 68.730 | 69.658 | 70.839 | 69.658 | **68.730** |

VA 最慢尾窗为 1,015.046 ms，超 60 fps 的一秒预算 **15.046 ms**，同批最慢尾速
差 **9.619 fps**。全程墙钟吞吐的中位／最慢分别为 VA 56.049／55.347 fps、
OMX 39.083／38.688 fps。历史默认掩码基线的最慢尾速为 VA 57.070、OMX 70.058 fps，
使用同 boot 的另一 SDDM 实例。

每轮交付 120 帧、写入 1,504,051,200 B，第 60、120 张交付的 PTS 对齐片源，自然 EOS
后确认 NULL，VE0／VE2 IRQ `+120/+0`。计时批和复算退出 0，板端已清退。功能证据见
`.qa/hevc-main8-readmap/hil-readmap/` 的 `ffmpeg-pixel-comparison.json`、
`pixel-comparison.json`、`readmap-account.json` 和原始日志。计时证据见
`.qa/hevc-main8-readmap/hil-readmap-measure-r2/` 的 `timing-summary.json`、`measurement-gate.json`、
各轮 `*.clock.json` 和 `board.log`。

##### Main8 同包开关只读映射与尾窗分账

沿用已验 `readmap1` 包、片源、原 C `--tail` 命令和 CPU 0–7。在同 boot、同 SDDM
实例（PID 821096）下，交错关闭和开启 `LIBVA_CEDARC_HEVC_MAIN8_READ_MAP_REUSE`。
两路使用 `vah265dec`。`--tail` 在第 60、120 张抵达 `filesink` 输入 pad 时打点，尾窗
覆盖第 60 至 119 张的读回。每张有一对 READ START／END。正式六轮结束后，在同一实例
下各采一轮带探针的回放。

| 只读映射复用 | 第 1 对尾速 | 第 2 对尾速 | 第 3 对尾速 | 中位 | 最慢 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 关闭 | 57.646 | 57.909 | 57.187 | 57.646 | **57.187** |
| 开启 | 60.841 | 63.474 | 59.234 | 60.841 | **59.234** |

三对的开启尾窗分别缩短 **54.647、90.836、36.254 ms**。开启的最慢尾窗为
1,012.940 ms，超出一秒预算 12.940 ms。首对审计中的开启尾窗为 930.180 ms。
它的 `mmap64`／`munmap` 各 2 次，对应关闭轮各 60 次。

为捕获开启后的慢尾窗，补采两对同包审计。四轮在同一 boot 和同一个 SDDM 实例
（PID 823812）完成。原测的 15.046 ms 来自无探针计时。补采的两个开启窗分别超预算
22.570 ms 和 15.326 ms。下表取最接近原测的 `on-audit-3` 及其配对关闭轮，各段裁剪到
各自第 60、120 张交付的墙钟边界，区间零重叠。

| 尾窗耗时（ms） | `off-audit-3` | `on-audit-3` | 开启 − 关闭 |
| --- | ---: | ---: | ---: |
| DMA-BUF READ START + END | 30.599 | 61.240 | +30.642 |
| 读回 `mmap64` + `munmap` | 14.312 | 1.362 | −12.950 |
| SBM 重试休眠 | 123.426 | 123.971 | +0.545 |
| `WAIT_VE_DE` | 732.466 | 737.332 | +4.866 |
| 其余墙钟 | 46.720 | 91.421 | +44.701 |
| 实际尾窗 | 947.523 | 1,015.326 | **+67.803** |

两轮各有 60 对 READ 同步、60 次 SBM 重试。开启轮的 123.971 ms 休眠中，
120.242 ms 位于已匹配 `FramePic` 发布返回后。`其余墙钟` 的增量中，
`vaEndPicture` 内扣除已分账区间后增加 22.008 ms，记录的 End 与读回调用区间外
增加 21.978 ms，剩余读回相关区间增加 0.715 ms。

首对审计里，开启轮的 READ 同步和其余墙钟分别少 30.493 ms 和 51.982 ms。补采的两对
审计里，两项墙钟均在开启轮较高，映射耗时在三对审计的开启轮均较低。

两批共 12 轮均实际交付 120 帧、写入 1,504,051,200 B，片源 PTS 边界匹配，自然 EOS
后确认 NULL，每轮 IRQ `+120/+0`，板端已清退。六个审计进程各通过 120 AU 的同
backing 双侧归还核对，开启臂每轮实见 111 次跨 AU 复用。正式计时和首对审计见
`.qa/hevc-main8-readmap-pair/hil-readmap-pair/`，补采见
`.qa/hevc-main8-readmap-pair/hil-readmap-pair-audit/`。两目录的 `tail-phase-account.json`
保留完整分账和原始窗口，各轮 `*.clock.json` 保留全程墙钟和末次 `avgfps @ 帧数`。

##### Main8 开启复用后的线程调度分账

同一 `readmap1` 包开启复用，沿用原 GStreamer `--tail` 管线和 CPU 0–7。八轮诊断均在
同一 boot、同一 SDDM 实例（PID 828939）下完成。每轮 READ 与 `vaEndPicture` 属于同一
解码线程。按 TID 和 `CLOCK_MONOTONIC` 对齐线程级 perf 切换、READ START／END 和
`vaEndPicture`，从后者扣除已观测的 SBM 休眠和 `WAIT_VE_DE`。在核时间按线程切入／
切出间隔计算，包含期间的同核中断。

| 尾窗耗时（ms） | 最快 `on-sched-3` | 最慢 `on-sched-1` | 最慢 − 最快 |
| --- | ---: | ---: | ---: |
| DMA-BUF READ START + END，在核 | 29.796 | 60.980 | +31.183 |
| `vaEndPicture` 余段，在核 | 20.774 | 43.996 | +23.222 |
| 整窗在核 | 77.983 | 159.827 | +81.844 |
| 整窗离核 | 856.398 | 854.784 | −1.614 |
| 实际尾窗 | 934.380 | 1,014.611 | **+80.230** |

最快轮为 **64.214 fps**，线程在尾窗由 CPU 7 迁到 CPU 6。最慢轮为 **59.136 fps**，
线程在尾窗内一直在 CPU 3 执行。两轮的 READ 调用和 `vaEndPicture` 余段内均为零离核，
两段合计增加 **54.405 ms** 在核时间。五个只在 CPU 0–3 执行的尾窗为 59.136–59.459 fps，
两个只在 CPU 6、7 执行的尾窗为 64.041–64.214 fps，另一个从 CPU 6 迁到 CPU 1 的尾窗为
62.246 fps。各轮的 CPU 分布来自默认掩码下的自然调度。

八轮合计 4,030 条线程切换记录，零丢失。各轮交付 120 帧，源 PTS 尾窗边界匹配，自然 EOS
后确认 NULL，VE0／VE2 IRQ 各轮 `+120/+0`。每轮实见 120 AU 双侧归还、120 对 READ 同步及
111 次跨 AU 复用。采样和复算均退出 0，板端已清退。证据见
`.qa/hevc-main8-readmap-pair/hil-readmap-sched-on/` 的 `sched-phase-account.json`、
`timing-summary.json`、`board.log` 和各轮 `va-sched.jsonl`。

##### Main8 送入 SBM 前的码流组装开销

复算 `on-sched-3` 和 `on-sched-1` 原始日志中完全位于尾窗的 AU 61–120。每个 AU 以同一
线程的 `FlushSbmData`、`VideoEngineDecode` 和 FBM 调用切分，按 perf 区间计在核耗时。
`addFramePic` 由 SDK 的另一线程执行，通过 `FramePic` 地址关联到同 AU 的成功取帧。
引擎调用之间、首次调用前和成功返回后的区间还计入 `DecodeVideoStream` 的外层工作。
`FbmRequestBuffer`／`FbmReturnBuffer` 的计时包含原厂 FBM 调用和 anchor 同步执行的驱动
绑定／归还回调。

| `vaEndPicture` 内的在核耗时（ms） | 最快 | 最慢 | 最慢 − 最快 |
| --- | ---: | ---: | ---: |
| 入口至 `FlushSbmData` 入口 | 7.082 | 17.963 | +10.881 |
| `FlushSbmData` 内 | 3.342 | 6.541 | +3.198 |
| `FlushSbmData` 返回至首次 `VideoEngineDecode` | 0.612 | 1.109 | +0.497 |
| 空读的 `VideoEngineDecode` 和重试间隙，扣除休眠 | 0.881 | 1.547 | +0.666 |
| 成功的 `VideoEngineDecode`，扣除 VE 等待及下列 FBM | 6.524 | 12.264 | +5.741 |
| 成功调用内实见 FBM request／return／share | 0.297 | 0.617 | +0.320 |
| 成功返回后实见 FBM dequeue／display-return | 0.093 | 0.237 | +0.144 |
| 成功返回后的其余耗时 | 1.942 | 3.717 | +1.775 |
| **合计** | **20.774** | **43.996** | **+23.222** |

首次 `VideoEngineDecode` 前合计多 **14.576 ms**。`FlushSbmData` 调用前的 **17.963 ms**
覆盖 libva、驱动校验和组装、SBM 申请与拷贝等步骤，是这段可优化时间的上界。
59 个 P AU 的这一段均较慢，中位差 157.583 μs。慢轮 SDK 内外实见的 FBM 合计
0.854 ms，探针覆盖表中所列符号调用。

隔离包的 Main8 路径用 `publish_length4` 组装完整 AU，再由 `cc_rust_queue_au` 拷入
SBM。优先验证单片 P 的 length4 参数集和 NAL 长度前缀加借用的 VCL，直接写入现有的
SBM 环形缓冲区，把临时 AU 分配缩为前缀。两轮的这 59 个 VCL 均为 **11,216,928 B**，即候选
可省的一次临时拷贝量。候选验证须覆盖字节一致、环回绕、第二个 IDR 原路径、当前 AU
在 `eos=0` 下完成以及原有表面归还。具体节省时间待分段 A/B 实测。

`.qa/hevc-main8-readmap-pair/end_account.py` 复算退出 0。逐 AU 字节数及各段在核时间见
`.qa/hevc-main8-readmap-pair/hil-readmap-sched-on/end-phase-account.json`。

##### Main8 单片 P 分段提交到 SBM

隔离包 `0.1.0-16~main8-sbmspans1` 基于实测 `readmap1`。设置
`LIBVA_CEDARC_HEVC_MAIN8_LENGTH4_P_SPANS=1` 时，UHD Main8 length4 单一末片 P 只组装
参数集和 VCL 长度前缀，同步将前缀、借用的 VCL 写入 SBM。IDR 仍走完整 AU。

同片主机 VA 夹具捕获 120 个 AU。118 个 P 的分段字节与完整 AU 逐字节一致，2 个 IDR
采用完整 AU。生产 SBM 写入函数的离线测试核对连续写入、长度字段中间回绕、VCL
中间回绕，三种情况下入环字节、提交长度、token 和标志均匹配。arm64 `make deb`、
导出集和 HEVC anchor RPATH 核验通过，7 个 anchor 与 `readmap1` 逐字节一致。

板上原版 FFmpeg 沿 VA PRIME2／DRM 读回，120/120 帧可见 NV12 像素、源 PTS
匹配原装 OMX 参考，自然 EOF。GStreamer VA／OMX 功能轮也通过 120/120。VA 探针核对
120 AU 双侧归还、240 对 READ 同步、111 次映射复用及退出时零留存映射。

原 GStreamer `--tail` 管线在默认 CPU 0–7、同一 SDDM 实例下交错三组。两路 VA
使用同一包，均开启只读映射复用。尾速取 `filesink` 输入 pad 第 60、120 张交付
之间的 60 帧。

| 路径 | 第 1 组尾速 | 第 2 组尾速 | 第 3 组尾速 | 中位 | 最慢 |
| --- | ---: | ---: | ---: | ---: | ---: |
| VA 分段提交开启 | 64.709 | 60.186 | 60.040 | 60.186 | **60.040** |
| VA 分段提交关闭 | 59.062 | 58.861 | 64.829 | 59.062 | **58.861** |
| 原装 `omxhevcvideodec` | 69.637 | 69.691 | 70.113 | 69.691 | **69.637** |

开启的最慢尾窗为 999.3395 ms，60 fps 预算余量为 **0.6605 ms**，同批原装 OMX 最慢
尾速高 **9.597 fps**。各组开启减关闭的尾窗变化为 −88.662、−22.438、+73.831 ms。
全程墙钟吞吐中位／最慢为 VA 开启 57.248／55.302、VA 关闭 55.438／54.322、
原装 OMX 39.272／38.991 fps。

九个计时轮每轮 120 帧、1,504,051,200 B、自然 EOS／NULL、IRQ `+120/+0`。
板测退出 0，尾 `57535/0`，板端已清退。证据见 `.qa/hevc-main8-sbm-spans/` 的
`capture-main8.log`、`check-stage.log`、`package/abi-check.log`，以及 `hil-sbm-spans/`
的 `ffmpeg-pixel-comparison.json`、`readmap-account.json`、`timing-summary.json` 和
各轮 `*.clock.json`。

**当前主树（2026-12-09）：**已验证的 Main8 UHD length4 单末片 P 分段提交已移除
`LIBVA_CEDARC_HEVC_MAIN8_LENGTH4_P_SPANS` 实验开关并默认启用，IDR 仍走完整 AU。
当前零拷贝路径同包三对 A/B 的有效轮为开启 `47.97／48.08／48.14 fps`、
关闭 `47.60／47.94 fps`，开启中位约 `+0.65%`；一次关闭臂 `33.63 fps`
判为环境离群值。正式包无 HEVC 环境变量下 600 帧解码 `48.17 fps`、VE0 `+609`，
随后 60 帧 `dmabuf-wayland` 播放 rc=0、VE0 `+62`。证据
`.qa/main8-spans-ab-20261209/` 与 `.qa/main8-spans-default-hil-20261209/`。

VPS／SPS／PPS 缓存也已移除 `LIBVA_CEDARC_HEVC_MAIN8_PS_CACHE` 开关并默认启用；
每帧仍校验 slice、PPS/QP 和生效 IQ。当前零拷贝路径三对 A/B 为开启
`48.80／49.47／49.66 fps`、关闭 `49.15／47.84／47.64 fps`，中位约 `+3.4%`。
正式包正常入口 600 帧 `49.39 fps`，60 帧 dmabuf 播放 rc=0。300 帧 perf
显示进程只占 0.553 CPU，驱动自热点在缓存默认化前为 `has_start_prefix` 2.06%、
`scaling_matrix` 1.89%、`parameter_sets` 0.38%。证据
`.qa/main8-ps-cache-ab-20261209/`、`.qa/standard-va-ps-default-hil-20261209/`
与 `.qa/main8-perf-record-20261209/`。

同一 boot 的正式 VA 与原厂 OMX 两对使用同源 600 帧、
`fakesink silent=true num-buffers=600`。VA 为 `48.63／48.29 fps`、
原厂 OMX 为 `49.83／50.32 fps`，最慢轮相差约 `-4.0%`；历史约 `-6.1%`。
两路 VE0 IRQ 均为 `+600/+601`，rc=0。剩余差距已进入 SDK、客户端和调度
噪声区，不再重复已否决的轮询、锁释放或通用 IOVA 复用实验。证据
`.qa/main8-ps-omx-pair-20261209/`。

当前树 300 帧源码采样中 `has_start_prefix` 约 1.12%、
`scaling_matrix` 约 0.15%。将 NEON 起址码扫描替换为 libc `memchr`
的三对 600 帧 A/B 中位约 `-0.24%`，无收益，已撤回。证据
`.qa/main8-srcline-20261209/` 与 `.qa/main8-memchr-ab-20261209/`。

Main10 length4 单末片 P 的 PS cache 泛化候选同样未通过：三对 600 帧 A/B
中位开启 `43.49 fps`、关闭 `43.99 fps`，无收益且方向不稳定，代码已撤回。
证据 `.qa/main10-ps-cache-ab-20261209/`。

HEVC批次正式包的实际 `dmabuf-wayland` Main8 600 帧仍报告
`frame-drop-count=443`、decoder drop 0，墙钟 11.82 s，VE0 +602。
因此 FFmpeg 微基准提升尚未使 UHD60 桌面连续显示达标。证据
`.qa/main8-ps-playback-600-20261209/`。

##### Main8 分段提交开关的同核分账

基于 `sbmspans1` 制作 `0.1.0-16~main8-sbmspans1.profile1` 诊断包。原版 FFmpeg 先通过
120/120 可见像素、源 PTS 和自然 EOF。随后在默认 CPU 0–7、同一 SDDM 实例（PID
844277）下交错六对 `--tail`。两臂使用同一个包、同一观察器和同一管线，开启臂每轮实见
118 个分段 P AU 与 2 个完整 IDR，关闭臂每轮用完整 AU。所有实见 SDK 调用均为 `eos=0`。

对齐第 60、120 张交付时刻之间的 `vaEndPicture`，按 TID 和 `CLOCK_MONOTONIC` 关联驱动
打点和 perf 切入／切出。只匹配两臂以同一个实际 CPU 执行整个 End 在核区间的同序号 P
AU。每个 AU 取每臂的中位值再求和。CPU 1 匹配 48 个 P AU，各臂各 48 次观测。
CPU 7 匹配 59 个 P AU，关闭／开启各有 238／177 次观测。

| 阶段（ms） | CPU 1 关闭 → 开启 | CPU 7 关闭 → 开启 |
| --- | ---: | ---: |
| AU 组装，在核 | 8.451 → 6.273 | 3.226 → 2.499 |
| SBM 拷贝，在核 | 2.273 → 2.122 | 1.123 → 0.990 |
| `FlushSbmData`，在核 | 5.166 → 5.119 | 3.227 → 3.229 |
| `map_target`，在核 | 0.620 → 0.589 | 1.380 → 1.389 |
| 外层 `DecodeVideoStream`，扣除引擎调用，在核 | 0.500 → 0.524 | 0.349 → 0.353 |
| SBM 重试休眠，墙钟 | 99.810 → 99.738 | 121.788 → 121.750 |

第 2–4 对两臂均在 CPU 7 执行完整尾窗。每对的 59 个 P AU 中，开启后 AU 组装少
0.691–0.769 ms，SBM 拷贝少 0.098–0.135 ms，重试休眠少 0.015–0.113 ms。两核匹配的
每个 P AU 各臂中位重试数均为一次。开启臂在 CPU 7 的 121.750 ms 重试休眠中，
**117.221 ms** 位于同一 `FramePic` 发布返回后。第 6 个开启轮的 AU 77 实见发布与取帧
重叠，按同一 `FramePic` 在成功取帧返回前的发布关联。

驱动中仍可优先核算的是每 AU 的参数集重建和前缀分配。同片主机 VA 捕获实见 118 个
P AU 生成相同的 **72 B** length4 VPS／SPS／PPS，逐 AU 的 VCL 长度字段另行写入。
`au_build` 还包含当前 slice 的校验，缓存候选须按影响输出的参数匹配并验证命中收益。
缩短发布后的重试等待仍需能确认当前 AU 就绪并排除 SDK 清理分支的接口。

每轮 120 帧、尾窗源 PTS、自然 EOS／NULL、IRQ `+120/+0`。12 轮共 13,031 条驱动打点、
6,046 条线程切换，零丢失。采样与复算退出 0，板端已清退。证据见
`.qa/hevc-main8-sbm-profile/hil-sbm-profile/` 的 `submit-phase-account.json`、
`board.log` 与每轮原日志，参数集核对见 `.qa/hevc-main8-sbm-profile/parameter-set-check.log`。

##### Main8 单片 P 参数集缓存

在 UHD Main8 length4 单一末片 P 分段送包路径，设置 `LIBVA_CEDARC_HEVC_MAIN8_PS_CACHE=1`
可复用当前 VA context 最近成功提交的 VPS／SPS／PPS。序列化和缓存比较共用同一份字段
投影，包含 PPS ID 和生效的 IQ 矩阵。每个 AU 仍校验当前 slice，写入本次 VCL 的四字节
大端长度，再同步写入 SBM。

离线用生产 SBM 写入函数核对完整 AU、普通分段、缓存未命中及命中的入环字节与提交元数据。
连续写入、长度字段回绕和 VCL 回绕均通过。POC、引用及 VCL 长度变化仍可命中，PPS ID、
初始 QP 和生效的 IQ 内容变化触发失效。坏 slice 被拒绝，提交失败保留旧缓存项。

`0.1.0-16~main8-sbmspans1.pscache1` 基于 `profile1`。arm64 构建、导出和 anchor 核对通过。
板上原版 FFmpeg 在开启缓存时通过 120/120 帧可见 NV12、源 PTS 和自然 EOF。在默认 CPU
0–7、同一 SDDM 实例（PID 850910）内交错六对诊断，两臂都开启分段提交和读回复用。
开启的每轮首个 P AU（AU 2）未命中，随后 117 次命中，2 个 IDR 走完整 AU。

按同序号 P AU 和 `vaEndPicture` 的实际驻留核匹配，每个 AU 取每臂的中位在核时间再求和。
CPU 0 的开启样本来自一轮，CPU 6、7 的可配对范围见表。

| CPU | 匹配的 P AU | 原始观测关闭／开启 | 组装在核关闭 → 开启（ms） | 减少（ms） |
| --- | ---: | ---: | ---: | ---: |
| 0 | 59 | 249／59 | 7.609 → 6.581 | **1.028** |
| 6 | 13 | 26／13 | 0.551 → 0.476 | 0.075 |
| 7 | 5 | 5／20 | 0.196 → 0.164 | 0.032 |

CPU 0 匹配窗口内重试休眠为 122.496 → 122.531 ms。12 个诊断轮各 120 帧、源 PTS
尾窗边界匹配、自然 EOS／NULL、IRQ `+120/+0`，所有实见 SDK 调用 `eos=0`。
采样和复算退出 0，板端尾 IRQ `60655/0`，已清退。证据见
`.qa/hevc-main8-ps-cache/check-stage.log`，以及 `.qa/hevc-main8-ps-cache/hil-ps-cache/`
下的 `ffmpeg-pixel-comparison.json`、`submit-phase-account.json` 和各轮原日志。

##### Main8 参数集缓存三路无探针计时

沿用 `pscache1` 的原版 FFmpeg 功能归档。同一 boot 下，资格批 SDDM PID 为 850910，
九轮计时统一在 PID 852662 对应的实例中完成。原 GStreamer `--tail` 管线沿用 CPU 0–7，
缓存开启与关闭用同一包，均启用分段提交及读回复用。三路各占每个组内位置一次。

按第 60、120 张抵达 `filesink` 输入 pad 的单调时钟差计 60 帧，源 PTS 分别为
983,333,333 和 1,983,333,333 ns。

| 路径 | 第 1 组（fps） | 第 2 组（fps） | 第 3 组（fps） | 中位（fps） | 最慢（fps） |
| --- | ---: | ---: | ---: | ---: | ---: |
| VA 参数集缓存开启 | 64.780 | 64.388 | 59.707 | 64.388 | **59.707** |
| VA 同包关闭 | 60.847 | 59.441 | 59.654 | 59.654 | **59.441** |
| 原装 `omxhevcvideodec` | 69.458 | 69.962 | 69.471 | 69.471 | **69.458** |

缓存开启的最慢尾窗为 1,004.902 ms，超出 60 fps 的一秒预算 **4.902 ms**。开启的最慢
尾速比同包关闭高 **0.266 fps**，距同批原装 OMX **9.751 fps**。全程墙钟吞吐中位／
最慢为 VA 开启 57.535／56.640、VA 关闭 56.726／55.093、原装 OMX 39.127／39.059 fps。

九轮各交付 120 帧、1,504,051,200 B，自然 EOS 后确认 NULL，IRQ `+120/+0`。每轮均禁用
`LD_AUDIT` 和驱动打点。板测退出 0，尾 IRQ `61735/0`，板端已清退。资格、原始时戳、
全程墙钟和末次 `avgfps @ 帧数` 见 `.qa/hevc-main8-ps-cache/hil-ps-cache-timing/` 的
`measurement-gate.json`、`timing-summary.json`、各轮 `*.clock.json` 与 `board.log`。

##### Main8 READ 同步的 exporter 缓存维护

沿用 `pscache1` 包、原 GStreamer `--tail` 管线及 CPU 0–7。在同一 SDDM 实例（PID
856558）下做六轮诊断。perf 逐线程记录驻留核，tracefs 的 `mono` 时钟用于对齐
`system_heap_dma_buf_{begin,end}_cpu_access` 和 `arch_sync_dma_for_{cpu,device}`。
tracefs 文本时戳精度为微秒，在核时长包含探针及区间内的同核中断。

六轮的 720 对 READ START／END 均确认由 `system_heap` 经 IOMMU SG 路径处理，
方向为 `DMA_FROM_DEVICE`。每次各有 30 段，分别为 11 × 1 MiB、15 × 64 KiB、
4 × 4 KiB，物理区间互不重叠，总计 **12,533,760 B**，与 DMA-BUF 大小一致。
逐 backing 核对 START／END 的物理区间一致。探针还记录到了同步期间的中断上下文
`dma_map_page_attrs`／`dma_unmap_page_attrs`，它们单独留档。
同版 `6.6.98-16+edid1-aw2511` 内核源码中，ARM64 的 CPU 侧调用 `dcache_inval_poc`，
设备侧调用 `dcache_clean_poc`。各段的缓存维护均以 `dsb sy` 收尾。

第 60 至 120 张交付之间含 60 对同步。下表为两个极值轮的在核时间。

| 尾窗阶段（ms） | CPU 0 慢轮 START | CPU 0 慢轮 END | CPU 6 快轮 START | CPU 6 快轮 END |
| --- | ---: | ---: | ---: | ---: |
| READ ioctl | 36.452 | 32.992 | 17.718 | 16.041 |
| `system_heap` 回调 | 35.909 | 32.693 | 17.416 | 15.885 |
| ARM64 `arch_sync_dma_for_*` | 33.520 | 30.535 | 16.275 | 15.051 |

慢轮 `sync-4` 为 1,026.699 ms，快轮 `sync-3` 为 933.258 ms。六轮 READ ioctl 的离核
时间均为零。慢轮 START＋END 的 **69.444 ms** 中，ARM64 路径为 **64.055 ms**，
回调内其余耗时 4.547 ms、回调外 0.842 ms。`vaMapBuffer2`／`vaUnmapBuffer` 内扣掉
同步和 VMA 操作的剩余在核时间共 0.740 ms，包含用户态探针。当批三个可选 `dcache_*`
叶函数探针返回 `EINVAL`，计时边界采用 `arch_sync_dma_for_*` 入口和返回。

标准 `DMA_BUF_IOCTL_SYNC` 传 flags，且管线实际读回完整 backing。离线回放按同一
attachment 内原 SG 顺序合并物理相邻范围，保留每次 START／END 的全部维护字节。
慢轮每个方向 1,800 段中有 555 处可合并，按原序等价覆盖可降至 1,245 段。范围和时长见
`.qa/hevc-main8-dmabuf-sync/hil-dmabuf-sync-r2/dmabuf-sync-account.json`。

六轮各 120 帧、源 PTS 尾窗边界吻合、自然 EOS／NULL、IRQ `+120/+0`。内核缓冲和动态
探针计数均无丢失。批末汇总因引用旧资格文件返回 75，六轮原日志保留并已离线重算，
重算退出 0。内核探针和媒体暂存均已清退，尾 IRQ `62455/0`。追踪原件、
`timing-summary.json` 和 `board.log` 在同一归档目录。

从与板端 Image 和配置 SHA 一致的 `edid1` 构建树复制了隔离候选
`6.6.98-16+edid1+sgsync1-aw2511`。补丁限 ARM64 非 coherent、非 SWIOTLB 的显式
`DMA_FROM_DEVICE` SG 同步。1,440 次历史同步回放保持原段次序与 18,048,614,400 B
覆盖，八个边界用例通过。满足普通线性 folio 条件时，60 次同步的 1,800 段预计可
合并为 1,230–1,279 段。隔离副本 `make deb` 退出 0，包内配置 SHA 与 `edid1` 一致。
`sgsync1` 已归档为离线诊断，证据在 `.qa/a733-sg-sync/`。
隔离候选 `6.6.98-16+edid1+dmabatch1-aw2511` 将 Linux 7.1 的 `d7eafe655b74` 和三条
ARM64 前置提交回移到 `edid1`。两个 IOMMU SG 循环逐段维护，循环完成后各执行一次
`dsb sy`。`make deb` 退出 0，包内配置仅新增 `CONFIG_ARCH_HAS_BATCHED_DMA_SYNC=y`。
上游补丁、回移差异、包核验和镜像指令见 `.qa/a733-dma-batch/`。163 通过 Radxa
部署流程以 `--no-reboot` 安装了候选 image 和 headers，包 SHA、initramfs 及三个 DKMS
模块均通过验收。安装时 extlinux 已生成候选项，默认项 `l0` 指向 `edid1`。安装证据见
`install-163/install.log`。
[上游提交](https://git.kernel.org/torvalds/c/d7eafe655b741dfc241d5b920f6d2cea45b568d9)

##### Main8 在 dmabatch1 上的同管线复测

163 启动 `dmabatch1` 后，在双锁内核对运行 release、候选镜像 SHA 和两个运行中的
ARM64 `*_nosync` 符号。沿用 `pscache1` 用户态包与同片输入，板上原版 FFmpeg 通过
120/120 帧可见 NV12 像素、源 PTS 和自然 EOF，确认走 VA 硬解。

在同一 boot 和 SDDM 实例（PID 2132）下，以 CPU 0–7 和原 GStreamer `--tail` 管线
交错三对。尾速按送入 `filesink` 的第 60、120 张缓冲的单调时钟间隔计算。

| 解码路径 | 第 1 对（fps） | 第 2 对（fps） | 第 3 对（fps） | 中位（fps） | 最慢（fps） |
| --- | ---: | ---: | ---: | ---: | ---: |
| `vah265dec` | 59.693 | 58.898 | 60.129 | 59.693 | **58.898** |
| 原装 `omxhevcvideodec` | 62.423 | 64.476 | 63.574 | 63.574 | **62.423** |

VA 最慢尾窗为 1,018.714 ms，超出 60 fps 预算 **18.714 ms**。各轮正确交付
120 帧、写入 1,504,051,200 B，尾窗源 PTS 匹配，自然 EOS 后进入 NULL，VE0／VE2
IRQ 各 `+120/+0`。整批及时间戳复算退出 0，板端清退后 IRQ 为 `840/0`。
旧 `edid1` 的 VA／OMX 最慢尾速 59.707／69.458 fps 来自另一次 boot 和 SDDM 实例。
本批证据见 `.qa/a733-dma-batch/hil-dmabatch1/` 的 `ffmpeg-pixel-comparison.json`、
`timing-summary.json`、逐轮 `*.clock.json` 和 `board.log`。

##### Main8 切片数据缓冲借用

隔离包 `0.1.0-16~main8-sbmspans1.pscache1.renderpin1` 在 `vaRenderPicture` 借用
驱动已持有的首组切片数据，省去一次压缩数据拷贝。重映射时由写时复制保留提交快照，
销毁时将该内存交给当前提交，重复提交仍走拷贝。宿主提交回归 15 项通过。arm64
主包导出、依赖与基线一致，七个 anchor 逐字节相同。

同一 `dmabatch1` boot、同一 SDDM 实例和默认 CPU 0–7 下，板上原版 FFmpeg
开关两组各核对 120/120 帧可见 NV12 像素、源 PTS 和自然 EOF。随后在同一包内
仅切换 `LIBVA_CEDARC_HEVC_MAIN8_RENDER_PIN`，与原装 OMX 交错运行原管线。
输入为同一 UHD60 Main8 I/P 两秒样片，净荷平均 95.634 Mbps、1 秒峰值 99.146 Mbps。

| 解码路径 | 第 1 组尾速（fps） | 第 2 组尾速（fps） | 第 3 组尾速（fps） | 中位（fps） | 最慢（fps） |
| --- | ---: | ---: | ---: | ---: | ---: |
| VA 借用开启 | 59.087 | 52.519 | 59.189 | 59.087 | **52.519** |
| VA 同包关闭 | 58.962 | 57.916 | 58.226 | 58.226 | **57.916** |
| 原装 `omxhevcvideodec` | 65.133 | 63.347 | 62.782 | 63.347 | **62.782** |

开启减关闭的配对尾窗变化为 −2.153、+106.455、−16.762 ms。开启的最慢尾窗为
1,142.442 ms，超出 60 fps 预算 **142.442 ms**。第 2 组慢段仍待归因。候选保留为
隔离实验。九轮各交付 120 帧、写入 1,504,051,200 B，尾窗源 PTS 匹配，自然 EOS 后
进入 NULL，VE0／VE2 IRQ 各 `+120/+0`。双锁整批与独立复算退出 0，尾 IRQ `2160/0`，
板端暂存已清退。见 `.qa/hevc-main8-render-pin/hil-render-pin/`，逐轮 `*.clock.json`
保留原始交付时戳、全程墙钟和末次 `avgfps @ 帧数`。

##### Main8 切片借用的同核分账

在 163 的同一 `dmabatch1` boot、同一 SDDM 实例（PID 37345）上，沿用 `renderpin1`
主包、原片、GStreamer `--tail` 和默认 CPU 0–7，采集开关各六轮诊断。按
`CLOCK_MONOTONIC` 对齐 `vaRenderPicture`、驱动提交标记、SBM 空读和休眠、`WAIT_VE_DE`、
同 backing 的 DMA-BUF READ 与线程调度。尾窗按 `filesink` pad 的第 60、120 张时戳
切边，含第 60 张 READ。第 120 张 READ 计入逐 AU 账本。

逐轮对齐 AU 61–120。720 个 AU 中 690 个在核时间落在单一 CPU、30 个跨核。交错对内有 117 个
同序号同核配对。跨轮按同序号、同驻留 CPU 取每个 AU 的中位数后求和，CPU 6、7
各有完整 60 个 AU。下表用关闭 → 开启表示时间变化，单位 ms。

| 阶段 | CPU 6 | CPU 7 |
| --- | ---: | ---: |
| `vaRenderPicture` 在核 | 2.710 → 0.200 | 2.504 → 0.212 |
| `vaEndPicture` 余段在核 | 38.207 → 34.786 | 36.334 → 40.264 |
| SBM 重试休眠墙钟 | 124.448 → 124.285 | 124.577 → 124.675 |
| `WAIT_VE_DE` 墙钟 | 732.488 → 729.474 | 735.932 → 735.768 |
| DMA-BUF READ START／END 在核 | 72.978 → 67.992 | 69.153 → 76.437 |

`vaEndPicture` 余段扣除空读、休眠和 VE 等待。同核各组的重试次数中位数求和均为 60。
六对尾窗开减关为 −13.860、+22.720、−0.780、+39.252、+60.149、+8.122 ms。
第 5 对开启端有 155.770 ms 在 CPU 0–5，关闭端在 CPU 6、7。开启端整窗在核
多 71.123 ms、离核少 10.974 ms。READ 增加 31.978 ms、`vaEndPicture` 余段增加
21.397 ms、未覆盖的管线区间增加 20.477 ms。SBM 重试休眠和 VE 等待分别缩短
6.092、5.664 ms。这一对的 AU 无同核匹配。原无探针第 2 对的 +106.455 ms
只有交付时戳，阶段归因限于本批诊断。

12 轮各交付 120 帧，尾窗源 PTS、自然 EOS／NULL 和 IRQ `+120/+0` 均通过。
1,440 对 READ 和 6,778 条调度切换均已复算，观察器零丢样。整批与复算退出 0，
尾 IRQ `3600/0`，板端暂存已清退。逐 AU 区间、配对和来源行号见
`.qa/hevc-main8-render-pin/diagnose/hil-render-pin-diag/render-pin-account.json`。

##### Main8 固定 CPU 6 的切片借用配对诊断

沿用同一 `dmabatch1` 镜像、`renderpin1` 主包、片源、GStreamer 管线和观察器。板端
worker 及 Gst 子进程继承 CPU 6，在同一 boot 和 SDDM 实例（PID 47241）内交错三对。
4,834 条调度切换记录均在 CPU 6，各对均匹配 60 个同序号 AU，逐帧共 360 个。

| 对次 | 尾窗关闭 → 开启（ms） | 尾窗开减关（ms） | DMA-BUF READ 在核关闭 → 开启（ms） | `vaEndPicture` 余段在核关闭 → 开启（ms） |
| --- | ---: | ---: | ---: | ---: |
| 1 | 997.210 → 980.240 | −16.970 | 76.641 → 74.569 | 37.394 → 37.376 |
| 2 | 988.611 → 931.057 | −57.553 | 75.130 → 70.095 | 37.357 → 36.018 |
| 3 | 899.669 → 937.748 | +38.079 | 68.921 → 69.435 | 37.679 → 35.065 |

带观察器的三对中，最慢尾速为关闭 **60.168 fps**、开启 **61.209 fps**。第三对
开启端仍慢 **38.079 ms**。该对 SBM 重试休眠 **5 → 25 次**，累计多 **42.096 ms**。
同窗 READ 在核多 0.514 ms，扣除空读、休眠和 VE 等待的 `vaEndPicture` 在核少
2.615 ms。原默认掩码无探针轮的 +106.455 ms 只有交付时戳。

六轮均交付 120 帧，尾窗源 PTS、自然 EOS／NULL 和 IRQ `+120/+0` 通过。
720 对 READ 和调度记录零丢样。双锁采集和复算均退出 0，尾 IRQ `4320/0`，暂存已清。
逐轮时戳、在核／离核分账及原始回包见 `.qa/hevc-main8-render-pin/diagnose/hil-render-pin-cpu6/`。

###### 第三对的 SBM 发布与首读

从 `off-3`、`on-3` 的原始事件按同一 SBM、环内 VCL 范围和实际取回的 `FramePic`
对齐 AU 61–120。`FlushSbmData` 返回作为各 AU 的时间原点。AU 87–111 的 25 次首读
由成功变为空读，另外 5 个 AU 由空读变为成功，SBM 重试休眠净增 20 次。
25 个新增重试的关闭端均在 `addFramePic` 成功返回后才首读，开启端首读均在
`addFramePic` 进入前返回 `5`。

| 25 个新增重试的调用边界 | 开启减关闭配对中位数（µs） |
| --- | ---: |
| `addFramePic` 入口 | +14.667 |
| `addFramePic` 返回 | +14.333 |
| `addFramePic` 调用时长 | 0.000 |
| 首次 `VideoEngineDecode` 入口 | −54.250 |
| 首次 `HevcDecRequestOneFrameStreamNew` 入口 | −55.583 |

发布返回相对首次取帧入口的间隔平均扩大 **77.130 µs**，由发布返回平均推后
21.410 µs 和首次取帧入口平均提前 55.720 µs 构成。按各自 `FlushSbmData` 返回对齐，
开启端首读与关闭端发布交叉比对，有 24/25 个首读先结束。关闭端首读与开启端发布
交叉比对，有 7/25 个首读先结束。按这两次交叉比较，足以翻转相序的位移为首读单项
18 个、两项各自成立 6 个、发布单项 1 个（AU 100）。实际调度中，从 flush 返回到首读入口，关闭端解码
线程在 25/25 个 AU 被抢占，开启端 0/25。首读平均提前的 55.720 µs 中，抢占少
49.023 µs，在核耗时少 6.697 µs。新增重试主要对应首读提前。
复算退出 0，原始事件行号与逐 AU 差值见 `hil-render-pin-cpu6/pair3-publication-account.json`。

##### Main8 有效发布后首读的离线验证

回放 `renderpin1` 的默认掩码 12 轮及固定 CPU 6 的 6 轮。用同一命名空间、SBM 和环内
VCL 范围匹配 `addFramePic` 有效发布，再以实际取回的 `FramePic` 复核归属。
用首条外层 `decode_call` 的入口作为原第一次常规调用位置 `T0`，选择 `T0 + 2 ms`
作为首读等待的绝对截止。原 Main8 的 2 ms 休眠从 `NO_BITSTREAM` 返回后的
`nanosleep` 入口开始。1,674 个首读空的 P 提交中，新截止比该入口加 2 ms
早 11.083–122.249 µs。

| 已采诊断 | length4 单末片 P 提交 | `T0` 前已发布且首次成功 | `T0` 后在截止前发布 | 原首次空读 |
| --- | ---: | ---: | ---: | ---: |
| 默认 CPU 0–7 | 1,416 | 0 | 1,416 | 1,412 |
| 固定 CPU 6 | 708 | 446 | 262 | 262 |

最晚一次 P 发布返回为 `T0 + 1.300631 ms`。446 次发布先于该 AU 的首次 SDK 调用。
第三对开启端新增重试的 AU 87–111 都在截止内发布，最晚为 `T0 + 103.375 µs`。
36 次 IDR 提交中 14 次达到或超过该截止。模型资格限于 Main8 UHD length4 单末片 P。
旧 `0.1.0-7` 的 Annex B 尾 AUD／原版 FFmpeg 单轮首窗为 39/118 个 P，见
`.qa/hevc-main8-notification-offline.vzQ7dnYj/audit.md`。

宿主 Rust 模型先锁存与当前代次、命名空间、SBM、环基址、VCL 环内范围及 NAL 类型
吻合的成功发布，再执行第 1 次常规调用。缺失、错配或迟到通知在同一截止放行。
首次调用若仍遇空读，只补该截止的剩余时间。SDK 调用一旦跨过截止，下一次常规调用
在它返回后继续。后续循环沿用原处理，第 64 次仍可完成。`OK`／`CONTINUE` 继续，
`NO_FRAME_BUFFER` 等终止返回仍按原条件中止。

发布通知只放行第 1 次调用。模型的 `vaEndPicture` 成功门保留 SDK 图像完成、
当前绑定的同一线性 NV12 backing、同一图像的唯一显示取还。实际路径还核对布局和
失败标志，在本次 `vaEndPicture` 内完成取还与记账，失败时走原 reset 和清退。

回放及宿主 7 项测试退出 0。已验 `renderpin1` 实包的普通 anchor 导出 FBM 绑定和
scope 接口。复现与原始行号见 `.qa/hevc-main8-first-read/` 的 `replay.py`、
`replay.json`、`model.rs` 和 `model.log`。

##### Main8 同 AU 发布通知的隔离板测

从 `renderpin1` 构建 `0.1.0-16~main8-sbmspans1.pscache1.renderpin1.firstread1`。
通知要求同一代次、SBM、环及精确 VCL 范围匹配，并且真实 `addFramePic` 返回 0。
发布入口保存描述符的值快照，登记和成功返回都到齐才通知首读。四项宿主 wrapper
测试覆盖发布成功先于登记、发布入口先于登记而成功返回在后、常规顺序，以及环回绕、
描述符移交、错误身份、跨代、重复和发布失败。

arm64 `make deb` 退出 0，唤醒 anchor 的八项导出、九库依赖和绝对 RPATH 通过。
163 在 `dmabatch1` 的双锁内用同 SHA 片源和板上原版 `/usr/bin/ffmpeg` 验收。
加载器实见私有命名空间 6 中 `libvdecoder.so` 的 `FlushSbmData` 和 `libsbm.so` 的
`addFramePic` 都绑定到本包的唤醒 anchor，实际映射及九库 SHA 通过。

120 个 AU 均在同次 `vaEndPicture` 内完成。118 个 length4 单末片 P 均领到
同代通知，第一次常规 SDK 调用返回 1。AU 1、61 的两个 IDR 分别调用 8、2 次，
均返回 3。本次板测记录 `early=0`，发布先于登记的顺序由宿主 wrapper 测试覆盖。
120/120 帧可见线性 NV12 像素和源 PTS 通过，自然 EOF，FFmpeg 与整批退出 0，
VE0／VE2 IRQ `+120/+0`。尾 IRQ `4440/0`，私有 SDK 和板端暂存已清退。
证据见 `.qa/hevc-main8-first-read/` 的 `host-focused.log`、`package/abi-check.log`
和 `hil-firstread1/`。

##### Main8 firstread1 默认掩码无探针三路计时

沿用 `firstread1` 主包、功能验收的同 SHA 片源和原 GStreamer `--tail` 管线。
两组 VA 使用同一唤醒 anchor 和私有 SDK，仅切换首次读取等待。原装 OMX 使用系统库。
163 在同一 `dmabatch1` boot 和 SDDM 实例（PID 76482）下，以 CPU 0–7 交错三组。
尾速按 `filesink` 输入 pad 第 60 至 120 张交付间隔复算。

| 路径 | 第 1 组（fps） | 第 2 组（fps） | 第 3 组（fps） | 中位（fps） | 最慢（fps） |
| --- | ---: | ---: | ---: | ---: | ---: |
| VA `firstread1` 开启 | 66.430 | 58.130 | 60.655 | 60.655 | **58.130** |
| VA 同包关闭 | 59.460 | 57.535 | 49.250 | 57.535 | **49.250** |
| 原装 `omxhevcvideodec` | 64.061 | 68.843 | 61.008 | 64.061 | **61.008** |

开启组的三组尾窗分别比同组关闭缩短 105.875、10.664、229.090 ms。按最慢轮，
开启比同包关闭快 **8.880 fps**，距原装 OMX **2.878 fps**。开启组最慢尾窗
1,032.171 ms，超出 60 fps 预算 **32.171 ms**。

九轮均交付 120 帧、写入 1,504,051,200 B，尾窗源 PTS、自然 EOS／NULL、VE0／VE2
IRQ `+120/+0` 和实际加载 SHA 均通过。整批和时间戳复算退出 0，尾 IRQ `5520/0`，
板端私有 SDK 和暂存已清退。见 `.qa/hevc-main8-first-read/hil-firstread1-timing/`。
逐轮 `*.clock.json` 保留交付时戳、全程墙钟与末次 `avgfps @ 帧数`。

##### Main8 firstread1 慢尾窗分账

沿用计时的 `firstread1` 包、片源、原 GStreamer 管线及默认 CPU 0–7，在 163
同一 boot 和 SDDM 实例（PID 76482）内补采开启组六轮。逐 AU 按同一
SBM、环内 VCL 范围和实际取回的 `FramePic` 对齐发布与读取。以唤醒 anchor 的
`addFramePic` 调用区间夹住发布时点，以实际 `sbm_take` 入口作为首读时点。
每轮尾段 59 个 P 都领到同 AU 通知，首次 SDK 调用完成。

六轮尾窗为 901.891、1,064.985、1,023.297、902.847、970.656、1,034.735 ms，
三轮超出一秒。下表按第 60 至 120 张交付时戳裁剪，单位 ms。

| 墙钟分账 | 最快 `diag-1` | 最慢 `diag-2` | 慢减快 |
| --- | ---: | ---: | ---: |
| SBM 提交结束至首个解码调用 | 13.500 | 11.022 | −2.478 |
| 空读与相邻解码调用间隙 | 2.123 | 2.144 | +0.021 |
| `WAIT_VE_DE` | 729.452 | 738.398 | +8.946 |
| DMA-BUF READ START／END | 69.819 | 140.170 | +70.351 |
| VA Begin 至 End 的其余区间 | 40.225 | 86.756 | +46.531 |
| 其余管线区间 | 46.771 | 86.495 | +39.724 |
| **整窗** | **901.891** | **1,064.985** | **+163.094** |

59 个 P 的发布到首读延迟合计界从 **2.037–3.551 ms** 到 **5.872–6.951 ms**。
这是跨阶段的时序差。最慢窗在核多 **147.695 ms**，离核多 15.399 ms，
其 READ 在核多 **69.088 ms**。最快窗在 CPU 6、7，最慢窗在 CPU 2–6。
其余两个超预算窗也以在核时间增长为主，READ 在核分别增加 55.584、62.134 ms。
原无探针慢轮的 1,032.171 ms 来自交付端点。逐阶段归因限于这里的诊断轮。

六轮各交付 120 帧，尾窗源 PTS、EOS／NULL、IRQ `+120/+0` 均通过。720 对 READ、
3,340 条调度切换及 72 份证据 SHA 已复算。双锁采集与复算退出 0，尾 IRQ `6240/0`，
私有 SDK 和板端暂存已清退。见 `.qa/hevc-main8-first-read/diagnose/hil-firstread1-diag/`
的原始日志和 `firstread-tail-account.json`。

##### Main8 VA 余段在核分账

用 `firstread1` 的六轮回包复算 AU 61–120。沿用已有 VA Begin 至 End 余段，
扣除先前独立归账的提交后等待、空读、调用间隙和 VE 等待。码流组装取 `au_build`，
SBM 申请、入环拷贝和提交取各自标记。`FlushSbmData` 是提交的子段。FBM 取同线程
实见的申请、共享、SDK 归还、显示取图和显示归还区间的并集，按本 AU 中的调用占时记账。

| 尾窗分项在核时间（ms） | `diag-1` | `diag-2` | 慢减快 |
| --- | ---: | ---: | ---: |
| 码流组装 | 5.671 | 13.295 | +7.623 |
| SBM 申请、入环拷贝及提交 | 10.919 | 19.846 | +8.926 |
| 其中入环拷贝 | 2.163 | 5.020 | +2.856 |
| FBM 调用 | 0.601 | 1.079 | +0.477 |
| 成功 SDK 调用余段 | 12.172 | 18.568 | +6.396 |
| 未细分的 End 余段 | 7.478 | 18.563 | +11.086 |
| **VA 余段总计** | **40.225** | **78.583** | **+38.358** |

`FlushSbmData` 外层调用在核增加 5.381 ms，计在 SBM 提交内。完整分账还包括
End 入口前、切片准备、表面准备和目标映射。六轮 360 个 AU 的各阶段时间与既有余段
逐 AU、逐轮守恒。尾窗 354 个 P 的参数集缓存均命中。CPU 配对采用余段在核时间
全落在同一 CPU 的 297 个 P 样本，按同序号 AU 的各项多轮中位数比较。下表为相对
CPU 6 的配对平均差，单位 µs/AU。

| 实驻 CPU | 配对 AU 数 | VA 余段 | 码流组装 | SBM 入环拷贝 | FBM |
| --- | ---: | ---: | ---: | ---: | ---: |
| CPU 0 | 32 | +767.777 | +183.526 | +71.350 | +11.051 |
| CPU 2 | 22 | +871.350 | +204.600 | +80.459 | +12.288 |
| CPU 4 | 13 | +697.822 | +159.949 | +62.692 | +11.724 |

最快和最慢两轮中，同在 CPU 6 的 19 个同序号 P 的余段合计只差 0.689 ms。
多 CPU 驻留样本继续按实际 CPU 计入整窗。复算退出 0，逐 AU 原始区间、完整分账
和配对见 `.qa/hevc-main8-first-read/diagnose/hil-firstread1-diag/va-residual-account.json`。

##### Main8 firstread1 EndPicture 定点分账

在 163 同一 `dmabatch1` boot 和 SDDM 实例内，沿用 `firstread1` 主包、同片、
原 GStreamer 管线及默认 CPU 0–7 补采六轮。包内驱动与带符号产物 `.text`
逐字节一致。用 `mono` 时钟记录两次 `main8_bound_layout`、一次 `reap_slots`
和 `clear_submission` 内联段的边界。按解码线程与成功的 `vaEndPicture` 对齐，
扣除已分账区间，再用调度记录逐 AU 裁剪到 `[t60,t120)` 并按实驻 CPU 核对守恒。

| 诊断轮 | 尾窗（ms） | 尾速（fps） | 布局在核（ms） | 回收在核（ms） | 清理在核（ms） | 剩余在核（ms） |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `diag-1` | 950.514 | 63.124 | 1.403 | 3.497 | 0.455 | 9.286 |
| `diag-2` | 899.800 | 66.681 | 1.140 | 1.883 | 0.300 | 7.065 |
| `diag-3` | 911.696 | 65.811 | 1.233 | 2.260 | 0.331 | 7.422 |
| `diag-4` | 1,080.708 | 55.519 | 2.310 | 3.882 | 0.695 | 14.689 |
| `diag-5` | 1,055.160 | 56.863 | 2.102 | 7.059 | 0.639 | 13.240 |
| `diag-6` | 984.549 | 60.942 | 1.664 | 6.837 | 0.490 | 10.169 |

本批最慢 `diag-4` 较最快 `diag-2` 的 End 余段在核多 **11.188 ms**。其中布局
**+1.170 ms**、回收 **+1.999 ms**、清理 **+0.395 ms**、剩余 **+7.624 ms**。
剩余时间按探测边界再切开，回收返回到清理入口之间增加 **5.080 ms**（4.247 →
9.327 ms）。该区间包含 SDK 作用域解除、逐 AU 的 `FirstReadTrace` 日志写出和
只读映射 token 登记。两轮 DMA-BUF READ START／END 的在核差为 **74.561 ms**。

同序号 P 按余段在核全落在同一 CPU 配对。相对 CPU 6，CPU 0 的 32 个配对 AU
平均多 203.442 µs（其中剩余 163.080 µs），CPU 2 的 18 个配对 AU 平均多
154.864 µs（其中剩余 120.698 µs）。最快与最慢轮在 CPU 6 无同序号 P 交集，
在 CPU 7 有 2 个，余段在核合计差 +0.208 ms。

六轮各交付 120 帧并通过尾窗源 PTS、EOS／NULL、IRQ `+120/+0`。每轮记录 960 个
End 内探测事件和播放结束后另一线程的一对回收事件。尾窗 360 个 AU 的探测区间均在
End 余段内，3,788 条调度切换、80 份证据 SHA 通过复算。双锁采集退出 0，
尾 IRQ `6960/0`，探针、私有 SDK 及板端暂存均清退。

以上时戳的打印精度为 1 µs，计时包含探针和诊断日志开销。上批 End 余段的
**+11.086 ms** 为该批在核合计。正式无探针 VA／OMX 最慢尾速为 **58.130／61.008 fps**。
原始时戳、全程墙钟、末次 `avgfps` 与帧数以及 `end-probe-account.json`、
`end-probe-verify.log` 见 `.qa/hevc-main8-first-read/diagnose/end-probes/hil-end-probes/`。

##### Main8 DMA-BUF READ 驻留分账

复用上述六轮的 READ ioctl、FBM 绑定及线程切换记录。DMA-BUF 对象按设备号、inode
和长度与 AU 核对。六轮各 120 对 START／END 均一次成功，对象长度为 12,533,760 B。
`[t60,t120)` 内完整落入 60 对，属于 AU 60–119。AU 60 的 READ 在本帧交付之后，
AU 120 的 READ 在尾窗结束之后。各 ioctl 按实际调度驻留切分。

| 在核时间（ms） | 最快 `diag-2` | 最慢 `diag-4` | 慢减快 |
| --- | ---: | ---: | ---: |
| READ START | 34.302390 | 72.893020 | +38.590630 |
| READ END | 33.142020 | 69.112500 | +35.970480 |
| 合计 | 67.444410 | 142.005520 | **+74.561110** |

END 另多 0.412956 ms 离核时间，来自 AU 103 在 CPU 2 上执行该 ioctl 时被抢占。
按两轮的同序号 AU 配对，START 与 END 的驻留 CPU 分组一致。

| 驻留 CPU（快轮 → 慢轮） | AU 数 | START 增量（ms） | END 增量（ms） |
| --- | ---: | ---: | ---: |
| 7 → 0 | 23 | +18.810293 | +17.484926 |
| 6／7 → 2 | 22 | +16.048226 | +14.931859 |
| 6 ↔ 7 | 10 | +2.807115 | +2.649614 |
| 7 → 7 | 5 | +0.924996 | +0.904081 |

慢轮落在 CPU 0／2 的 45 个 AU 合计多 **67.275304 ms**，占 READ 在核增量
**90.23%**。六轮按同序号 AU 取各 CPU 的在核中位数，再对配对差取平均。
相对 CPU 6，CPU 0 的 38 个配对 AU 的 START／END 平均多 794.416／744.445 µs，
CPU 2 的 22 个配对 AU 平均多 691.285／636.739 µs。每项比较使用该 ioctl
全部在核时间落在同一 CPU 的样本。

时戳覆盖 `DMA_BUF_IOCTL_SYNC` 调用前至返回，统计粒度为整个 ioctl。脚本
`diagnose/end-probes/read-account.py` 复算退出 0，六轮共核对 720 对 READ、
3,788 条调度切换。逐 AU 的区间、CPU 驻留和配对见
`.qa/hevc-main8-first-read/diagnose/end-probes/hil-end-probes/read-cpu-account.json`。

##### Main8 默认掩码下的 READ 唤醒与迁核

在 163 的 `dmabatch1` 上用 `firstread1` 和发行版解析库跑六轮诊断，沿用同片、
原 `gst-native --tail` 管线和 CPU 0–7。CPU 0–5 的调度容量为 385，CPU 6–7 为
1024。两簇 governor 均为 `ondemand`，VE0 IRQ 的亲和掩码为 6–7。该版内核的
EAS 要求 `schedutil`，板端 UCLAMP 接口未启用。

同一个 `demux:sink` 线程提交 VA 访问单元并做 DMA-BUF READ。六轮尾窗实见 **18 次**
A76→A55，均发生在 `try_to_wake_up` 的唤醒选核。**17 次**处于同 AU 的 SBM 提交返回
和首个 `DecodeVideoStream` 之间。解码线程切出栈为 `futex_wait`，`CedarcSbmThread`
发布同一 `FramePic` 时经 `futex_wake → wake_up_q` 唤醒。另一次下迁来自 VE IRQ，
此时解码线程阻塞于 Cedar ioctl。最慢诊断轮中的一次迁移从 CPU 7 到 CPU 5，唤醒者
当时在 CPU 1。最慢轮在 A55 执行的 READ 在核时间为 **106.588 ms**，最快轮的 READ
均在 A76。另有一轮进入尾窗前已下迁，尾窗内的 READ 均在 A55。

六轮各 120 帧、尾窗源 PTS、自然 EOS／NULL、IRQ `+120/+0`。每轮尾窗各 60 次 START
及 END。调度 trace 和 perf 的 **4,030** 个边沿按同线程、CPU 和切入／切出顺序匹配，
最大时差 62.482 µs。80 份证据 SHA 复核通过。尾 IRQ `15240/0`，tracefs 实例、
私有 SDK 和板端暂存已清退。原始调度栈和逐 AU 证据见
`.qa/hevc-main8-first-read/diagnose/read-wake/hil-read-wake-v2/`。

##### Main8 首读 300 µs 轮询候选

隔离包 `firstread1.poll300us2` 在 `vaEndPicture` 的 Main8 UHD length4 单末片 P
首读路径中，用进程私有的 `LIBVA_CEDARC_HEVC_MAIN8_FIRST_READ_POLL_CPUS=c0` 选择
从 CPU 6 或 7 开始的等待。线程先轮询同代 `FramePic` 发布状态，最多 300 µs，
随后使用原 futex 和 2 ms 绝对截止。仍按当前 AU 的实际完成返回。两路继承 CPU 0–7。

原版 FFmpeg 7.1.5 在 163 双锁内输出 **120/120** 帧全尺寸可见 NV12，逐帧像素 SHA、
源 PTS 和自然 EOF 均通过。120 个 AU 在本次 `vaEndPicture` 内完成，118 个 P 均在
匹配发布后的第一次 SDK 调用完成。

功能通过后，同一 boot 和 SDDM 实例（PID 138085）下使用发行版解析库、原
GStreamer `--tail` 管线和原装 OMX 交错三对。沿用 `GstVideoMeta`、`fpsdisplaysink`
与 `filesink location=/dev/null sync=false`。尾速取 `60 / (t120 − t60)`。

| 顺序 | VA 尾窗（ms / fps） | 原装 OMX 尾窗（ms / fps） | VA 减 OMX 尾窗（ms） |
| --- | ---: | ---: | ---: |
| VA→OMX | 922.127 / 65.067 | 884.402 / 67.842 | +37.725 |
| OMX→VA | 1,010.871 / **59.355** | 1,024.009 / 58.593 | −13.138 |
| VA→OMX | 990.713 / 60.562 | 1,035.824 / **57.925** | −45.111 |

尾速中位／最慢为 VA **60.562／59.355 fps**、原装 OMX **58.593／57.925 fps**。
VA 两轮达到 60 fps，最慢尾窗超出预算 **10.871 ms**。六轮各交付 120 帧，尾窗
源 PTS、自然 EOS／NULL 和 VE0／VE2 IRQ `+120/+0` 均通过。采集及独立复算退出 0，
51 份回包 SHA 相符。尾 IRQ `16200/0`，设备引用为 0，板端私有 SDK 和暂存已清退。
交付时戳、全程墙钟和末次 `avgfps @ 帧数` 见
`.qa/hevc-main8-first-read/diagnose/read-wake/poll-candidate/hil/hil-poll300us2/independent-check.log`。

同一 `poll300us2` 包另交错三对调度诊断，按关闭→开启、开启→关闭、关闭→开启
执行。三轮关闭共发生 **7 次**尾窗 A76→A55，其中 **6 次**为同 AU 发布唤醒，
另一次为 VE IRQ。三轮开启的尾窗下迁均为 **0 次**。三轮尾窗合计在 A55 执行 READ
的在核时间从 **211.633 ms** 降至 **0 ms**，READ 总在核时间从 **324.562 ms**
降至 **225.802 ms**。

六轮逐帧核对 READ START 和 END，两次同步配对到该帧同一完整
**12,533,760 B** 对象。
共核对 720 对 READ、3,050 个调度边沿及 81 份回包 SHA。采集和复算退出 0，尾 IRQ
`16920/0`，tracefs 实例、SDK 和暂存已清退。调度诊断见
`.qa/hevc-main8-first-read/diagnose/read-wake/poll-candidate/trace-pair/hil-poll300us2-trace-pair/independent-check.log`。
轮询仍为隔离实验，默认掩码 UHD60 以无探针三轮中的最慢轮判定。

##### Main8 轮询开启后的尾窗分账

163 双锁内用同一 `poll300us2` 主包、发行版解析库、默认 CPU 0–7、同源片和原
`gst-native --tail` 管线。六轮诊断与三轮无探针对照穿插，用同一份私有 GStreamer
注册表。新批 SDDM PID 为 144199。无探针对照的尾速为 **61.121／66.922／66.653 fps**，
六轮诊断为 **64.740–66.766 fps**。

按同 AU 的 SBM 和 `FramePic` 对齐发布、成功取图和 VA token。发布线程的时间区间
作为并行证据。解码线程的提交返回至首调、`WAIT_VE_DE`、READ START／END 和余段在
交付窗口内逐项分账。每轮 VA 解码覆盖 AU 61–120，READ START／END 完整落在帧
60–119。同一帧的两个同步配对到同一个 **12,533,760 B** 对象，帧 120 的完整 READ
记录在窗口之后。

历史同包开关诊断的三个开启轮与无探针 `va-2` 使用同一 boot 和 SDDM 实例
（PID 138085）。两轮带分项记录的超预算尾窗为 **1,010.090／1,015.190 ms**，该批
最快的开启轮为 **990.420 ms**。各批慢减快的主要分项如下，单位为 ms。

| 同批比较 | 尾窗总差 | `WAIT_VE_DE` | VA 其余 | 销毁图像至下一 Begin | READ START／END | 提交返回至首调 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 历史 `diag-2 − diag-3` | +19.670 | **+11.192** | +6.784 | +2.874 | +1.112／+0.652 | −0.562 |
| 历史 `diag-6 − diag-3` | +24.770 | **+15.262** | +2.532 | +3.493 | +2.457／+1.675 | −1.869 |
| 补采 `diag-1 − diag-4` | +28.131 | +2.222 | +7.687 | +7.428 | +6.741／+6.563 | −3.147 |

历史两轮最大的单项增量都在 `WAIT_VE_DE`，其中解码线程离核增量分别为
**11.107／15.411 ms**。按账面将慢轮的 VE 等待替换为同批快轮值，尾窗为
**998.898／999.928 ms**。观测边界为 WAIT ioctl 进入至返回。原无探针 `va-2`
超出一秒预算 **10.871 ms**，证据粒度为第 60、120 张交付时戳。

补采六轮逐 AU 分账与整窗纳秒守恒，独立核对 **1,904** 条调度切换、新旧两批
**88／81** 份回包 SHA。九轮各交付 120 帧，尾窗源 PTS、自然 EOS／NULL 和 VE0／VE2
IRQ `+120/+0` 通过。采集和复算退出 0，尾 IRQ `18000/0`，SDK 和暂存已清退。
交付时戳、分账及核验见
`.qa/hevc-main8-first-read/diagnose/read-wake/poll-candidate/tail-phases/hil-poll300us2-tail-phases/`。

##### Main8 VE0 中断与解码线程恢复

163 双锁内沿用 `poll300us2`、发行版解析库、默认 CPU 0–7 和原 GStreamer 尾窗。
同一 boot 和 SDDM 实例（PID 153951）内穿插六个诊断轮和三个无探针对照。对照组
的尾速为 **59.214／56.675／57.960 fps**。诊断最快轮 `diag-5` 为 **963.718 ms**
（62.259 fps），另外五轮超过一秒。

逐 AU 用同一单调时钟对齐 `WAIT_VE_DE`、VE0 `cedar_dev`（IRQ 479）的 handler
入口和退出、`sched_waking`、`sched_wakeup`、`sched_switch` 和同 CPU 的 perf
切入。唤醒与同一 CPU 上的 handler 区间匹配，目标线程入队和切入可以发生在另一 CPU。
IRQ 时戳取内核 handler 入口。每个窗口包含 AU 61–120，调度 trace 的文本粒度为 1 µs。

| 慢轮 | 尾窗（ms） | WAIT 总增量（ms） | WAIT 进入至 IRQ 入口增量（ms） | 唤醒至实际切入增量（ms） |
| --- | ---: | ---: | ---: | ---: |
| `diag-1` | 1,003.756 | +40.740 | +50.319 | −9.565 |
| `diag-2` | 1,009.808 | +63.863 | +71.421 | −7.597 |
| `diag-3` | 1,017.679 | +57.894 | +62.487 | −4.747 |
| `diag-4` | 1,133.418 | +43.094 | +50.766 | −7.877 |
| `diag-6` | 1,133.631 | +56.444 | +61.821 | −5.702 |

各增量以 `diag-5` 为基准。五个慢轮中，WAIT 至 IRQ 入口在 **51–55／60** 个同序号
AU 上变长。IRQ 入口至 `sched_waking` 整窗增量为 **−0.009 至 +0.079 ms**。最慢轮的
整窗增量 **169.913 ms** 中，WAIT 之外还增加 **113.469 ms**，其中 READ START／END
合计多 **32.169 ms**，销毁图像至下次 VA Begin 多 **36.278 ms**。

九轮各交付 120 帧，尾窗源 PTS、自然 EOS／NULL、VE0／VE2 IRQ `+120/+0` 均通过。
采集及独立复算退出 0，核对 720 对 VE0 handler 事件、2,914 条 perf 切换、360 条
尾窗 AU 链和 95 份回包 SHA。尾 IRQ `19080/0`，探针实例、私有 SDK 和暂存已清退。
时戳、逐 AU 分项及原始校验证据见
`.qa/hevc-main8-first-read/diagnose/read-wake/poll-candidate/ve-irq/hil-poll300us2-ve-irq/`。

##### Main8 VA 与 OMX 的 VE 启动和工作频率

163 双锁内沿用 `poll300us2`、发行版解析库、CPU 0–7、同源片及原 GStreamer
管线，在同 boot 和 SDDM 实例（PID 167528）内按 VA→OMX、OMX→VA、VA→OMX
交错采集。两路实际使用同 SHA 的 `libawh265.so`。ELF 位点 `0x1bf50` 写 HEVC
slice 触发寄存器，紧邻的 `0x1bf54` 记录写入后的时戳。两路实见触发值 `0x8`。
用同一单调时钟对齐 Cedar 的 `WAIT_VE_DE` ioctl 入口和 VE0 IRQ 479 的
`irq_handler_entry`。

在 WAIT 入口及 IRQ handler 内直接回读 `ve-dec`、`pll-ve0`、`pll-ref` 的
CCU 寄存器。实载 `dcxo` 为 **26 MHz**，`pll-ref` 寄存器的乘除数给出
**24 MHz**，`pll-ve0` 给出 **624 MHz**，VE0 叶时钟选择该 PLL 并除以 1。
六轮全部 **1,440 次**端点回读均为 **624 MHz**，与 CCF 读数一致。六个 trace
窗口内相关 CCF 时钟和父节点变更事件为零。

下表按同序号 AU 61–120 复算，时间差均为 VA 减 OMX。两个 OMX 轮的 AU 61
启动时戳早于第 60 张交付，尾窗仍按 `filesink` 的第 60、120 张交付间隔计算。

| 顺序 | 启动至 WAIT（ms） | WAIT 至 IRQ 入口（ms） | 启动至 IRQ 入口（ms） | VA／OMX 尾窗（ms） |
| --- | ---: | ---: | ---: | ---: |
| VA→OMX | +0.082 | +33.045 | +33.127 | 981.639／946.458 |
| OMX→VA | −0.088 | −14.276 | −14.364 | 918.120／963.413 |
| VA→OMX | −0.356 | −16.656 | −17.012 | 938.698／910.117 |

VA 最慢轮比同批最快轮的尾窗多 **63.518 ms**。同序号 AU 中，启动至 IRQ
入口多 **46.755 ms**，其中启动至 WAIT 入口多 **0.093 ms**，WAIT 至 IRQ
入口多 **46.662 ms**。该段的观测边界为写入解码触发寄存器后至进入 VE0
中断处理函数。

六轮各交付 120 帧，源尾窗 PTS、自然 EOS／NULL 和 VE0／VE2 IRQ `+120/+0`
均通过，逐轮 trace 采集退出 0。板端汇总因资格记录缺字段退出 75，原始回包保留。
离线恢复汇总和独立复算均退出 0，核对 62 份原始回包成员、51 份派生证据 SHA 及
**720 条** AU 启动／WAIT／IRQ 链。尾 IRQ `19800/0`，探针、SDK 和板端暂存已清退。
原始回包、`offline-ve-start-check.log` 和派生汇总目录 `recovered/` 见
`.qa/hevc-main8-first-read/diagnose/read-wake/poll-candidate/ve-start-pair/`。

##### Main8 GIC 域分发至 VE0 中断处理入口

163 双锁内沿用 `poll300us2`、发行版解析库、同源片、CPU 0–7 和原 GStreamer
管线，在同 boot 和 SDDM 实例（PID 173595）内交错采三对。匹配内核的 GIC IAR
读取点位于 ARM64 kprobe 黑名单内。GIC 顶层读取 IAR 并完成 ACK 流程后，调用
`generic_handle_domain_irq`。本批以该调用入口为分发测点。

板端实见 `wakeupgen` SPI 49 对应 GIC 父域 INTID 81。逐 AU 用同一 CPU、实载父域
`:interrupt-controller@3400000-1` 和 `cedar_dev` IRQ 479 配对分发入口与 handler 入口。
保留两路同一 HEVC 触发写入后的时戳。六轮共 720 个完整 AU；下表每项取同序号
AU 61–120，单位为 ms。分发段的每轮绝对累计为 **0.169–0.288 ms**。

| 对照 | 尾窗差 | 启动至域分发 | 域分发至 handler | 启动至 handler |
| --- | ---: | ---: | ---: | ---: |
| VA 减 OMX，第 1 对 | +15.650 | −14.641 | +0.110 | −14.531 |
| VA 减 OMX，第 2 对 | −15.200 | −12.417 | +0.031 | −12.386 |
| VA 减 OMX，第 3 对 | −26.316 | −17.118 | +0.072 | −17.046 |
| VA 最慢轮减最快轮 | +42.912 | +1.345 | +0.047 | +1.392 |

按 1 µs 文本粒度，四组分发段差值的量化区间均含 0；最慢 VA 减最快 VA 的区间
为 **−0.073 至 +0.167 ms**。前一批 VA 启动至 handler 的 **46.755 ms** 增量
有触发和 handler 两端时戳。本批新增的时戳位于 IAR 读取后的软件路径。
六轮 WAIT 入口和中断内的 1,440 次 CCU 回读均折算为 **624 MHz**，相关 CCF
变更事件为零。

首批因 GIC 域名清单漏写由 `DOMAIN_BUS_WIRED` 添加的 `-1` 后缀，校验退出 75，
原始首轮及清退证据保留。修正后六轮各交付 120 帧，尾窗 PTS、自然 EOS／NULL、
VE0／VE2 IRQ `+120/+0` 和 53 份回包 SHA 通过。采集和独立复算退出 0，
尾 IRQ `20640/0`，板端探针、SDK 和暂存已清退。原始记录及逐 AU 数据见
`.qa/hevc-main8-first-read/diagnose/read-wake/poll-candidate/gic-pair/hil-poll300us2-gic-pair-v2/`。

##### Main8 VE0 完成位与 GIC 域入口

163 双锁内沿用 `poll300us2`、发行版解析库、同源片、CPU 0–7 和原 GStreamer
管线。六轮 VA 均保留启动、WAIT、GIC 和 VE0 IRQ 探针。三轮诊断另在 CPU 5 用
辅助线程从 SDK 原映射只读采样，目标间隔 12 µs。顺序为 `std-1, diag-1, diag-2,
std-2, diag-3, std-3`。

匹配驱动和实载 HEVC SDK 读取 `0x538`，bit 0 对应 `slice_dec_finish`。观察器
取最后一次完成位为 0 的读前时间和首次成功读的读后时间，作为完成位可见时刻的
上下界。三轮捕获 **360/360** 个完成位区间，宽度中位 **24.813 µs**，最大
**1.379 ms**。180 个尾窗 AU 中，**33 个**首次见到成功位时仍早于 GIC 域分发入口。
区间按 `CLOCK_MONOTONIC` 对齐，计入内核 trace 的 1 µs 文本粒度。

VE TOP `0x008` 的低 31 位在 WAIT 内按约 **624 MHz** 增长。完成位已置位后的
**331/331** 组独立读数仍增长，**357/357** 个相邻 AU 的下一次初读低于上一次
返回前读数。实载 `libawh265.so` 的 `HevcVeStatusInfo+0x7c` 也读取该计数器。
这组行为支持将其用作解码活动期的时间基。完成边界取 `0x538` 的读数区间。
《A733 User Manual V1.00》§14.2 给出 VE 解码规格，上述位义以匹配驱动、
SDK 和板端观测为据。
[上游 HEVC 状态位用法](https://lore.kernel.org/linux-media/20191022152654.1999355-6-paul.kocialkowski@bootlin.com/)

以下为本批诊断结果，时间单位为 ms。各段按同序号 AU 61–120 累计。六轮的
60 个启动至 GIC 域入口区间均完整落在各自的交付尾窗内，且互不重叠。

| 轮次 | 尾窗 / fps | 启动至域入口 | 窗内其余时间 | 启动至完成位的范围 | 完成位至域入口上界 |
| --- | ---: | ---: | ---: | ---: | ---: |
| std-1 | 1,042.640 / 57.546 | 829.507 | 213.133 | — | — |
| diag-1 | 1,092.564 / 54.917 | 823.382 | 269.182 | 821.011–825.314 | 2.371 |
| diag-2 | 1,072.980 / 55.919 | 833.645 | 239.335 | 830.220–834.263 | 3.425 |
| std-2 | 1,116.756 / 53.727 | 824.768 | 291.988 | — | — |
| diag-3 | 1,086.311 / 55.233 | 823.158 | 263.153 | 821.543–824.418 | 1.615 |
| std-3 | 1,032.381 / 58.118 | 829.206 | 203.175 | — | — |

带完成位采样的最慢轮比最快轮多 **19.584 ms**。启动至完成位累计缩短
**4.906–13.252 ms**，完成位至 GIC 域入口的差值区间为 **−5.357 至 +2.989 ms**，
启动至域入口之外的时间多 **29.847 ms**。只开内核和启动探针的对照中，最慢轮
比最快轮多 **84.376 ms**，其中启动至域入口之外多 **88.814 ms**。早批显示的
**46.755 ms** 保留为启动至 handler 的两端差。

本批板测和离线分账均退出 0。六轮各交付 120 帧，尾窗 PTS、自然 EOS／NULL 和
VE0／VE2 IRQ `+120/+0` 均通过。复核 **720 条** AU 链、**57 份**回包 SHA、
1,440 次 **624 MHz** 端点时钟回读及无丢失 trace。尾 IRQ `21360/0`，
VE0／VE2 运行时挂起、设备引用为 0，探针、SDK 和暂存已清退。
原始回包、逐 AU 数据和 `completion-check.log` 位于
`.qa/hevc-main8-first-read/diagnose/read-wake/poll-candidate/ve-completion/hil-poll300us2-ve-completion/`。

##### Main8 慢尾窗的 GIC 至下一次 VE 启动分账

163 双锁内沿用同一 Main8 UHD60 片源、`poll300us2`、发行版解析库、默认 CPU 0–7
和原 GStreamer 管线，交错采集六轮诊断和三轮无探针对照。同批复用已验 FFmpeg
资格记录。六轮诊断用同一单调时钟对齐 VE 启动、`generic_handle_domain_irq`、
WAIT 返回、`filesink` pad 交付以及 READ START／END 的进入和返回。每轮帧 60–120
逐张核对源 PTS，交付时戳均在对应 `vaEndPicture` 返回后、READ START 进入前。

尾窗按相邻 `filesink` 交付时戳分成 60 段，READ 属于 AU 60–119，下一次 VE
启动至交付属于 AU 61–120。各相邻边界相减后恰好覆盖 `[t60,t120)`。诊断最慢
`diag-3` 为 **1,038.665 ms / 57.766 fps**，最快 `diag-5` 为
**898.747 ms / 66.760 fps**。三轮无探针对照最慢 **66.724 fps**。

| 窗内阶段 | 最快轮（ms） | 最慢轮（ms） | 慢减快（ms） |
| --- | ---: | ---: | ---: |
| `filesink` pad 交付至 READ START | 3.300 | 5.159 | +1.859 |
| READ START 调用 | 33.703 | 67.155 | +33.452 |
| 两次 READ 调用之间 | 0.983 | 1.572 | +0.589 |
| READ END 调用 | 32.727 | 63.259 | +30.532 |
| READ END 返回至下一次 VE 启动 | 84.002 | 146.089 | +62.087 |
| VE 启动至 GIC 域入口 | 730.451 | 729.885 | −0.566 |
| GIC 域入口至 WAIT 返回 | 2.030 | 6.271 | +4.241 |
| WAIT 返回至下一次交付 | 11.551 | 19.276 | +7.724 |
| 尾窗总计 | 898.747 | 1,038.665 | +139.918 |

两次 DMA-BUF READ 同步合计增加 **63.984 ms**，其中 **63.888 ms** 为解码线程
在核时间。最快轮的 READ 全在 CPU 6，在核 **66.430 ms**。最慢轮的 READ
在 CPU 0／1／2 合计在核 **111.174 ms**，在 CPU 6 为 **19.144 ms**。

最大的单段增量为 **READ END 返回至下一次 VE 启动**，计入 1 µs trace 粒度后的
差值范围为 **+62.027 至 +62.147 ms**。其中 READ END 至图像销毁返回增加
**0.259 ms**，销毁返回至下一次 `vaBeginPicture` 增加 **30.529 ms**，下一次
`vaBeginPicture` 至 VE 启动增加 **31.299 ms**。READ 两次调用与该单段合计贡献
尾窗增量的 **90.10%**。

采集、分账及独立复算均退出 0。九轮各交付 120 帧，源尾窗 PTS、自然 EOS／NULL
及 VE0／VE2 IRQ `+120/+0` 通过。六轮核对 **720 组** GIC／WAIT 链和同一
完整 **12,533,760 B** backing 上的 READ START／END，逐轮核对无 trace 丢失，
复核 **99 份**回包 SHA。尾 IRQ `22440/0`，VE0／VE2 运行时挂起、设备引用为
0，探针、SDK 和板端暂存已清退。原始回包、`gic-tail-account.json` 和
`independent-check.log` 位于
`.qa/hevc-main8-first-read/diagnose/read-wake/poll-candidate/gic-tail/hil-poll300us2-gic-tail/`。

##### Main8 提交分账与 VCL 扫描候选

用上批提交和调度记录对齐 AU 61–120。`vaBeginPicture` 至 VE 启动在慢轮为
**79.171 ms**，快轮为 **47.872 ms**，差 **31.299 ms**，其中在核多 **21.655 ms**、
离核多 **9.644 ms**。AU 76 的 VE WAIT 返回前，解码线程从 CPU 6 迁到 CPU 0，
GIC 和 IRQ 仍在 CPU 6。AU 77–120 占本段增量的 **98.3%**。

| 子项 | 慢减快（ms） | 在核差（ms） | 离核差（ms） |
| --- | ---: | ---: | ---: |
| AU 组包 | +8.843 | +8.075 | +0.769 |
| 首次成功 SDK 调用至 VE 启动 | +8.354 | +8.329 | +0.025 |
| SBM 提交 | +6.930 | +6.830 | +0.100 |
| SBM 拷贝 | +3.397 | +3.351 | +0.046 |
| 其余区间合计 | +3.775 | −4.930 | +8.705 |

两轮的 59 个尾窗 P 帧均命中参数集缓存。AU 组包仍逐帧检查完整 VCL，同一尾窗
的 P 帧 VCL 共 **11,216,928 B**，其中 **46,470** 个 `0x01`。原扫描在每个命中
位置检查前两字节后继续调用 `memchr`。隔离候选 `poll300us2.submit1` 在 AArch64
上分 64 B 扫描，携带前两字节匹配跨向量和跨块的 `00 00 01`，尾段用原扫描。
整个检查从 `r.pos - 2` 开始，发现起始码仍在申请 SBM 前拒绝。

宿主 HEVC 定向回归 **8 项通过**，AArch64 扫描边界用例在 Cortex-A55 模拟执行
通过。开发容器 `make deb` 及产物 ABI 核对退出 0，八个 anchor 的字节核对通过。
候选主包 SHA-256 为 `be2d4911c7b4266b46f202f5625fdb0483e33e7b72d0dc79d84113f5949b8ece`。

163 先用板上原版 FFmpeg 验收该包。**120/120** 张可见 NV12 与参考相符，源
PTS、自然 EOF 和当前 AU 的 `vaEndPicture` 内完成均通过。随后在默认 CPU 0–7
下按原 GStreamer 管线、发行版解析库和同源片做无探针交错对照。VA 交付
3840×2160 NV12，原装 OMX 交付 YV12，caps 为 3840×2176，两路各向 sink 交付
120 帧。尾速按第 60 至 120 张 `filesink` 交付间隔计算。

| 顺序 | 候选 VA 尾窗 / fps | 原装 OMX 尾窗 / fps |
| --- | ---: | ---: |
| VA→OMX | 910.423 ms / 65.903 | 948.680 ms / 63.246 |
| OMX→VA | 979.608 ms / 61.249 | 997.208 ms / 60.168 |
| VA→OMX | 896.600 ms / 66.919 | 955.689 ms / 62.782 |
| 中位／最慢（fps） | **65.903／61.249** | **62.782／60.168** |

本批候选三轮均达到 UHD60，三对尾速均高于原装 OMX。板测、独立复算均退出 0，
核对 **51 份**回包 SHA。七轮 VE0／VE2 IRQ 各 `+120/+0`，尾 IRQ `23280/0`，
运行时挂起、设备引用为零，SDK 与暂存已清退。提交分账见
`.qa/hevc-main8-first-read/diagnose/read-wake/poll-candidate/gic-tail/next-begin-account.log`。
差异、构建及实测记录见
`.qa/hevc-main8-first-read/diagnose/read-wake/poll-candidate/submit-opt/`。

##### Main8 默认包的 VCL 扫描

`src/hevc.rs` 的 64 B NEON 扫描由默认 HEVC 的整 AU 组包和实验分段
路径共用。尾段留两字节交界后交给原 `memchr`。检查仍从 `r.pos - 2`
开始，识别出的起始码在 SBM 提交前返回 `-22`。

宿主标量和模拟 Cortex-A55 的定向用例均退出 0。`make rust-check-hevc`
核对了 Annex B、length4 和分段前缀的一致性，重排样片 24 帧像素和 VCL
一致。开发容器 `make deb` 退出 0。普通 arm64 主包版本为
`0.1.0-16~main8-submit1-default`，SHA-256 为
`8e09a5f41b3051c60011bd91df73803b4b0ee2e4fbd08b0d4cf34da411fb7544`。
反汇编核对了主包的 NEON 查找和标量尾部。构建与 ABI 记录位于
`.qa/hevc-main8-submit-default/package/`。

163 的 `r2` 批次使用上述包和原版 FFmpeg。PRIME2 直映读回的
**120/120** 帧可见 NV12 SHA 与同源严格软解一致，PTS 相同，自然 EOF，
VE0／VE2 IRQ `+120/+0`。单输入线程的无下载审计用 `-extra_hw_frames 1`
和 `wrapped_avframe -f null`，复现普通 `0.1.0-16` 的第二个 IDR 限制。
AU61 的 `vaEndPicture` 返回 23，该次 End 内没有 `VideoEngineDecode`，
交付 60 帧，FFmpeg 退出 251。尾 IRQ `23472/0`，暂存已清退。
原始记录位于 `.qa/hevc-main8-submit-default/hil-submit1-default-r2/`。

`r3` 在同一个原版 FFmpeg 进程内采集像素和 AU。**120/120** 次
`VideoEngineDecode(eos=0)` 的成功完成、同图槽取图和显示侧归还均在各自
的 `vaEndPicture` 内。观察器共 1,237 条记录，零丢样。PRIME2 每帧为
同一对象内的线性 NV12，裁剪 3840×2160，Y/UV pitch 均为 3,840 B，
UV 偏移 8,355,840 B，对象大小 12,533,760 B。可见 SHA 逐帧等于严格
软解，源 PTS 和自然 EOF 通过。`functional-gate.json` 与 `au-completion.json`
位于 `.qa/hevc-main8-submit-default/hil-submit1-default-r3/`。

同批用发行版解析库、CPU 0–7 和原 `fpsdisplaysink → filesink` 跑首轮
VA。客户端退出 0 并报告 120 buffers、自然 EOS。`filesink` 实写 **0 B**，
有 120 条内存解除映射断言。该包的只读 `vaDeriveImage` 路径排除了
Main8。该轮消费校验退出 75，批次在首对
结束前停止，有效配对 **0/3**。末 IRQ `23712/0`，两路 VE 挂起、引用为零，
暂存已清退。消费证据见同一 `r3` 回包的 `va-1.pipeline.json`、
`va-1.log` 和 `board.log`。

##### Main8 普通包的只读映射与尾速

普通包为已完成的 UHD Main8 表面开放 `vaDeriveImage` 和
`vaMapBuffer2(READ)`，使用原线性 NV12 DMA-BUF 和已有图像租约。
VAImage 的可见尺寸为 3840×2160，Y/UV pitch 均为 3,840 B，UV 偏移
8,355,840 B，对象大小 12,533,760 B。读同步覆盖整对象。宿主
`make rust-check-submit` 通过 13/13，开发容器 `make deb` 和 ABI 核验退出 0。
arm64 主包为 `0.1.0-16~main8-readimage-default`，SHA-256
`3a60fd75bb6e3e03bec003e0b3693a6f532d1edaf3ce40c0ccef64f1e627ed9c`。

163 双锁内，原版 FFmpeg 的当前 AU 完成、源 PTS、可见 NV12 和自然 EOF
均通过 120/120，1,224 条观察记录无丢样。独立的 GStreamer 消费轮使用
同一片源和原 `fpsdisplaysink → filesink location=/dev/null sync=false`，
交付 120 帧、实写 **1,504,051,200 B**，尾帧 PTS 为 1,983,333,333 ns，自然 EOS。

性能轮沿用同一 2 秒片源、发行版解析库和 CPU 0–7。原片视频包净荷平均
95.634288 Mbps，1 秒滑窗峰值 99.145784 Mbps。六轮各交付 120 帧并写入
1,504,051,200 B。VA 为可见 3840×2160 NV12，原装 OMX 为分配
3840×2176 的 YV12。尾速按第 60 至 120 张交付的时间差计算。

| 顺序 | VA 尾速（fps） | OMX 尾速（fps） | VA／OMX 进程墙钟（s） | VA／OMX 末次 `avgfps @帧数` |
| --- | ---: | ---: | ---: | ---: |
| VA→OMX | 51.879 | 63.827 | 2.582367／3.251783 | 51.712 @106／66.530 @102 |
| OMX→VA | 44.629 | 62.987 | 2.861263／3.324031 | 46.624 @119／64.185 @97 |
| VA→OMX | 57.311 | 63.278 | 2.458474／3.298491 | 55.112 @112／66.130 @100 |
| 中位／最慢 | **51.879／44.629** | **63.278／62.987** | | |

VA 三轮均低于 UHD60，原装 OMX 三轮均达到。双锁采集和独立复算退出
0，47 份回包 SHA 通过。八轮 VE0／VE2 IRQ 各 `+120/+0`，末 IRQ
`24672/0`，两路 VE 挂起、引用为零，暂存已清退。
证据见 `.qa/hevc-main8-readonly-default/hil-readonly-default/` 的
`functional-gate.json`、`consume-gate.json`、`timing-summary.json` 和
`recomputed.log`。

##### Main8 普通包尾窗分账

沿用只读普通包和同源 UHD60 片，在 163 的同一双锁批次内先跑三轮
诊断，其后按原 `--tail` 管线交错跑三对 VA／OMX。诊断轮使用
`hevc-main8-readmap` 的同钟观察器，匹配实际 FBM backing 与 SBM 环内
有效发布。交付尾窗内完整包含第 60 至 119 帧的 READ START／END 和第
61 至 120 个 AU 的 SBM 提交及等待，每轮均核对 60 对全对象 READ。

三轮诊断尾窗为 1,138.662、1,068.954、1,237.971 ms。下表按
`diag-3` 减 `diag-2` 计算，尾窗相差 **169.016 ms**。

| 区间（ms） | `diag-2` | `diag-3` | 慢减快 |
| --- | ---: | ---: | ---: |
| DMA-BUF READ START | 38.032 | 71.751 | +33.719 |
| DMA-BUF READ END | 36.827 | 69.177 | +32.350 |
| **READ 合计** | **74.859** | **140.928** | **+66.069** |
| `FlushSbmData` 调用 | 7.823 | 15.033 | +7.210 |
| 有效发布返回至成功 SDK 调用入口 | 114.132 | 97.957 | −16.175 |
| VE WAIT | 735.358 | 732.739 | −2.619 |

READ 是最大的已归因增量，占整窗差 **39.1%**。发布后的实际休眠为
113.971–114.109 ms／97.677–97.773 ms，计在发布后等待内。慢轮有
11 个 AU 的成功 SDK 调用早于 `addFramePic` 返回，复算按记录交集划分。
初次分账的余量相差 114.531 ms。用同一回包细分后，READ END 返回到
下一 `vaBeginPicture` 增加 **45.435 ms**，`vaEndPicture` 入口到
`FlushSbmData` 入口增加 **20.489 ms**，仍有 **39.806 ms** 差额留在
其余区间。

| 无探针顺序 | VA 尾速（fps） | 原装 OMX 尾速（fps） |
| --- | ---: | ---: |
| VA→OMX | 52.794 | 62.492 |
| OMX→VA | 51.323 | 62.962 |
| VA→OMX | 56.575 | 65.260 |
| 中位／最慢 | **52.794／51.323** | **62.962／62.492** |

九轮各完整消费 120 帧，尾窗源 PTS、自然 EOS 和每轮 IRQ `+120/+0`
通过。无探针 VA 三轮低于 UHD60。采集和复算退出 0，51 份证据 SHA
通过，末 IRQ `25752/0`，两路 VE 已挂起且引用为零，暂存已清退。
逐 AU 数据、墙钟和末次 `avgfps @帧数` 见
`.qa/hevc-main8-readonly-default/diagnose/hil-main8-tail-diagnose/` 的
`diag-account.json`、`timing-summary.json` 和 `independent-check.log`。

##### Main8 普通包 READ 调度分账

沿用普通只读包、同源 UHD60、原 `--tail` 管线和 CPU 0–7。在 163 双锁内
用同进程 `observe-sched.so` 采六轮自然调度，按 `CLOCK_MONOTONIC` 将
每线程 `PERF_RECORD_SWITCH` 与同一个完整 DMA-BUF 上的 READ 和 VA 事件
对齐。尾窗每轮覆盖帧 60–119 的 60 对 READ 及到下一 AU 的 Begin。
离核按切出 CPU 归属。抢占按 perf 标志核对。
[内核 perf 标记定义](https://lore.kernel.org/lkml/20180420143227.16030-3-acme@kernel.org/)

上一批的 +66.069／+45.435 ms 为墙钟记录。本批最快 `diag-6`
为 1,060.247 ms，最慢 `diag-3` 为 1,195.542 ms，尾窗差 **135.295 ms**。

| 区间（ms） | 快／慢墙钟 | 增量 | 在核增量 | 离核增量 |
| --- | ---: | ---: | ---: | ---: |
| READ START／END | 70.216／122.569 | **+52.353** | **+52.122** | +0.231 |
| READ END 返回至下一 `vaBeginPicture` | 46.188／78.280 | **+32.092** | **+31.374** | +0.718 |

| CPU | READ 在核快／慢（ms） | READ 离核快／慢（ms） | READ END 至 Begin 在核快／慢（ms） | 该间隔离核快／慢（ms） |
| --- | ---: | ---: | ---: | ---: |
| CPU 0 | 0／65.718 | 0／0 | 0／42.203 | 0／0 |
| CPU 6 | 32.007／56.508 | 0／0.343 | 22.678／35.299 | 0／0.778 |
| CPU 7 | 38.096／0 | 0.113／0 | 23.450／0 | 0.060／0 |

快慢两轮在上述区间的非零记录落在这三个 CPU。17 个同序号 AU 的两次
READ 都在单一 CPU 上完成且无离核。快轮在 CPU 6／7 平均 **1.284 ms**，
慢轮在 CPU 0 平均 **3.615 ms**。

READ END 至下一 Begin 的增量中，`munmap` 墙钟增加 **8.429 ms**，其中
在核增加 **8.489 ms**。`vaDestroyImage` 本身只增加 **0.025 ms**。
图像销毁返回至下一 Begin 增加 **23.427 ms**，其中 **22.649 ms**
在核、**0.778 ms** 离核。两段分账的离核记录均为抢占。

六轮各消费 120 帧、自然 EOS，源尾窗 PTS 和 IRQ `+120/+0` 通过。
采集和复算退出 0，核对 360 对整对象 READ、3,336 条调度切换和 60 份
回包 SHA，perf 无丢样。尾 IRQ `26472/0`，两路 VE 已挂起且引用为零，
暂存已清退。证据见
`.qa/hevc-main8-readonly-default/diagnose/sched/hil-main8-readonly-sched/`
的 `sched-account.json`、`independent-check.log` 和 `board.log`。

##### Main8 在普通包上的只读 VMA 复用 A/B

在普通只读包基线上构建隔离候选 `0.1.0-16~main8-readimage-readmap1`。
同一 DMA-BUF 的旧图经 SDK 和显示两侧归还，身份和布局核对通过，
实际重新绑定且完成当前 AU 后，才复用只读 VMA。每次读取执行整对象
READ START／END。`LIBVA_CEDARC_HEVC_MAIN8_READ_MAP_REUSE=1` 开启。
终止沿 libva 2.22 的卸载顺序，先尽力清理映射、上下文和 fd，再返回状态。
宿主提交回归 14/14，`make deb` 和 ABI 核验退出 0。主包 SHA-256
为 `af63bd073caf29694f13b3ffd6a947ed4246c29031f47ab57caf6c8c4d897fce`。

163 双锁内，开启臂用原版 FFmpeg 核对同源 UHD60 的 **120/120** 个
当前 AU、可见 NV12、源 PTS 和自然 EOF。GstVA 的两臂探针各通过
120/120 帧可见像素、PTS 和布局验证，均完整消费 1,504,051,200 B。

| 双读探针 | READ START／END | `mmap64`／`munmap` | 双侧归还后跨 AU 复用 | 退出时存活 VMA |
| --- | ---: | ---: | ---: | ---: |
| 关闭 | 240／240 | 240／240 | 0 | 0 |
| 开启 | 240／240 | 129／129 | **111** | 0 |

每个 READ 对均覆盖 12,533,760 B 的同一对象。首批探针门禁误将
读取次数等同于帧数，关闭臂 120 帧通过后退出 75。该批暂存经双锁
复核清退，IRQ 保持 `26712/0`。按每帧两对 READ 修正门禁后，
使用同一主包重跑。

同批用发行版解析库、CPU 0–7 和原无探针管线测三对，尾窗为第
60 至 120 张交付的间隔。

| 顺序 | 关闭尾速（fps） | 开启尾速（fps） | 开启减关闭尾窗（ms） |
| --- | ---: | ---: | ---: |
| 关→开 | 52.185 | 53.995 | −38.553 |
| 开→关 | 52.027 | 49.439 | +60.367 |
| 关→开 | 56.703 | 57.062 | −6.665 |
| 中位／最慢 | **52.185／52.027** | **53.995／49.439** | |

正式六轮均完整消费 120 帧并自然 EOS，开启臂三轮均低于 UHD60。
采集和复算退出 0，69 份回包 SHA 通过，九轮 IRQ 各 `+120/+0`，
末 `27792/0`，两路 VE 运行时挂起、引用为零，暂存已清退。
构建和两臂原始证据见 `.qa/hevc-main8-readonly-default/readmap-ab/`。
`hil-readmap-ab-r2/` 的 `independent-check.log` 保留每轮墙钟、
末次 `avgfps @帧数`、READ 和复用计数，`timing-summary.json` 保留三对数据。

##### Main8 VMA 复用两臂的同 AU 调度分账

沿用隔离包 `af63bd07…`、同源 UHD60、原 `--tail` 管线和 CPU 0–7。
在 163 双锁内用 `observe-sched.so` 同钟记录 READ、实际 VMA 调用和调度
切换。同一序号的帧 60–119 各有一对完整 12,533,760 B 对象的 READ。

| 调度采集顺序 | 关闭尾窗（ms） | 开启尾窗（ms） | 开启减关闭（ms） |
| --- | ---: | ---: | ---: |
| `off-1`→`on-1` | 1,068.846 | 1,131.722 | +62.876 |
| `on-2`→`off-2` | 1,051.417 | 1,037.534 | −13.884 |
| `off-3`→`on-3` | 1,073.140 | 1,131.891 | +58.752 |

开启臂最慢为 `on-3`。对比同对 `off-3`，整窗在核增加 **55.598 ms**，
离核增加 **3.154 ms**。下表各时段互不重叠。

| 阶段（ms） | 墙钟增量 | 在核增量 | 离核增量 |
| --- | ---: | ---: | ---: |
| 完整 DMA-BUF READ START／END | **+40.744** | +39.757 | +0.986 |
| `mmap64` | −28.729 | −28.729 | 0 |
| `munmap` | −8.123 | −7.345 | −0.779 |
| READ END 到下一 Begin，扣除 VMA 调用 | +20.630 | +19.366 | +1.264 |
| `FlushSbmData` | +3.404 | +3.404 | 0 |
| 有效发布返回到成功 SDK 调用入口 | +6.523 | +0.685 | +5.838 |
| VE WAIT | +0.075 | +0.577 | −0.502 |
| `vaEndPicture` 其余段 | +18.442 | +23.801 | −5.359 |
| 其余 | +5.786 | +4.081 | +1.705 |

`off-3` 的 READ 在核时间 75.159 ms 全部在 CPU 6／7。`on-3` 的 READ
在核时间中，CPU 0／1／2／5 占 **71.672 ms**，CPU 6／7 占 43.244 ms。
两臂均在 CPU 7 执行 READ 的 16 个同序号 AU，在核合计减少 2.004 ms。
尾窗内实际 `mmap64`／`munmap` 从 60／60 次降至 2／2 次，合计减少
**36.853 ms**。继续拆分其余区间，图像销毁返回到下一 Begin 的在核时间
增加 19.336 ms，End 入口到 `FlushSbmData` 入口的在核时间增加 11.549 ms。

六轮各完整消费 120 帧，源尾窗 PTS、自然 EOS 和 IRQ `+120/+0` 通过。
采集与复算退出 0，按 360 对 READ、3,770 条无丢样调度切换和 62 份
回包 SHA 核对。末 IRQ `28512/0`，两路 VE 已挂起、引用为零，暂存已清退。
逐 AU 和独立复算见 `.qa/hevc-main8-readonly-default/readmap-ab/sched/`
下 `hil-readmap-ab-sched/` 的 `ab-sched-account.json` 和 `independent-check.log`。

##### Main8 固定 CPU 6 的 VMA 复用 A/B

沿用隔离包 `af63bd07…`、同源 UHD60 和原 `--tail` 管线。在普通 anchor
的调度观察器中复用既有 AU60 绑核代码。在 AU 60 的 `vaBeginPicture`
入口前将解码线程固定到 CPU 6（Cortex-A76）。六轮的主线程和 SBM 发布
线程在绑核点均为掩码 `0xff`。从 AU 60 Begin 到 `t120` 的调度记录中，
解码线程只在 CPU 6 驻留，迁核为零。

在 163 双锁内交错关→开、开→关、关→开。两臂每轮覆盖帧 60–119 的
60 对完整 12,533,760 B 对象 READ，逐一配对到下一 AU 的 Begin。尾窗内
`mmap64`／`munmap` 每轮由 60／60 次降至 2／2 次。

| 顺序 | 关闭尾窗（ms） | 开启尾窗（ms） | 开启减关闭（ms） |
| --- | ---: | ---: | ---: |
| 关→开 | 1,090.090 | 1,015.877 | −74.214 |
| 开→关 | 1,068.572 | 1,019.640 | −48.932 |
| 关→开 | 1,101.612 | 1,033.174 | −68.438 |

| 尾窗开减关（ms） | 第一对 | 第二对 | 第三对 |
| --- | ---: | ---: | ---: |
| 整对象 READ START／END | −6.698 | −5.302 | −3.898 |
| `mmap64` | −31.730 | −29.295 | −34.150 |
| `munmap` | −8.537 | −7.378 | −9.282 |
| READ END 至下一 `vaBeginPicture` | −15.431 | −8.394 | −11.126 |
| READ END 至下一 `vaBeginPicture`，扣除 VMA 调用 | −6.541 | −0.606 | −1.701 |

映射调用合计减少 40.267／36.673／43.432 ms。READ END 到 Begin 的
总段包含落在其中的映射调用。三对中同序号 AU 的完整 READ 变短数
为 31／34／32 个。整窗在核减少 58.577／46.686／49.165 ms，离核
减少 15.636／2.246／19.274 ms。

六轮均完整消费 120 帧、1,504,051,200 B，源尾窗 PTS、自然 EOS 和
IRQ `+120/+0` 通过。采集与复算退出 0，360 对整对象 READ、3,462 条
无丢样切换和 63 份回包 SHA 通过。尾 IRQ `29232/0`，两路 VE 已挂起
且引用为零，暂存已清退。初次离线复算将附加的 `tail_cpus` 与原 pin
字段合并比较而误拒。分别核对两份证据后用原回包重算通过。
逐 AU 分账和独立复算见
`.qa/hevc-main8-readonly-default/readmap-ab/sched/cpu6/hil-readmap-ab-cpu6/`。

##### Main8 仅固定 CPU 6 的 VMA 复用尾速

在 163 双锁内沿用隔离包 `af63bd07…`、同源 UHD60 和原 `--tail` 管线。
子进程只加载已有的 `va-thread-pin.so`（SHA-256 `64116dbe…`）。六轮均从
CPU 0–7 启动，在 AU 60 的 `vaBeginPicture` 前将解码线程固定到 CPU 6。
AU 60 和 AU 120 的亲和性与 `sched_getcpu()` 均通过，主线程掩码为 `0xff`。
按 `60 / (t120 − t60)` 计算尾速。

| 顺序 | 关闭尾速（fps） | 开启尾速（fps） | 开启减关闭尾窗（ms） |
| --- | ---: | ---: | ---: |
| 关→开 | 55.477 | 58.145 | −49.636 |
| 开→关 | 54.124 | 60.477 | −116.453 |
| 关→开 | 55.979 | 57.697 | −31.912 |
| 中位／最慢 | **55.477／54.124** | **58.145／57.697** | |

关闭和开启两臂分别有 0/3 和 1/3 轮达到 60 fps。开启最慢轮 `on-3`
尾窗为 1,039.920 ms，距 1,000 ms 门槛差 39.920 ms。该轮进程墙钟
为 4.717 s，主入口至管线完成 NULL 状态共 2.358 s。

六轮各消费 120 帧、1,504,051,200 B，源尾窗 PTS、自然 EOS 和 IRQ `+120/+0`
通过。采集与复算退出 0，39 份回包 SHA 核对通过。尾 IRQ `29952/0`，两路
VE 已挂起且引用为零，暂存已清退。各轮原始交付时戳、进程墙钟和末次
`avgfps @帧数` 见 `.qa/hevc-main8-readonly-default/readmap-ab/pin-only/`
下 `hil-readmap-ab-pin-only/` 的 `timing-summary.json` 和 `independent-check.log`。

##### Main8 固定 CPU 6 的复用开启臂快慢轮分账

复用开启的调度采样中，`on-1` 尾窗为 1,015.877 ms，`on-3` 为 1,033.174 ms。
对齐同一 CPU 6 上的 AU 61–120 和前一帧的 READ，按原始调用边界复算。

| 区间 | 快轮 `on-1`（ms） | 慢轮 `on-3`（ms） | 慢减快（ms） |
| --- | ---: | ---: | ---: |
| 尾窗 | 1,015.877 | 1,033.174 | +17.297 |
| `vaEndPicture` | 891.634 | 902.567 | +10.933 |
| 其中 `NO_BITSTREAM` 后的实际 2 ms 休眠 | 110.895 | 125.575 | **+14.680** |
| 整对象 READ START／END | 72.854 | 76.952 | +4.098 |
| READ END 至下一 Begin | 38.814 | 41.821 | +3.006 |
| 其中 `vaDestroyImage` 返回至下一 Begin | 38.501 | 41.448 | **+2.947** |

首调返回 `NO_BITSTREAM` 的次数为 51／60，VE WAIT 合计缩短 4.893 ms。
发布返回到成功 SDK 入口增加 8.142 ms，End 余段增加 7.338 ms，其中
6.494 ms 为发布前已经开始的休眠。`vaEndPicture` 入口到 `FlushSbmData`
入口只增加 0.624 ms。三轮各 59 个 P 帧的有效发布在 `FlushSbmData`
返回后最多 208.584／254.334／321.834 µs。逐 AU 平账和 63 份回包 SHA
通过独立复核，见 `sched/cpu6/hil-readmap-ab-cpu6/on-fast-slow-check.log`。

##### Main8 十秒素材的首调延时 A/B

固定源的 2 秒 HEVC 压缩流无损拼接五遍。新片为 3840×2160p60、10 秒、
600 帧（10 I＋590 P），平均净荷 95.634 Mbps，1 秒滑窗峰值 99.146 Mbps。
600 个视频包的 SHA 逐一匹配原片，严格软解生成 600 张可见 NV12 的参考 SHA。
长片 SHA-256 为 `5660aacf7b5de66844e3f1f2bf7c8e4ba30c22af05022b88b10eb7f653a9906d`。

从头解码，`filesink` 消费全部 600 张后自然 EOS。记录第 300 张和第 600 张
抵达 `filesink` 的时间戳，分别对应源 PTS 4.983333333 s 和 9.983333333 s。
前 300 张用于预热，尾速按 `300 / (t600 − t300)` 计算。固定包、片源和
原 `--tail` 管线，两臂从 AU 300 起只将解码线程绑定到 CPU 6，并保持 VMA
复用开启。隔离包 `defer350us1` 在已验 UHD length4 单末片 P 的成功入队后，
首次常规解码前试加一次 350 µs 休眠。

首批 600 帧功能门与长尾窗计时通过，七个进程都漏设
`LIBVA_CEDARC_HEVC_MAIN8_LENGTH4_P_SPANS=1`。首调延时依赖该路径，
这批数据用于核对十秒计时口径。正式配对在两臂启用分段送包，由功能门
逐 AU 核对首个 SDK 调用前的 350 µs 休眠。

原版 `/usr/bin/ffmpeg` 在开启臂通过 **600/600** 个当前 AU、可见 NV12
像素、源 PTS、同对象双侧归还和自然 EOF。590 个 P 各执行一次同次
`vaEndPicture` 内、首个 SDK 调用前的休眠，且首次 SDK 调用均返回 `1`。
10 个 IDR 的新增休眠计数为 0。请求 350 µs，实际最短／中位／最长为
397.793／435.502／803.586 µs。审计记录 6,044 条，丢样 0。

| 顺序 | 延时关闭尾速（fps） | 延时开启尾速（fps） | 开启减关闭尾窗（ms） |
| --- | ---: | ---: | ---: |
| 关→开 | 58.592 | 64.418 | −463.056 |
| 开→关 | 58.557 | 65.105 | −515.272 |
| 关→开 | 58.283 | 64.587 | −502.443 |
| 中位／最慢 | **58.557／58.283** | **64.587／64.418** | |
| 达到 60 fps | 0/3 | **3/3** | |

六轮各消费 600 帧、7,520,256,000 B，核对绑核、源尾窗 PTS、自然
EOS／NULL 和 IRQ `+600/+0`。采集与复算退出 0，54 份回包 SHA 匹配。
末 IRQ `38352/0`，两路 VE 运行时挂起、引用为零，暂存已清退。
该成绩对应 CPU 6 绑核的隔离候选。[同片原装 OMX 配对](#main8-候选-va-与原装-omx-的十秒配对)
入口与实测证据见
`.qa/hevc-main8-readonly-default/readmap-ab/first-decode-delay/ten-second/` 的
`media/prepare.py`、`run.py` 及 `hil-first-decode-delay-10s-spans/`。
该批 `independent-check.log` 保留各轮尾窗、进程墙钟和末次 `avgfps @帧数`。

##### Main8 候选 VA 与原装 OMX 的十秒配对

沿用十秒 Main8 UHD60 片源，以 `300 / (t600 − t300)` 计算后五秒尾速。
两路使用同一计时器和 `fpsdisplaysink → filesink location=/dev/null sync=false`，
逐帧记录源 PTS，时钟只在第 300 和第 600 张抵达时采样。
两个进程的初始掩码均为 CPU 0–7。候选 VA 沿用 AU 300 起仅解码线程固定
CPU 6 的条件，启用分段送包、VMA 复用和首调延时。原装 OMX 走系统
`omxhevcvideodec` 和 `libOmxVdec.so`，由系统在 CPU 0–7 调度。

VA 的可见输出为 3840×2160 NV12。OMX 的 YV12 分配尺寸为 3840×2176，
可见区域为 3840×2160。在同 boot 和运行库下复用 VA 的原版 FFmpeg
600/600 帧功能凭证。本批 OMX 逐帧可见像素 SHA、原始和流 PTS 均与
软件参考一致，共 600/600 帧。功能检查通过后交错计时。

| 顺序 | VA 尾速（fps） | 原装 OMX 尾速（fps） | VA 减 OMX 尾窗（ms） |
| --- | ---: | ---: | ---: |
| VA→OMX | 64.958 | 63.493 | −106.527 |
| OMX→VA | 64.923 | 64.362 | −40.293 |
| VA→OMX | 64.555 | 63.796 | −55.255 |
| 中位／最慢 | **64.923／64.555** | **63.796／63.493** | |

两路各 3/3 轮达到 60 fps。按原始时戳复算，VA 最慢轮比原装 OMX
最慢轮高 **1.061 fps**。六轮各写入 7,520,256,000 B，600 个源 PTS
逐帧一致，均为自然 EOS 并回到 NULL。功能和计时各轮 VE0／VE2 IRQ
均为 `+600/+0`。采集和复算退出 0，48 份回包 SHA 匹配。末 IRQ
`42552/0`，两路 VE 运行时挂起、引用为零，暂存已清退。
原始记录、进程墙钟和末次 `avgfps @帧数` 见
`.qa/hevc-main8-readonly-default/readmap-ab/first-decode-delay/ten-second/va-omx/hil-main8-va-omx-10s/`
下的 `timing-summary.json` 与 `independent-check.log`。

##### Main8 默认调度的十秒 VA 与 OMX 配对

沿用同一十秒片源、隔离包、计时器和 `filesink` 路径。VA 与原装 OMX 的
进程和解码线程均由系统在 CPU 0–7 的继承掩码内调度。候选 VA 启用
分段送包、VMA 复用和首调延时。两路沿用已有的 600 帧功能凭证。
尾速按 `300 / (t600 − t300)` 计算，逐轮核对全部 600 张的源 PTS。

| 顺序 | VA 尾速（fps） | 原装 OMX 尾速（fps） | VA 减 OMX 尾窗（ms） |
| --- | ---: | ---: | ---: |
| VA→OMX | 64.675 | 63.344 | −97.493 |
| OMX→VA | 62.062 | 62.322 | +20.116 |
| VA→OMX | 60.314 | 64.334 | +310.754 |
| 中位／最慢 | **62.062／60.314** | **63.344／62.322** | |

两路各 3/3 轮达到 60 fps。VA 最慢尾窗为 4,973.935 ms，离五秒上限
还有 26.065 ms。按原始时戳计算，VA 最慢轮比原装 OMX 最慢轮低
**2.007 fps**。

六轮各消费 600 帧、7,520,256,000 B，逐帧源 PTS、自然 EOS／NULL
和 IRQ `+600/+0` 均通过。采集和独立复算退出 0，44 份回包 SHA 匹配。
末 IRQ `46152/0`，两路 VE 运行时挂起、引用为零，暂存已清退。
入口为上一批 `va-omx/run.py` 的 `--default-affinity`。同目录
`hil-main8-va-omx-10s-default/` 的 `timing-summary.json` 和
`independent-check.log` 保留原始时戳、各轮墙钟和末次 `avgfps @帧数`。

##### Main8 默认调度十秒快慢轮分账

沿用上述默认调度的 VA 包、片源和 `filesink` 管线采集三轮追迹。按后五秒
尾窗选择最快 `diag-3` 与最慢 `diag-2`。两轮按同序号 AU 301–600 及
前一帧的整对象 READ 配对。

| 诊断轮 | 尾窗（ms） | CPU 0–5 在核（ms） | CPU 6–7 在核（ms） | 离核（ms） | 迁核次数 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `diag-1` | 5,017.103 | 553.367 | 593.643 | 3,870.093 | 54 |
| `diag-2` | 5,495.250 | 1,428.947 | 156.808 | 3,909.495 | 75 |
| `diag-3` | 4,999.948 | 538.180 | 597.824 | 3,863.944 | 31 |

最慢轮的尾窗增加 **495.302 ms**，其中在核 **+449.751 ms**，离核
**+45.551 ms**。解码线程在 Cortex-A55 的在核占比由 47.4% 升到 90.1%。

| 慢轮减快轮 | 墙钟（ms） | 在核（ms） | 离核（ms） |
| --- | ---: | ---: | ---: |
| 整对象 READ START／END | **+200.888** | +199.898 | +0.989 |
| READ END 至下一次 `vaBeginPicture` | **+114.505** | +110.611 | +3.894 |
| `vaEndPicture` | +152.216 | +112.040 | +40.176 |
| 其余 | +27.694 | +27.202 | +0.492 |

两轮各有 300 对 12,533,760 B 的 READ。整对 READ 从快轮的 A76 变为
慢轮的 A55 且两轮均无离核的同序号样本有 **153** 对，合计增加
**188.733 ms**。READ END 至 Begin 的增加中，**113.508 ms** 落在
`vaDestroyImage` 返回后。

End 内 295 个 P 均有一次首调前 350 µs 休眠，首次 SDK 均返回 `1`。
这些休眠实际共 139.045 → 151.079 ms。空读后的 2 ms 重试由 5 次降至
3 次，耗时 10.468 → 6.307 ms，均来自 IDR。VE WAIT 增加 35.597 ms，
其中离核增加 33.032 ms。上述 End 内区间计入 End 总段。

三轮各完整消费 600 帧，逐帧源 PTS、自然 EOS／NULL 和 IRQ `+600/+0`
均通过。采集与两种复算退出 0，核对 900 对尾窗 READ、7,949 条零丢样切换和
38 份回包 SHA。尾 IRQ `47952/0`，两路 VE 已挂起、引用为零，暂存已清退。
逐 AU 与原始记录见十秒 `va-omx/` 下 `sched/hil-main8-default-sched-10s/`
的 `default-sched-account.json` 和 `independent-check.log`。

##### Main8 uclamp.min 准入

163 在运行的 `6.6.98-16+edid1+dmabatch1-aw2511` 从 `/proc/config.gz`
读到 `# CONFIG_UCLAMP_TASK is not set`。板端对应 `/boot/config-*` 的
SHA-256 与该 arm64 内核包内的配置文件一致。CPU 0–5 的调度容量为 385，
CPU 6–7 为 1024，两簇 governor 均为 `ondemand`。

在控制机和板端双锁内，UID 1000 的临时普通线程以 CPU 0–7 继承掩码测试
56 B `sched_attr`。只保持策略和参数的控制调用返回 0，附带
`SCHED_FLAG_UTIL_CLAMP_MIN` 请求 `uclamp.min=512` 时返回
`-1`、`errno=95`（`EOPNOTSUPP`）。`sched_getattr` 读回的 min 为
`0 → 0`。该版内核在 `CONFIG_UCLAMP_TASK` 关闭时，`uclamp_validate()`
直接返回 `-EOPNOTSUPP`。

旧内核探针退出 0，临时线程退出，IRQ 保持 `47952/0`，两路 VE 引用均为零。
证据见十秒 `va-omx/uclamp/` 的 `probe.py`、`hil-probe.log` 和 `hil-probe.rc`。

在同一 `dmabatch1` 源码树构建 `6.6.98-16+edid1+dmabatch1+uclamp1-aw2511`。
`make deb` 退出 0。与原内核包对比，配置差异为 `CONFIG_UCLAMP_TASK=y`
及其从属配置的默认值。已安装 image 与
headers，目标 release 的三个 DKMS 模块验证通过。163 从 extlinux `l2`
进入新内核，`l1` 可回退至 `dmabatch1`。新 boot 为
`78c84a0f-c58d-4266-9384-d9809f1ddff4`。

两簇运行 `ondemand`。UID 1000 临时线程继承 CPU 0–7，请求
`uclamp.min=512` 返回 0。`sched_getattr` 与 `/proc/thread-self/sched`
均确认 min 为 512，线程退出后 VE IRQ 保持 `0/0`。内核包、配置对比及启动
日志见 `.qa/a733-dma-batch/kernel/` 的 `uclamp1-packages-verified.log`
和 `uclamp1-install.log`。

##### Main8 uclamp.min 的十秒复测

在 `uclamp1` 同一 boot 中，沿用十秒 Main8 UHD60 片源、候选 VA 包和
`filesink` 管线。两臂从 AU 300 起只对 VA 解码线程请求 `uclamp.min=0/512`。
AU 300 与 600 的实际有效值均与请求相同，解码线程和主线程的 CPU 掩码均为
`0xff`。驻留与 READ 诊断按关→开、开→关、关→开交错。在同序号 AU 的
300 对 READ START／END 中核对整对象、方向及调用线程。

| 配对 | A55 在核占比（0 → 512） | READ 墙钟（0 → 512，ms） | READ 差额（ms） |
| --- | ---: | ---: | ---: |
| 1 | 81.091% → 0.089% | 670.718 → 350.370 | −320.348 |
| 2 | 47.392% → 0% | 491.025 → 340.116 | −150.910 |
| 3 | 39.797% → 0% | 484.145 → 374.051 | −110.094 |

512 臂的 READ 在核时间全部落在 A76。诊断尾窗分别缩短
759.045／365.949／245.873 ms，两臂的尾窗 2 ms 重试休眠各为 5 次。
独立复核了 1,800 对尾窗 READ 和 15,460 条零丢样调度切换。

同批交错计时使用 VA `uclamp.min=512` 和原装 `omxhevcvideodec`。
VA 只加载设置钳制值的包装器，按 `300 / (t600 − t300)` 复算。

| 顺序 | VA 尾速（fps） | OMX 尾速（fps） | VA 减 OMX 尾窗（ms） |
| --- | ---: | ---: | ---: |
| VA→OMX | 65.297 | 64.869 | −30.278 |
| OMX→VA | 64.881 | 64.287 | −42.709 |
| VA→OMX | 64.994 | 64.039 | −68.777 |
| 中位／最慢 | **64.994／64.881** | **64.287／64.039** | |

两路各 3/3 达 60 fps，VA 最慢轮比 OMX 最慢轮高 **0.842 fps**。
诊断和计时各六轮，每轮消费 600 帧、7,520,256,000 B，逐帧源 PTS、
自然 EOS／NULL 和 IRQ `+600/+0` 均通过。采集与复算退出 0，诊断
64 份和计时 46 份回包 SHA 匹配。末 IRQ `7200/0`，两路 VE 运行时
挂起、引用为零，私有暂存已清退。结果见十秒 `va-omx/uclamp/` 下
`hil-main8-uclamp-10s/` 中的 `uclamp-account.json`、`timing-summary.json`
和 `independent-check.log`。

##### Main8 CPU 2 与 CPU 6 固定解码线程复测

163 双锁内用 `firstread1` 主包和同一 3840×2160p60 片源，沿用原 GStreamer `--tail`
管线。三对按 2→6、6→2、2→6 执行，使用同一 `dmabatch1` boot 和 SDDM 实例
（PID 90530）。每轮以 CPU 0–7 启动，在 AU 60 进入 `vaBeginPicture` 前绑定调用线程。
同点核对主线程和 SBM 发布线程的掩码均为 `0xff`，每轮的调度记录证实解码线程
在整个 `[t60,t120)` 只在目标 CPU 上运行。READ 按窗内 AU 60–119 配对。

| 配对顺序 | CPU 2 尾窗（ms / fps） | CPU 6 尾窗（ms / fps） | 尾窗墙钟差（ms） | READ START 在核差（ms） | READ END 在核差（ms） |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2→6 | 1,090.530 / 55.019 | 936.904 / 64.041 | +153.626 | +37.558 | +34.685 |
| 6→2 | 1,110.503 / 54.030 | 902.601 / 66.475 | +207.902 | +43.497 | +40.241 |
| 2→6 | 1,087.070 / 55.194 | 911.654 / 65.814 | +175.416 | +39.010 | +35.647 |

各差值均为 CPU 2 减 CPU 6。三对的 READ 同步在核合计分别多 **72.243、83.737、
74.657 ms**。READ 墙钟分别多 65.884、83.916、75.577 ms，占各对尾窗墙钟增量的
**40.36%–43.08%**。各对在 CPU 2 上单次在核时间更长的 AU 数分别为 START
55、54、58 个，END 55、54、57 个。诊断尾速的中位／最慢为 CPU 2 **55.019／54.030 fps**、
CPU 6 **65.814／64.041 fps**。

六轮各交付 120 帧，尾窗源 PTS、自然 EOS／NULL 和 VE0／VE2 IRQ `+120/+0` 通过。
采集和复算退出 0，73 份回包证据 SHA、3,370 条调度切换及尾窗 720 次 READ ioctl
通过独立复核。尾 IRQ `7680/0`，设备引用为 0，私有 SDK 和板端暂存已清退。
原始交付时戳、全程墙钟、末次 `avgfps` 与帧数、逐 AU 分账见
`.qa/hevc-main8-first-read/diagnose/cpu-pair/hil-cpu-pair/`。

##### Main8 CPU 2 与 CPU 6 的非 READ 分账

复用固定线程的六轮审计回包，按相邻 `vaBeginPicture` 入口对齐同序号 AU，并以
`[t60,t120)` 裁剪 AU 60 和 AU 120。`vaEndPicture` 内按原提交标记、FBM 和 VE 等待
分账，返回后按图像派生、映射、解映射及销毁的实测区间分账。READ START／END 在
原位置单列。对照列用同一方法细分此前默认 CPU 0–7 定点采集的最慢 `diag-4`
与最快 `diag-2`。

| 尾窗在核增量（ms） | CPU 2 减 CPU 6 第 1 对 | 第 2 对 | 第 3 对 | 默认掩码慢减快 |
| --- | ---: | ---: | ---: | ---: |
| VA Begin 至 End 余段 | +47.904 | +54.409 | +43.151 | +44.610 |
| 其中 AU 组装 | +9.889 | +11.611 | +10.035 | +8.709 |
| 其中 SBM 入环拷贝 | +3.682 | +4.348 | +3.914 | +3.406 |
| 其中 `FlushSbmData` | +6.523 | +8.064 | +7.157 | +6.183 |
| `WAIT_VE_DE` | +1.239 | +1.314 | +1.298 | +1.124 |
| 非 READ 管线余段 | +49.216 | +51.735 | +46.245 | +42.091 |
| 其中 `vaDestroyImage` 返回至下次 `vaBeginPicture` | **+40.899** | **+42.168** | **+37.811** | **+34.402** |

销毁至下次提交是最大的非 READ 单段。默认掩码快慢轮的在核时间为
**35.296／69.699 ms**，55／60 个同序号区间在慢轮更长。该段覆盖上一图读回收尾
至下一次 VA 提交之间的处理，现有时戳落在这两个 VA 调用边界。三对 VE 等待
墙钟分别多 8.932、22.511、13.555 ms，其中离核多 7.693、21.197、12.258 ms。

在有独立标记的驱动提交步骤中，AU 组装在核增量最大。默认掩码的 +8.709 ms 中
有 **8.500 ms** 来自 59 个参数集缓存命中的 P。该诊断量定位到缓存命中路径的
组装阶段，可削减的时间需在阶段内进一步验证。

复算和独立核对退出 0。六轮 366 个首尾裁剪的 AU 窗口逐项守恒，73 份绑核回包及
80 份默认掩码回包的证据 SHA 相符。逐 AU 区间及调度分账见
`.qa/hevc-main8-first-read/diagnose/cpu-pair/hil-cpu-pair/non-read-account.json`。

##### Main8 默认掩码下销毁至下一次 VA Begin 的定点计时

在 163 双锁内沿用 `firstread1` 主包、同片、原 `gst-native --tail` 和默认 CPU 0–7
掩码采六轮，批内使用同一 boot 与 SDDM 实例（PID 103170）。以 `CLOCK_MONOTONIC`
记录 `h265parse` 链入口和返回、解析器输出、`vah265dec` 输入、`filesink` 链入口
和返回及链内的 `writev`。按源 PTS 与 VA 线程配对，在 `[t60,t120)` 内细分 AU 60–119
的 `vaDestroyImage` 返回至下一次 `vaBeginPicture` 入口。

本批按尾窗墙钟取最快 `diag-1` 和最慢 `diag-6`，尾速为 59.848／57.363 fps。
两轮该区间在核分别为 52.089／64.587 ms，差 **12.498 ms**。

| 区间 | 慢减快在核时间（ms） |
| --- | ---: |
| `filesink` 链末段 | +0.138 |
| `filesink` 返回至上一帧解析链返回 | +0.675 |
| 上一帧解析链返回至下一帧解析链入口 | +3.462 |
| 下一帧解析链入口至解析器输出 | +2.712 |
| 解析器输出至解码器输入 | +0.204 |
| 解码器输入至下一次 `vaBeginPicture` 入口 | **+5.308** |

每轮 120 次 `writev` 的返回字节合计与 `filesink` 的 1,504,051,200 B 相符，
均在同帧 `vaDestroyImage` 入口之前完成。按整个区间在核时间落在单一 CPU 的同序号
AU 配对，相对 CPU 6／7，CPU 4 的 33 个配对在解码输入至 VA Begin 平均多 129.160 µs，
两次解析链之间多 128.568 µs。CPU 0 的 27 个配对相应多 108.116／171.332 µs。
历史 **34.402 ms** 为此前默认掩码批次的整段在核差，细分时间来自本批。

六轮各交付 120 帧，源 PTS、自然 EOS／NULL、VE0／VE2 IRQ `+120/+0` 均通过。
采集与复算退出 0。独立复核 360 个间隙、720 次写调用、4,280 条调度切换和
79 份回包证据 SHA。尾 IRQ `9120/0`，设备引用为 0，私有 SDK 及暂存已清退。
原始时戳和分账见 `.qa/hevc-main8-first-read/diagnose/pipeline-probes/hil-pipeline-probes/`。

##### Main8 vah265dec 提交前的定点计时

163 双锁内沿用 `firstread1` 主包、同片、原 `gst-native --tail` 和默认 CPU 0–7 掩码。
六轮使用同一 boot 和 SDDM 实例（PID 105231）。管线实际加载与系统成品同 SHA 的
私有 `libgstva.so`，Build ID 为 `959464347c8984cbb1fb63b559788d2119fcacc5`。
八个探测位点按成品的可执行文件偏移、指令字节和实见映射核对。

按源 PTS 和 VA 调用线程配对 AU 61–120，逐 AU 取 `vah265dec` 输入至
`vaBeginPicture` 入口并按调度记录计算在核时间。本批按尾窗墙钟选最快 `diag-3`
和最慢 `diag-5`，尾速为 59.651／54.161 fps。

| 阶段 | 快轮在核（ms） | 慢轮在核（ms） | 慢减快（ms） |
| --- | ---: | ---: | ---: |
| 获取输出表面 `gst_video_decoder_allocate_output_buffer` | 0.889 | 1.753 | +0.864 |
| 枚举 DPB 并填 VA `ReferenceFrames` | 0.341 | 0.624 | +0.283 |
| 切片参数组装（含 L0／L1 索引转换） | 0.267 | 0.540 | +0.273 |
| 切片数据暂存 `_replace_previous_slice` | 2.416 | 5.157 | **+2.741** |
| 未细分区间和时间戳边缘 | 24.191 | 35.330 | +11.140 |
| **输入至 VA Begin 合计** | **28.104** | **43.405** | **+15.301** |

把剩余区间按实际探测边界复核，解码器输入至取面前的在核时间多 **7.442 ms**，
切片数据暂存返回至 VA Begin 多 **2.251 ms**。ftrace 时戳以 1 µs 打印，阶段分账
将边缘的量化区间保留在余段。表面、参考和切片参数三项的在核增量量化范围分别是
0.625–1.104、0.043–0.523、0.033–0.513 ms。

六轮各交付 120 帧，源 PTS、自然 EOS／NULL 和 VE0／VE2 IRQ `+120/+0` 通过。
360 个尾窗 AU 的各段时间守恒，独立核对 5,760 个探测事件、4,224 条调度切换及
89 份回包 SHA。采集与复算退出 0，尾 IRQ `9840/0`，探针、私有插件、SDK 和暂存
已清退。原始时戳及逐 AU 分账见 `.qa/hevc-main8-first-read/diagnose/va-prep/hil-va-prep/`。

##### Main8 libgstcodecs 取面前的分段计时

163 双锁内沿用 `firstread1` 主包、同片、原 `gst-native --tail` 和默认 CPU 0–7 掩码。
六轮使用同一 boot 和 SDDM 实例（PID 112576）。`libgstcodecs` 和 `libgstva`
均使用与系统成品同 SHA 的私有副本，并按命中指令地址分别核对实际映射。

按源 PTS 和 VA 线程配对 AU 61–120，从 `vah265dec` 输入到上一批采用的取面入口
记账。`libgstcodecs` 分别取 Annex B 首次与后续 `gst_h265_parser_identify_nalu`、
`gst_h265_parser_parse_slice_hdr`，以及图像分配、POC/RPS 和 DPB 准备至 `new_picture`
分派前的区间。ftrace 时戳以 1 µs 打印，边缘计入余段。

按整个尾窗墙钟选最快 `diag-5` 和最慢 `diag-6`，诊断尾速为 64.781／53.339 fps。

| 取面前阶段 | 快轮在核（ms） | 慢轮在核（ms） | 慢减快（ms） |
| --- | ---: | ---: | ---: |
| 首次 NAL 识别 | 12.977 | 26.531 | **+13.554** |
| 后续 NAL 识别（含终止检查） | 0.196 | 0.545 | +0.349 |
| 切片头解析 | 0.847 | 1.879 | +1.032 |
| 图像和 DPB 准备 | 1.827 | 3.618 | +1.791 |
| 余段与时间戳边缘 | 4.316 | 7.875 | +3.559 |
| **取面前合计** | **20.163** | **40.448** | **+20.285** |

两个 NAL 识别调用点合计增加 **13.903 ms**，占本批取面前在核增量的 **68.54%**。
首次识别在 49／60 个同序号 AU 上增加，59 个 P 的这一项合计多 **12.699 ms**。
历史 **7.442 ms** 为上一批同边界的整段在核差，细分阶段来自本批。

六轮各交付 120 帧，源 PTS、自然 EOS／NULL 和 VE0／VE2 IRQ `+120/+0` 通过。
360 个尾窗 AU 分账守恒，7,236 个探测事件、3,990 条调度切换及 89 份回包 SHA
通过独立复核。采集与复算退出 0，尾 IRQ `10560/0`，探针、私有库、SDK 和暂存
均已清退。见 `.qa/hevc-main8-first-read/diagnose/codec-prep/hil-codec-prep/`。

##### Main8 Annex B 起始码扫描候选

基于 Debian `gst-plugins-bad1.0 1.26.2-3+deb13u3` 构建进程私有的
`libgstcodecparsers-1.0.so.0`。H.265 Annex B 识别的两个扫描调用改用 AArch64
NEON 每轮检查 16 个候选位置，命中块和尾段由原扫描器定位首个匹配。与 Debian
原库的 940,944 次带保护页的识别调用结果一致，同源 128 个 NAL 和 120 个切片的
解析摘要一致。构建、ABI 检查和差分均退出 0。

163 双锁内，候选 VA 用同 `firstread1` 主包、同片和原 `gst-native` 逐帧比对
已验原版 FFmpeg 的可见 NV12。**120/120** 帧 SHA 和源 PTS 一致，自然 EOS／NULL
通过。通过功能门后，在同 boot 与 SDDM 实例（PID 117863）内，用默认 CPU 0–7
及原 `--tail` 管线与原装 OMX 交错三对。各轮在 t60 前核实实际加载的 parser
路径及 SHA，尾速按 `filesink` 第 60 和第 120 张交付时戳复算。

| 路径 | 第 1 对 VA→OMX | 第 2 对 OMX→VA | 第 3 对 VA→OMX | 中位（fps） | 最慢（fps） |
| --- | ---: | ---: | ---: | ---: | ---: |
| VA 扫描候选 | 55.180 | 61.974 | 55.353 | 55.353 | **55.180** |
| 原装 `omxhevcvideodec` | 61.116 | 60.987 | 61.688 | 61.116 | **60.987** |

候选 VA 的最慢尾窗为 **1,087.350 ms**，超出 60 fps 预算 **87.350 ms**，距同批
原装 OMX 最慢轮 **5.807 fps**。这批比较的是扫描候选 VA 与原装 OMX。原 VA 的
默认掩码结果见此前三路计时。

功能门加六轮计时均交付 120 帧，PTS、EOS／NULL 和 VE0／VE2 IRQ `+120/+0`
通过。采集与复算退出 0，独立核对 47 份回包证据 SHA、120 个可见帧哈希和六轮
计时。尾 IRQ `11400/0`，设备引用为 0，私有 SDK 和暂存已清退。原始时戳、全程
墙钟、末次 `avgfps` 与帧数见 `.qa/hevc-main8-first-read/nal-scan/hil/hil-nal-scan/`，
补丁及构建记录在 `.qa/hevc-main8-first-read/nal-scan/candidate/`。

##### Main8 原版与 NEON 解析库的 VA 配对

163 双锁内用同一 `dmabatch1` boot 和 SDDM 实例（PID 119804），固定 `firstread1`
主包、片源、原 `gst-native --tail` VA 管线和默认 CPU 0–7。复用按 SHA 核对的
120/120 帧功能回包。候选轮以私有 `LD_PRELOAD` 装载 NEON 库，原库轮走系统解析库。
六轮均在 t60 前核对实载解析库的路径和 SHA。

| 顺序 | 原版尾速（fps） | NEON 尾速（fps） | NEON 减原版尾速（fps） | NEON 减原版尾窗（ms） |
| --- | ---: | ---: | ---: | ---: |
| 原版→NEON | 66.272 | 59.597 | −6.675 | +101.400 |
| NEON→原版 | 66.073 | 60.120 | −5.952 | +89.906 |
| 原版→NEON | 64.593 | 66.916 | +2.323 | −32.253 |

配对尾窗差中位数为 **+89.906 ms**。原版与 NEON 的最慢尾速为
**64.593／59.597 fps**，NEON 低 **4.995 fps**，最慢尾窗超出 60 fps 预算
**6.757 ms**。

六轮各交付 120 帧，尾窗源 PTS、自然 EOS／NULL 和 VE0／VE2 IRQ `+120/+0`
通过。双锁采集和独立复算退出 0，42 份回包证据 SHA 相符。尾 IRQ `12120/0`，
设备引用为 0，私有 SDK 和暂存已清退。交付时戳、全程墙钟以及末次 `avgfps` 和帧数
见 `.qa/hevc-main8-first-read/nal-scan/pair/hil-va-parser-pair/`。

##### Main8 CPU 2 上首次 NAL 与 READ 的配对计时

163 双锁内用同一 boot 和 SDDM 实例（PID 121821），沿用 `firstread1` 主包、同片和原
VA `--tail` 管线。原库与 NEON 按原库→NEON、NEON→原库、原库→NEON 交错。各轮
在 AU 60 的 VA Begin 固定解码线程到 CPU 2，通过调度记录核对实驻 CPU。两路使用
同 SHA 的 `libgstcodecs`，在首次 `gst_h265_parser_identify_nalu` 调用前后打点，并在 t60
前核对各自实际加载的 `libgstcodecparsers`。READ START／END 按同一 AU 的 FBM 绑定
和实际 DMA-BUF 对象配对。

六轮对 AU 61–120 取整次调用。AU 120 的 READ 在 t120 后，仍在实际调度记录覆盖内。
下表单位为 ms，差值均为 NEON 减原库的在核时间。

| 顺序 | 原库首次 NAL | NEON 首次 NAL | 首次 NAL 差 | READ START 差 | READ END 差 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 原库→NEON | 25.542 | 29.754 | **+4.212** | −5.587 | −4.617 |
| NEON→原库 | 23.857 | 30.085 | **+6.229** | −0.113 | −0.420 |
| 原库→NEON | 26.601 | 33.290 | **+6.688** | +1.657 | −1.331 |

首次识别调用在本批三对中增加 **16.49%／26.11%／25.14%**。按 ftrace 的 1 µs
打印精度计算，三对在核差的下界分别为 +3.972、+5.989、+6.449 ms。

六轮各交付 120 帧，尾窗源 PTS、自然 EOS／NULL 和 VE0／VE2 IRQ `+120/+0`
通过。采集、复算和独立核对退出 0，核对 1,440 个 NAL 事件、4,422 条调度切换、
720 次配对 READ ioctl 和 85 份回包证据 SHA。尾 IRQ `12840/0`，探针、私有库、
SDK 和暂存已清退。逐 AU 时戳、调度分账与量化范围见
`.qa/hevc-main8-first-read/nal-scan/same-core/hil-same-core/`。

##### Main8 SBM 拷贝内的 VCL 校验

隔离包 `0.1.0-16~main8-sbmspans1.pscache1.renderpin1.firstread1.sbmcopycheck1`
在 UHD Main8 四字节长度前缀、启用参数集缓存的单末片 P 路径中，将 VCL 起始码校验
合入写 SBM 的拷贝。检查从原来的 `r.pos - 2` 开始，包含最后两个头字节并跨环回绕。
与板端同 SHA 的 SDK 中，申请只返回空闲写区，提交才发布描述符和通知读端。
发现非法 VCL 时在目标准备、唤醒和提交前返回。宿主 21 项回归及 ARM64 QEMU
两项环回测试通过。候选主包从隔离源码经 `make deb` 交叉构建，导出符号、链接依赖
和唤醒 anchor 的板端绝对 RPATH 与原包一致。

163 双锁内用板上原版 FFmpeg 7.1.5，候选交付 **120/120** 帧全尺寸可见 NV12。
逐帧 SHA、源 PTS 和自然 EOF 通过。120 个 AU 均在本次 `vaEndPicture` 内完成。
2 个 IDR 沿用原路径，118 个 P 均在匹配发布后首次调用完成。实见 `FlushSbmData`
和 `addFramePic` 均绑定至私有命名空间 6 的唤醒 anchor。

功能通过后，在同 boot 和 SDDM 实例（PID 130002）下用默认 CPU 0–7、同片、
发行版解析库和原 `gst-native --tail` 管线无探针交错三对。两路沿用 `GstVideoMeta`
及不按时钟限速的 `fpsdisplaysink → filesink location=/dev/null`。VA 协商
3840×2160 NV12，原装 OMX 协商 3840×2176 YV12。尾速取 `60 / (t120 − t60)`。

| 顺序 | VA 尾窗（ms / fps） | 原装 OMX 尾窗（ms / fps） | VA 减 OMX 尾窗（ms） |
| --- | ---: | ---: | ---: |
| VA→OMX | 1,066.847 / **56.241** | 955.044 / **62.824** | +111.803 |
| OMX→VA | 1,002.684 / 59.839 | 935.768 / 64.118 | +66.917 |
| VA→OMX | 1,029.749 / 58.267 | 943.210 / 63.613 | +86.538 |

尾速中位／最慢为 VA **58.267／56.241 fps**、OMX **63.613／62.824 fps**。
候选三轮均低于 60 fps，最慢轮超出一秒预算 **66.847 ms**。六轮各交付 120 帧，
尾窗源 PTS、自然 EOS／NULL 及 VE0／VE2 IRQ `+120/+0` 均通过。
采集和独立复算退出 0，复核 50 份证据 SHA。板端尾 IRQ `13680/0`、设备引用为 0，
私有 SDK 和暂存已清退。交付时戳、全程墙钟和末次 `avgfps @ 帧数` 见
`.qa/hevc-main8-first-read/sbm-copy-check/hil/hil-sbm-copy-check/independent-check.log`。

##### Main8 SBM 拷贝校验的两版 VA 配对

另在同一 `dmabatch1` boot 和同一 SDDM 实例（PID 132003）内，按
`firstread1 → sbmcopycheck1`、反向、正向的顺序跑三对 VA。两臂使用同一片源、
默认 CPU 0–7、同一 GStreamer 管线、发行版解析库、私有 SDK 和字节相同的唤醒
anchor，仅切换待测驱动。首批因切换 `LIBVA_DRIVERS_PATH` 触发 GStreamer 更新
私有注册表而退出 75，设备和暂存已清退。正式复跑在预热后为两臂统一设置
`GST_REGISTRY_UPDATE=no`，并逐轮核对注册表 SHA。

| 顺序 | firstread1 尾窗（ms / fps） | sbmcopycheck1 尾窗（ms / fps） | 候选减原版尾窗（ms） |
| --- | ---: | ---: | ---: |
| 原版→候选 | 1,023.373 / **58.630** | 992.870 / **60.431** | −30.503 |
| 候选→原版 | 905.228 / 66.282 | 926.945 / 64.729 | +21.716 |
| 原版→候选 | 905.353 / 66.272 | 956.516 / 62.728 | +51.163 |

原版和候选中位尾速为 **66.272／62.728 fps**，最慢为 **58.630／60.431 fps**。
候选在本批三轮达到 60 fps，三对中两对尾窗变长。结合前一批与原装 OMX 的结果，
将融合拷贝保留为隔离实验。

六轮各交付 120 帧，尾窗源 PTS、自然 EOS／NULL、VE0／VE2 IRQ `+120/+0`
和实载 SHA 均通过。采集和独立复算退出 0，44 份回包 SHA 相符。尾 IRQ
`14520/0`，设备引用为 0，私有 SDK 和暂存已清退。逐轮时戳、全程墙钟和末次
`avgfps @ 帧数` 见
`.qa/hevc-main8-first-read/sbm-copy-check/va-pair/hil-va-pair-registry-no/independent-check.log`。

##### Main8 CPU 2 与 CPU 6 关闭审计后的尾速

163 双锁内沿用 `firstread1` 主包、同一片源和原 GStreamer `--tail` 管线。三对均在
同一 `dmabatch1` boot 和 SDDM 实例（PID 98979）内交错执行。关闭 READ 与调度审计，
预加载包装器只拦截 `vaBeginPicture`，在 AU 60 入口绑定解码线程，在 AU 120 入口
复核同一线程的掩码和当前 CPU。以 `filesink` 输入 pad 的第 60 和第 120 张交付
时戳复算尾速。

| 配对顺序 | CPU 2 尾窗（ms / fps） | CPU 6 尾窗（ms / fps） | CPU 2 减 CPU 6（ms） |
| --- | ---: | ---: | ---: |
| 2→6 | 1,050.871 / 57.095 | 890.643 / 67.367 | +160.228 |
| 6→2 | 1,074.656 / 55.832 | 889.853 / 67.427 | +184.804 |
| 2→6 | 1,058.419 / 56.688 | 891.938 / 67.269 | +166.481 |

CPU 6 三轮均达到 60 fps，中位／最慢为 **67.367／67.269 fps**，最慢尾窗距
一秒预算还有 **108.062 ms**。CPU 2 的中位／最慢为 **56.688／55.832 fps**。

六轮各交付 120 帧，尾窗源 PTS、自然 EOS／NULL 和 VE0／VE2 IRQ `+120/+0` 通过。
采集和复算退出 0，43 份回包证据 SHA 通过核对。尾 IRQ `8400/0`，设备引用为 0，
私有 SDK 和板端暂存已清退。逐轮交付时戳、全程墙钟、末次 `avgfps` 和帧数见
`.qa/hevc-main8-first-read/diagnose/cpu-pair/pin-only/hil-pin-only/`。

##### Main8 默认掩码下的 SBM 发布与重试休眠

复用正式第 1 轮 VA 的 C 命令、片源、隔离包、实载库和默认 CPU 0–7 掩码，
另采一次 `LD_AUDIT` 诊断。两批同 boot，SDDM 均在运行，PID 不同。
诊断进程墙钟 2,153.375 ms，交付 120 帧、写入 1,504,051,200 B、
自然 EOS 后确认 NULL、退出 0，VE0／VE2 IRQ `+120/+0`，板端已清退。

在 HEVC 私有命名空间 7，按同一 SBM、环基址、容量及环内 VCL 范围与 NAL 形状，
将 120 次提交中的 `FlushSbmData` 与 120 次 `addFramePic` 有效发布一一配对。
逐 AU 核对 `VideoEngineDecode(eos=0)`、`NO_BITSTREAM`、其后实际 2 ms 休眠和
`WAIT_VE_DE`。审计有 1,003 条记录，丢样 0。

| AU | 休眠次数 | 实际休眠合计（ms） | 发布后仍在休眠（ms） | VE 等待合计（ms） |
| --- | ---: | ---: | ---: | ---: |
| 2 个 IDR | 8 | 16.436 | 3.055–3.057 | 26.255 |
| 118 个 P | 118 | 243.118 | 234.494–234.613 | 1,439.290 |
| 120 个 AU | 126 | 259.554 | **237.549–237.670** | 1,465.545 |

下界从 `addFramePic` 成功返回计，上界从调用入口计，分别与实际休眠取交集。
发布后仍在休眠占总休眠的 91.52%–91.57%，每个 AU 各有一次相交。
118 次相交是休眠开始后发布返回。AU85、AU120 在进入休眠时已分别发布
5.667 μs 和 6.834 μs。126 次 `NO_BITSTREAM` 均在发布成功返回前结束。
120 次 `WAIT_VE_DE` 均开始于各自发布返回之后，最短间隔 2.047 ms。

证据见 `.qa/hevc-main8-gst-publication/hil-publication/` 的 `observe.log`、
`publication.tsv`、`publication.json` 和 `board.log`。离线复算入口为
`.qa/hevc-main8-gst-publication/account.py`。

##### Main8 提前重试的离线准入

以每次 `nanosleep(2 ms)` 的实测入口加 2 ms 作原截止。118/118 个 P 帧（AU2–60、
AU62–120）在截止前已有同一 SBM、同环内 VCL 范围的有效发布。按「截止减去休眠入口和
发布返回的较晚者」复算，等待窗余量合计 227.377 ms，单 AU 为 1.890–2.000 ms，
中位 1.922 ms。AU85、AU120 的发布返回早于入睡。原始记录中，这 118 个 P 的
下一次常规调用均在截止后、以 `eos=0, rc=1` 完成。
筛选结果与原始行号见 `.qa/hevc-main8-gst-publication/hil-publication/p-retry-window.tsv`。

`0.1.0-16~main8-idr2` 的 Main8 使用全 AU 提交，包内为普通 anchor。现成唤醒入口
要求 Main10 的单片 P 及独立前缀，唤醒所有者也只在 Main10 分支登记。Main10
提前重入诊断的 110/110 次均成功返回 `rc=1`。其提前调用若未完成图像会直接退出
常规循环，定位见 `.qa/hevc-main10-early-reentry-log-off/source/src/cedar_decoder_stream.rs`
的提前返回分支。

冻结树的可选 Main10 唤醒在同一 `step` 内额外调用一次 `decode()`。提前调用返回
`5`、`0` 或 `2` 时，循环等待原截止，再从 `step + 1` 继续，计数上保留剩余常规轮次。
见 `.qa/hevc-main8-idr-defer/source-gst/src/cedar_decoder_stream.rs` 的重试循环。

同包常规路径的 AU59→AU61 双侧归还与同 DMA-BUF 移交见
`.qa/hevc-main8-idr-defer/hil-idr2/handoff.json`。共同 CPU 6、7 掩码下的取帧与归还见下节。

##### Main8 共同 CPU 掩码下的取帧与 FBM 归还

CPU 6、7 的原 `va-3` 补采尾窗有 27 个 P 帧各休眠一次，SDK 调用均为 `rc=5 → rc=1`。
27 次有效发布都早于各自的名义 2 ms 截止，11 次早于休眠入口，截止前余量累计 53.641 ms。
沿用同片、`0.1.0-16~main8-idr2` 和同一 `vah265dec` 管线回放一次，按源 PTS、
VCL 类型、长度和环内范围对齐原 27 个 AU。本轮的 28 次尾窗重试含 27 次 P 和一次
IDR，其中 11 个原候选再次休眠。两轮 boot 相同，SDDM PID 分别为 `712855` 和
`728295`。

本轮 120/120 个 AU 按同一 SBM、`FramePic` 和引擎调用对齐实际取帧。引擎以
`eos=0` 返回 118 次 `rc=1` 和 2 次 `rc=3`。FBM 绑定、显示取还及 SDK 归还
通过同一图像指针和 DMA-BUF 身份逐个核对，7 个 backing 上的 113 次重用均在
双侧归还之后。56 次 `NO_BITSTREAM (5)` 的待处理 `FramePic` 在调用前后均为空。
本轮 27 个重试 P 帧在空读返回且有效发布时，其后续绑定的 backing 均已双侧归还。
从该时点到下一次常规调用开始，观察器记录到的 FBM 调用数为零。

**隔离性能 A/B 暂缓。** 匹配 SDK 的 `NO_FRAME_BUFFER (4)` 可在取走当前
`FramePic` 后返回，现行循环收到 `4` 会退出并 reset。部分 `OK (0)` 分支会
释放当前 SBM 条目或清 DPB 引用。同线程提前调用若跨过原截止，常规调用要等它返回。
放行需验证提前成功时的同 AU 完成和双侧归还，并证明提前未完成时仍保留当前 AU、
引用、原截止和 64 次常规调用预算，或以进入前可核实的条件排除会破坏这些状态的路径。
SDK 分支见 `.qa/hevc-main8-notification-offline.vzQ7dnYj/audit.md`。

回放和离线复算退出 0。120 帧、61 个尾窗源 PTS、自然 EOS／NULL、IRQ `+120/+0`
及板端清退均通过。原始跟踪、逐 AU 账本与汇总见
`.qa/hevc-main8-tail-ownership/hil-tail-ownership/` 的 `ownership.jsonl`、
`ownership-au.jsonl`、`ownership-summary.json` 和 `board.log`。

##### Main8 发布返回与常规解码入口的 SDK 状态

同片、同包、同 `vah265dec` 管线和 CPU 6、7 掩码下，在有效 `addFramePic` 返回后和
`VideoEngineDecode` 入口前只读取状态。两份快照须属于同一次 End、同一解码上下文、SBM
和 FBM，且顺序明确，无取帧、FBM 调用或复位交叉。尾段 59 个 P 帧中有 40 个满足条件，
均为本轮实际重试的 P 帧，含原 27 个候选中的 15 个。其余 19 个 P 帧的常规入口与发布
快照重叠或先于该快照。40 份发布快照和空读返回均早于各自的名义 2 ms 截止。

40/40 对的 SBM 读、写、flush 游标和 unread、valid 数一致。两时点均有一个 unread，
读头是本 AU 最终取出的同一 `FramePic`，pending 为空。主 FBM 有 4–6 个空闲槽，
空闲队首和实际 `FbmRequestBuffer` 返回的图像一致。DPB 的 20 个槽逐槽一致，其中
1–3 个有效图像与未归还的 SDK 租约相符。常规解码进入后，**38/40** 个 P 帧在申请
当前缓冲前已经归还入口 DPB 的一张旧图。例如 AU64 的发布和入口均为
read/write/flush `63/64/63`，空闲 4 槽，随后先归还旧图再申请当前缓冲。

同 SHA SDK 的静态路径表明，稳态主池申请失败时，`H265DecoderDecode` 返回 `4`，保留
状态 1 和已取出的 `FramePic`。复位前再次调用 SDK 会直接从 pending 重读当前 AU。取帧已推进
SBM 读游标，RPS 处理也可能已经变更引用标志或归还旧图。稳态主池只尝试一次取槽，建池
或重建的等待分支可按 `usleep(1000)` 等待 1,000 次。现行 VA 循环收到 `4` 会退出并
调用 `ResetVideoDecoder`。它经 `VideoEngineReset` 分派至已注册的 `H265DecoderResetHw`，
再由 `HevcResetDecoder` 释放 DPB 引用、清除 pending 并把解码状态置零。部分 `0` 返回
会先释放 SBM 条目或清 DPB，之后沿用原截止也无法恢复这些状态。

同一循环迭代内可保留剩余常规调用的计数。常规调用何时能开始仍取决于同步的提前调用
何时返回，`FramePic` 的重读也依赖当时的 DPB 引用。单次 `rc=4` 的板测见下节。

回放和离线复算退出 0。120 帧、61 个尾窗源 PTS、自然 EOS／NULL、IRQ `+120/+0`，
观察器 1,508 条记录零丢失，板端已清退。证据见
`.qa/hevc-main8-tail-state/hil-tail-state/` 的 `state-au.jsonl`、`state-summary.json`、
`ownership.jsonl`、`sdk-branch-check.txt` 和 `board.log`。

##### Main8 提前返回 rc=4 后的同 AU 恢复

隔离包 `0.1.0-16~main8-rc4probe` 使用板上原版 FFmpeg、CPU 6、7 和同一 UHD60
样片。稳态 P 帧 AU64（源 PTS 1.050 s）首次常规解码返回 `NO_BITSTREAM (5)`。
有效发布后，SDK 取走本 AU 的 `FramePic` 并归还 AU61 的旧参考图。探针在本次
提前解码的第一次主 FBM 取槽处返回一次空指针，引擎随后返回 `NO_FRAME_BUFFER (4)`。
驱动第二次进入绝对等待时，距原 2 ms 截止还有 **1.845499 ms**，此时公开
`DecodeVideoStream` 已返回。两次等待使用同一 `CLOCK_MONOTONIC` 截止时间。

下一次常规引擎调用在原截止后 **56.726 μs** 进入，从状态 1 的同一 pending
`FramePic` 继续，SBM 再取帧次数为零。该次调用绑定当前图、完成一次 VE 等待并
返回 `FRAME_DECODED (1)`。三次调用均为 `eos=0`，共用两次常规机会。AU64 的
`vaEndPicture` 返回成功后才提交 AU65，中间复位次数为零。

AU64 的显示侧在本图归还，SDK 在 AU67 归还同一 `VideoPicture` 和 DMA-BUF。
整片 120/120 帧的可见 NV12 像素 SHA 和源 PTS 与已验原装 OMX 对照相符，FFmpeg
自然 EOF。120 张图均完成双侧归还，10 个 backing 上的 110 次重用均在双还后。
板测和复算退出 0，IRQ `+120/+0`，板端已清退。

本轮通过的是稳态 P 帧**单次主池申请失败返回 `4`** 的功能验收。提前返回 `OK (0)`
的两条清理分支见下节。复算入口为 `.qa/hevc-main8-rc4-probe/account.py`，
逐调用时钟、像素和清退见 `hil-rc4-probe/` 下的 `rc4-recovery.json`、
`ownership.jsonl`、`pixel-comparison.json` 和 `board.log`。板端采集脚本版本见同批
目录中恢复的 `board.py`，其 SHA-256 与 `payload.sha256` 一致。像素和时序已从该批原始回包独立复算。

##### Main8 提前返回 rc=0 后的同 AU 恢复

隔离包 `0.1.0-16~main8-rc0probe` 在同一 boot、CPU 6、7 和同一 UHD60 样片下运行两次
原版 FFmpeg。两次均在 AU64 的第一次常规空读后提前调用。SDK 取走已发布的
`FramePic` 并完成参考图集（RPS）处理，探针将该内部函数的成功返回值分别改为
`0x22` 和 `0x23`。随后的清理、外层 `DecodeVideoStream` 返回 `0` 和常规重试均由
实际 SDK 与驱动执行。

| 内部返回 | SDK 执行的清理 | DPB 有效引用 | 空闲 FBM 槽 | 公开调用返回距原截止至少剩余 |
| --- | --- | ---: | ---: | ---: |
| `0x22` | `HevcResetDecoder`，其中调用 `HevcDecReturnAllSbmStreams` | 3 → 0 | 4 → 7 | 1.833293 ms |
| `0x23` | `HevcDecReturnAllSbmStreams` | 3 → 2 | 4 → 5 | 1.838209 ms |

两次均先在 RPS 处理中归还 POC 0。`0x22` 的复位还归还了 POC 1、2，`0x23` 返回时
这两张仍在 DPB。两次的 SBM 读／写／释放游标均从 `63/64/63` 变为 `64/64/64`，
未读数从 1 变为 0，已取出的 `FramePic` 被清除。到期后的首次常规调用读到相同的清理后状态。

两次均沿用原 2 ms 绝对截止，剩余 63 次常规调用均以 `eos=0` 返回 `NO_BITSTREAM (5)`。
AU64 的 `vaEndPicture` 最终返回 23，FFmpeg 退出 251。每次成功交付的前 63 帧像素
SHA 和源 PTS 全部匹配原装 OMX，VE0／VE2 IRQ `+63/+0`，批次结束时设备已归还。

**暂缓进入同管线性能 A/B。** 两条已测 `rc=0` 分支都消费了当前 AU。要放行以
`rc=0` 为回退条件的候选，还需找到能保留当前帧和所需参考图的分支，并能在驱动中识别它。
同版 SDK 的常规收尾路径在当前输出槽为空或标记丢弃时也可返回 `0`，其类型 1 SBM
收尾会释放 pending。该路径仅做了静态核对。本次故障注入只验证两条清理分支的后果。

复算入口为 `.qa/hevc-main8-rc0-probe/account.py`，两次调用的时钟、快照及失败前缀
见 `hil-rc0-probe/rc0-summary.json` 和 `rc0-{22,23}/` 下的 `ownership.jsonl`、
`observe.log`、`pixel-comparison.json`。真实 FFmpeg 退出码见各自的 `ffmpeg.rc`，
两臂清退记录见同批 `board.log`。

##### Main8 匹配 CedarC 的解码前检查

`NextPictureInfo()` 经 `FbmNextPictureInfo()` 读取的是 FBM 显示队列首图。
`GetVideoFbmBufInfo()` 提供池容量、几何和输出格式，`GetDecodePerformInfo()` 提供
丢帧统计。`DecoderServerCommand(FIND_STATUS)` 在 `libvideoengine` 的全局列表查找实例状态。
压缩数据查询的计数和指针语义见 `.qa/hevc-main8-no-bitstream-offline.W23S4In3/readiness.md`。

`VideoStreamDataInfoPointer()` 在帧式 SBM 读取未读队首的 `pVideoInfo`。这份元数据
在 length4 输入路径由提交描述符传入，当前驱动提交时留空。接口的可观察量止于队首的
元数据。私有 `SbmFrameRequestFramePicNew()` 会出队并记录占用状态。

`HevcConstuctFrameRps()` 会写参考标志并调用 `FbmReturnBuffer()`。两条故障注入的原始
时序都显示，真实 RPS 返回 `0`，期间已归还 POC 0。
原装 OMX 的常规路径在取互斥锁后调用 `DecodeVideoStream(eos=0)`。同片回包的四次
`eos=1` 均在最后一次提交后。匹配库的调用证据见 `.qa/hevc-main8-sdk-ready/key-paths.txt`。

原装 OMX 在 `__liPrepare()` 将 `VConfig.bDispErrorFrame` 置为 1，当前 VA 配置为 0。
匹配 SDK 在 `HevcAddCandidateRef()` 检查带错误标志的参考槽时，该设置会接受这张参考图，
绕过该处的 `0x22` 返回。该位在初始化时设置，`0x23` 仍有独立返回路径。这项配置差异
来自头文件和匹配 ELF 的静态核对。

同片复核把 `rc=4` 正向恢复和两条 `rc=0` 故障注入的 AU64 对齐到有效发布和引擎入口。
三次均走原版 FFmpeg、CPU 6、7 和相同 SHA 的 CedarC 解码库。已发布的同一 AU 在各自
SBM 读头，未读数为 1，主 FBM 有 4 个空闲槽，DPB 的 POC 0、1、2 与引用标志也相同。
这组字段只能确认当前 AU 可取及当时的缓冲和参考图状态。两次负向试验在 RPS 返回处
注入内部结果，实测后续清理的影响。

从原始 framehash 和 FBM 跟踪重新核实，`rc=4` 正向恢复的全片 **120/120** 像素和
源 PTS 与原装 OMX 匹配，120 张图均有同一 DMA-BUF 的显示侧和 SDK 侧归还。
两条 `rc=0` 的已交付前缀各 **63/63** 匹配。跨回包的入口状态和对应行号见
`.qa/hevc-main8-sdk-ready/same-clip.json`。

**暂缓进入同管线性能 A/B。** 匹配 SDK 的已查接口中，尚无可在调用前同时确认当前 AU
身份、就绪状态并排除清理分支的入口。功能账本来自已归档的同片原始回包。

##### Main8 bDispErrorFrame=1 的同片功能与 0x23

隔离包 `0.1.0-16~main8-disperror1` 在 Main8 初始化时设置 `bDispErrorFrame=1`。
两臂使用同片、同 boot、原版 FFmpeg 和 CPU 6、7。正常臂在 SDK 中读回 218 次配置值，
均为 1。完整流的 **120/120 帧**可见 NV12 像素 SHA 和源 PTS 与原装 OMX 匹配，FFmpeg
自然 EOF。SDK 与显示侧均归还同一 backing，共 120 张图，10 个 backing 上的 110 次
重用均在双侧归还后。IRQ 为 `+120/+0`。

匹配 ELF 的 `HevcAddCandidateRef()` 在两轮 DPB 查找均未命中时进入 `0xac00`。
其中非 IRAP 的缺参考路径在 `0xac50` 返回 `0x23`，全程绕过 `0xaba4` 对
`bDispErrorFrame` 的读取。该读取位于找到参考图后检查错误标志的路径。
反汇编见 `.qa/hevc-main8-disperror/sdk-0x23.txt`。

负向臂在 AU64 的真实 RPS 成功后注入一次内部 `0x23`。SDK 在提前入口、返回后和首个
常规重试前读回的配置值都是 1。`HevcDecReturnAllSbmStreams` 释放 AU64 的 `FramePic`，
SBM 读／写／释放游标从 `63/64/63` 变为 `64/64/64`，未读数和 pending 清零，
DPB 保留 2 个引用。公开调用返回距原 2 ms 截止至少 **1.841916 ms**，剩余 63 次
常规调用均返回 `NO_BITSTREAM (5)`。AU64 End 返回 23，FFmpeg 退出 251。
已交付的 **63/63 帧**像素和源 PTS 匹配，并全部通过双侧归还，IRQ 为 `+63/+0`。

自然缺参考时，RPS 在返回 `0x23` 前跳过未用参考图的归还。负向臂记录的 POC 0
归还发生在原始 RPS 成功结束前，早于注入和 SBM 清理。

**暂缓同管线性能 A/B。** `bDispErrorFrame=1` 通过了同片正常解码的功能验收，
提前候选仍缺少排除独立 `0x23` 清理的条件。静态核查覆盖该独立入口，板测覆盖注入后
的真实清理和回退。两臂均已清退，收包及复算退出 0。证据见
`.qa/hevc-main8-disperror/hil-disperror/` 的 `disperror-summary.json`、`board.log`、
`normal/` 和 `rc0-23/` 原始跟踪。复算入口为 `.qa/hevc-main8-disperror/account.py`。

#### HEVC Main10 I/P UHD60 同源对照

##### Main10 I/P 十秒同片复测

将同一已验原片的压缩视频包无损拼接五遍，得到 3840×2160p60、
Main10 High Tier L5.2 的 10 秒样片，共 10 I＋590 P。600 个视频包
逐一匹配原片的 SHA-256。视频净荷平均 95.448 Mbps，一秒滑窗峰值
98.815 Mbps。严格软解后，Y、U、V 的全部 600 帧各含非零低两位。
软件参考对每个样点取 `>>2`，再按 NV12 顺序哈希可见区域。

第 300 和第 600 张交付帧的源 PTS 分别为 4.983333333 s 和 9.983333333 s。
两路通过 `fpsdisplaysink → filesink location=/dev/null sync=false`
消费整片，后五秒尾速取 `300 / (t600 − t300)`。原片和参考生成器见
`.qa/hevc-main10-ip-10s/media/prepare.py`。

163 上，原版 FFmpeg 经标准 VA-API 输出 600/600 帧全尺寸可见高 8 位
NV12。每帧 SHA 和 PTS 都与严格软件参考一致，自然 EOF。600 次
`vaEndPicture` 均在当前 AU 完成，实际绑定的对象均由 SDK 和显示侧归还。
PRIME2 为单对象线性 NV12，两个平面的步幅为 3,840 B，偏移为
0／8,355,840 B。原装 OMX 的 YV12 split-10 高 8 位像素和逐帧 PTS
也通过 600/600。两次功能轮 IRQ 各为 `+600/+0`。

本批发行版 `vah265dec` 首个计时轮报 `not-negotiated`，交付 0 帧，
VE IRQ 增量为零。进程退出后暂存已清退。功能和协商记录分别见
`.qa/hevc-main10-ip-10s/hil-main10-ip-10s/` 的两个功能门和 `board.log`。

续测复用同一 boot 的两份功能凭证。VA 计时进程加载已验的 GstVA
1.26.2 NV12 协商补丁版 `libgstva.so`（SHA-256 `8c6fdc92…`），设置
`GST_VA_ALLOW_NV12_FOR_10BIT=1`。两路均继承 CPU 0–7，按 VA→OMX、
OMX→VA、VA→OMX 交错。`filesink` 每轮实际消费 VA 7,520,256,000 B，
原装 OMX 9,400,320,000 B，分别对应 NV12 高位视图与 YV12 split-10 对象。

| 顺序 | VA 尾速（fps） | 原装 OMX 尾速（fps） | VA 减 OMX 尾窗（ms） |
| --- | ---: | ---: | ---: |
| VA→OMX | 51.567 | 62.324 | +1,004.133 |
| OMX→VA | 53.188 | 61.895 | +793.420 |
| VA→OMX | 53.036 | 62.219 | +834.873 |
| 中位／最慢 | **53.036／51.567** | **62.219／61.895** | |

VA 有 0/3 轮达到 60 fps，原装 OMX 有 3/3 轮达到。按最慢轮比较，
VA 落后 10.328 fps。六轮各交付 600 帧，逐帧源 PTS、自然 EOS／NULL
和 IRQ `+600/+0` 通过。续测和独立复算均退出 0，45 份回包 SHA 匹配。
末 IRQ `12000/0`，两路 VE 运行时挂起、引用为零，暂存已清退。
各轮时戳、进程墙钟和末次 `avgfps @帧数` 见
`.qa/hevc-main10-ip-10s/hil-main10-ip-10s-high8/` 的 `timing-summary.json`
及 `independent-check.log`。

##### Main10 I/P 十秒快慢轮追迹

同一 boot、普通包、十秒片源和 VA `filesink` 管线另采三轮。线程继承 CPU
0–7，使用 `LD_AUDIT` 和 perf 记录调用边界与调度。按第 300 至 600 帧
的交付间隔对齐 AU 301–600 及对应的第 300–599 帧 READ。每次 READ
同步覆盖 15,667,200 B 的 split-10 对象，CPU 只映射前 12,533,760 B
的高 8 位 NV12。

| 追迹轮次 | 尾窗（ms） | 尾速（fps） | A55 在核时间占比 | SDK `rc=5`／2 ms 休眠次数 | VE WAIT（ms） | READ START＋END（ms） |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 6,392.417 | 46.931 | 69.67% | 262 | 3,896.592 | 786.983 |
| 2 | 6,101.871 | 49.165 | 38.93% | 299 | 3,885.966 | 654.724 |
| 3 | 6,198.139 | 48.402 | 54.20% | 300 | 3,895.644 | 695.111 |

轮 1 比轮 2 多 **290.546 ms**，线程在核多 354.407 ms、离核少
63.862 ms。READ 多 132.259 ms，其中 130.656 ms 在核。同序号的
132 对 READ 的在核时段在快轮全部落在 A76，在慢轮全部落在 A55，
合计多 233.961 ms。反向的 41 对合计少 87.407 ms。

`mmap64`、`munmap`、READ END 到下一次 `vaBeginPicture` 的非映射
时段分别多 63.542、25.201、71.717 ms。这三项与 READ 合计多
292.719 ms。VE WAIT 是两轮 `vaEndPicture` 中耗时最长的阶段，轮间只差
10.626 ms。慢轮少 37 次 `rc=5` 重试，2 ms 休眠累计少
81.118 ms，`vaEndPicture` 合计少 17.870 ms。

三轮各交付 600 帧，源 PTS、自然 EOS／NULL 和 IRQ `+600/+0` 通过。
逐 AU 分账核对 900 对尾窗 READ，三轮共 7,765 条线程切换且无丢样。采集和
独立复算均退出 0，51 份回包 SHA 匹配。末 IRQ `13800/0`，VE 引用为
零，两路运行时挂起，暂存已清退。逐 AU 记录和原始行号见
`.qa/hevc-main10-ip-10s/sched/hil-main10-ip-10s-sched/` 的
`account.json`、`independent-check.log` 和 `board.log`。

##### Main10 I/P 十秒解码线程 UCLAMP 配对

163 双锁内沿用同一 boot、十秒片源、普通 VA 主包及 `filesink` 管线。
512 臂复用 Main8 的 `vaBeginPicture` 包装器，从 AU 300 起仅对调用
VA 的解码线程设置 `uclamp.min=512`。`sched_getattr` 和
`/proc/thread-self/sched` 均确认设置前为 0、AU 300 和 600 为 512。
两臂 CPU 掩码均为 `0xff`，512 臂主线程的 `uclamp.min` 始终读回 0。
尾速按第 300 至第 600 帧的交付间隔复算。

| 配对顺序 | 默认尾速（fps） | 512 尾速（fps） | 512 减默认尾窗（ms） |
| --- | ---: | ---: | ---: |
| 默认→512 | 50.335 | 52.819 | −280.237 |
| 512→默认 | 48.788 | 52.846 | −472.205 |
| 默认→512 | 52.334 | 52.591 | −28.017 |
| 中位／最慢 | **50.335／48.788** | **52.819／52.591** | |

512 臂三对尾窗均缩短，最慢尾速提高 **3.804 fps**，两臂均为 0/3
轮达到 60 fps。六轮各交付 600 帧、7,520,256,000 B，逐帧源 PTS、
自然 EOS／NULL 和 IRQ `+600/+0` 均通过。采集与独立复算退出 0，47
份回包 SHA 匹配。末 IRQ `17400/0`，两路 VE 引用为零且运行时挂起，
暂存已清退。原始时戳、线程读回和回包见
`.qa/hevc-main10-ip-10s/uclamp/hil-main10-ip-10s-uclamp/` 的
`timing-summary.json`、`independent-check.log` 和 `board.log`。

##### Main10 I/P 十秒 VA 512 与原装 OMX 追迹

同一 boot、片源和 `filesink` 管线交错三对。VA 解码线程从 AU 300
起生效 `uclamp.min=512`。用现有客户端 `--tail-phases` 记录第
300–600 帧的交付时戳和源 PTS，按当前 AU 301–600 对齐两路
`FlushSbmData`、有效发布和成功 `VideoEngineDecode`。OMX 以
VCL 指纹、长度、NAL 类型及微秒源 PTS（向下取整）消除五次重复片段
的歧义，三轮发布均匹配 600/600。两路尾窗各有 300 次 VE WAIT 和
300 对 READ，READ 对应第 300–599 帧，按实际 backing 和相邻
`filesink` 交付时戳核对。

| 配对顺序 | VA／OMX 追迹尾速（fps） | VA 减 OMX 尾窗（ms） | VE WAIT 差（ms） | 常规重试差（ms） | READ 在两类等待之外的差（ms） | 其余时段差（ms） |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| VA→OMX | 52.363／62.029 | +892.784 | −45.555 | +347.236 | +325.169 | +265.933 |
| OMX→VA | 52.749／62.149 | +860.196 | −48.029 | +445.224 | +238.693 | +224.307 |
| VA→OMX | 52.607／61.419 | +818.158 | −71.364 | +235.138 | +332.112 | +322.273 |

VA 的 2 ms 重试累计 **613.452–622.649 ms**，其中
**577.385–584.512 ms** 发生在当前 AU 已有效发布之后。OMX 解码
线程的常规 `OmxTimedWaitSem` 按实际调用点和返回码计，尾窗为
**168.228–387.511 ms**。在尾窗可核对的 299 对相邻 AU 中，原装
OMX 三轮均已在当前 AU 进入 VE WAIT 前完成下一 AU 的 `FlushSbmData`，
已有 **133／196／96** 个后继 AU 在同一边界前有效发布。VA 两项均为
**0/299**。

两路 READ 同步覆盖同样大小的 15,667,200 B 对象。VA 的 START＋END
合计 **473.909–491.232 ms**，与两类等待串行。OMX 的
**1,112.067–1,354.533 ms** 中，有 **923.277–1,098.552 ms**
与 VE WAIT 并行，另有 **20.765–70.558 ms** 与常规重试并行。
三项按尾窗裁剪并扣除重叠，VA 多用 **626.851／635.888／495.885 ms**，
占各对尾窗差的 **70.2%／73.9%／60.6%**。

六轮各交付 600 帧，尾窗 301 个源 PTS、自然 EOS／NULL 和 IRQ
`+600/+0` 均通过。OMX 第三轮整片成功引擎关联 599/600，尾窗
300/300。观察器零丢样，采集、逐 AU 分账和独立复算均退出 0，
67 份回包 SHA 匹配，末 IRQ `21000/0`，已清退。见
`.qa/hevc-main10-ip-10s/paired-trace/hil-main10-ip-10s-paired-trace/`
的 `account.json`、`phase-comparison.log` 和 `independent-check.log`。

##### Main10 I/P 十秒同 AU 提前唤醒

隔离包 `0.1.0-16~main10-wake10s` 将历史 v2 同 AU 候选移植到已验
的 split-10 高位 NV12 版本。两臂共用 wake anchor、私有九库和
11 个已归还的空闲 IOVA 映射上限，仅切换 `CC_HEVC_EARLY_DIAG`。
候选在原 2 ms 截止前最多提前调用一次，未提前的分支沿用 64 次
常规机会。提前调用只接受图像完成返回，再走既有当前 AU 和 FBM 检查。

先由板上原版 FFmpeg 各核对 600 帧，开关两臂的可见高 8 位 SHA、
源 PTS、自然 EOF、同 AU 完成和同对象双侧归还全部通过。PRIME2
均为单对象全尺寸线性 NV12。开启臂完成 562 次提前重入。

诊断两臂从 AU 300 起对解码线程设置 `uclamp.min=512`，在 AU 300
和 600 读回有效值 512。尾窗内实测等待调用累计为关闭 **598.334 ms**、
开启 **68.308 ms**。以外层 `addFramePic` 返回为边界，发布后仍在
等待的时间由 **558.538 ms** 降至 **18.330 ms**，其中离核时间从
**554.313 ms** 降至 **17.246 ms**。按外层调用入口计算的上界为
564.863／25.304 ms。开启诊断的 **295/295** 个尾窗 P 帧实际进入
提前 SDK 调用，均成功完成当前图像。入口距各自原截止还剩
**0.932–1.999 ms**，整片共完成 589 次提前重入。

沿用同片、相同 `filesink` 管线和解码线程 512 交错计时三对。
计时轮关闭观察器和逐 AU 日志，按第 300 至 600 帧交付时间复算尾速。

| 配对顺序 | 关闭尾速（fps） | 开启尾速（fps） | 尾窗缩短（ms） | 开启重入完成次数 |
| --- | ---: | ---: | ---: | ---: |
| 关→开 | 52.850 | 59.740 | 654.747 | 557 |
| 开→关 | 53.181 | 59.759 | 620.938 | 589 |
| 关→开 | 53.089 | 59.959 | 647.478 | 580 |
| 中位／最慢 | **53.089／52.850** | **59.759／59.740** | | |

开启后三轮均低于 60 fps，最慢轮比五秒预算多 **21.731 ms**。
十轮各 600 帧、逐帧源 PTS、自然 EOF／EOS、IRQ `+600/+0` 均通过。
采集和复算退出 0，84 份回包 SHA 匹配。末 IRQ `27000/0`，
私有 SDK 和暂存已清退。见
`.qa/hevc-main10-ip-10s/wake/hil-main10-ip-10s-wake/` 的
`account.json`、`timing-summary.json` 和 `independent-check.log`。

##### Main10 I/P 十秒唤醒与原装 OMX 送包分账

同一 boot、十秒片源和 `filesink` 管线交错追迹三对。VA 复用
`0.1.0-16~main10-wake10s`，开启同 AU 提前唤醒，从 AU 300 起
对解码线程设置 `uclamp.min=512`。从第 300 至第 600 帧交付时戳
裁剪墙钟，以 AU 301–600 匹配 VE 等待和 Flush，以第 300–599 帧
匹配上一帧整对象 READ，两侧分别按实际 backing 核对。

| 配对顺序 | VA／OMX 追迹尾速（fps） | VA／OMX READ（ms） | OMX READ 与 VE 重叠（ms） | VA 减 OMX 的 READ 与 VE 并集（ms） | VA 减 OMX 尾窗（ms） |
| --- | ---: | ---: | ---: | ---: | ---: |
| VA→OMX | 59.374／62.413 | 448.189／1,129.659 | 914.239 | +166.787 | +246.029 |
| OMX→VA | 59.543／61.999 | 453.533／1,192.588 | 988.134 | +165.173 | +199.577 |
| VA→OMX | 59.225／63.668 | 455.136／1,276.591 | 1,039.224 | +173.840 | +353.462 |

VA 三轮的 READ 与 VE 等待重叠均为 **0 ms**。OMX 的重叠占 READ
同步调用墙钟的 **80.9%–82.9%**，VE 等待外的 READ 为
204.454–237.368 ms。两项按各轮实际交付窗口取并集，其差占三对
尾窗差的 67.8%／82.8%／49.2%。

以同序号 AU 的 `FlushSbmData` 入口对齐上一帧 READ END 返回。VA
每轮 300 个区间合计 **315.709–325.320 ms**，每 AU 中位为
0.899–0.937 ms。其中 READ END 到 `vaBeginPicture` 入口
244.761–255.034 ms，包含 `munmap` 39.531–40.793 ms、`vaDestroyImage`
0.311–0.317 ms 和其余 204.913–213.930 ms。Begin 到 Flush 入口
70.286–71.707 ms。OMX 三轮各 **300/300** 个 Flush 已在上一帧
READ END 返回前进入，领先时间中位 **51.368／37.191／38.924 ms**。
各轮前 2／2／4 个领先区间起于尾窗前，逐 AU 账本同时保留完整时间差
及窗口内裁剪值。

首批在注册表预热报 `No such element or plugin 'vah265dec'`，IRQ
保持 `27000/0`。将私有 SDK 路径与高位 NV12 开关加到首次插件扫描
后，复测六轮各交付 600 帧，尾窗 301 个源 PTS、自然 EOS／NULL、
IRQ `+600/+0` 均通过。六轮共匹配 1,800 对 READ，采集与两项复算
退出 0，70 份回包 SHA 匹配，末 IRQ `30600/0`，私有 SDK 和暂存
已清退。逐 AU 时间戳和原始行号见
`.qa/hevc-main10-ip-10s/wake-omx/hil-main10-ip-10s-wake-omx-r2/`
的 `account.json`、`independent-check.log` 和 `board.log`。

##### Main10 I/P 十秒 READ END 到 VA Begin 分账

163 双锁内沿用同片、唤醒隔离包和解码线程 `uclamp.min=512` 补采三轮。
在保留第 300–600 帧 `filesink` 交付时戳的同时，新增两种记录。
`libgstcoreelements.so` 对 `/dev/null` 的实际写入记录 libc 返回时刻。
`filesink` 和 `vah265dec` 的 sink pad 各记录 `pad-chain-pre` 与
`pad-chain-post`，用同一 `CLOCK_MONOTONIC`、源 PTS 和实见 TID
匹配到 READ 与 VA 调用。

每轮实际有 600 次 `writev`，每帧返回 12,533,760 B，合计
7,520,256,000 B。三个尾窗的 900 个写入返回均早于对应的 READ END，
每轮领先的中位数为 **0.651／0.653／0.651 ms**。

按上一帧 READ END 返回至当前 AU `vaBeginPicture` 入口取 300 段，
三轮墙钟总量为 **263.952／261.342／254.462 ms**。实际 `munmap`
为 41.005／40.925／40.904 ms，`vaDestroyImage` 为
0.325／0.318／0.315 ms，均发生在 `filesink` 链返回前。扣除这两项，
四段耗时如下。

| 时间段（ms） | 轮 1 | 轮 2 | 轮 3 |
| --- | ---: | ---: | ---: |
| READ END 返回到 `filesink` 链返回 | 4.921 | 5.146 | 5.094 |
| `filesink` 链返回到上一 AU 的解码器链返回 | 6.549 | 7.055 | 6.063 |
| 上一 AU 的解码器链返回到下一 AU 入链 | 93.379 | 86.412 | 83.405 |
| 下一 AU 入链到 `vaBeginPicture` 入口 | **117.773** | **121.485** | **118.681** |
| 合计 | **222.622** | **220.099** | **213.243** |

解码器入链到 `vaBeginPicture` 占各轮净时 52.9%–55.7%。三轮
300/300 个间隔均按实际顺序平账，未归属和重复计时均为 0。
三轮各交付 600 帧，两组链记录的全部源 PTS、301 个尾窗交付 PTS、
自然 EOS／NULL、IRQ `+600/+0` 通过。补采尾速为
58.989／58.933／59.494 fps。采集及两项复算均退出 0，65 份回包 SHA
匹配，末 IRQ `32400/0`，私有 SDK 和暂存已清退。
见 `.qa/hevc-main10-ip-10s/wake-read-gap/hil-main10-ip-10s-wake-read-gap/`
的 `account.json`、`independent-check.log` 及逐帧原始记录。

##### Main10 I/P 十秒 VA Begin 前的解码准备分账

同一十秒片源、唤醒包、私有 GstVA 和解码线程 512 补采三轮。每轮
按源 PTS 和流线程关联 AU 301–600。起点为 `vah265dec` sink pad
的 `pad-chain-pre`，终点为 `vaBeginPicture` 入口。以实测时间戳
记录 HEVC 解析器调用和五组解码回调，同一时段只计一次。

| 每轮 300 个 AU 累计（ms） | 轮 1 | 轮 2 | 轮 3 |
| --- | ---: | ---: | ---: |
| 入链到 `handle_frame` 入口 | 2.625 | 2.501 | 2.455 |
| HEVC 解析器调用 | **70.546** | **69.630** | **65.364** |
| `new_picture`（含输出缓冲获取） | 2.661 | 2.597 | 2.522 |
| `start_picture` 与 `decode_slice` | 15.455 | 15.458 | 14.906 |
| `end_picture` 入口到 `vaBeginPicture` | 17.141 | 15.996 | 17.029 |
| 其余时间 | 16.212 | 16.423 | 16.297 |
| 合计 | **124.639** | **122.604** | **118.573** |

解码器实际收到 Annex B（`byte-stream, alignment=au`）。每 AU 两次
`gst_h265_parser_identify_nalu`，其中第一次累计 **62.994–68.143 ms**，
每次均返回 `GST_H265_PARSER_NO_NAL_END`。该调用在识别 NAL 起始码后
尝试查找后继起始码。第二次调用每轮仅累计 0.052–0.054 ms。
`gst_h265_parser_parse_slice_hdr` 累计 2.318–2.391 ms。
第一次 NAL 边界识别是这个窗口内最大的单项。

`gst_video_decoder_allocate_output_buffer` 每轮 300 次，累计
0.892–0.995 ms，已计入 `new_picture`。每 AU 的 `vaCreateBuffer`
中，图像参数在 `start_picture` 创建。切片参数和码流数据在
`end_picture` 内创建，均在 Begin 前，码流数据创建每轮累计
13.715–14.906 ms。该时间已计入 `end_picture` 到 Begin。

三轮各交付 600 帧，301 个尾窗源 PTS、自然 EOS／NULL 和 IRQ
`+600/+0` 均通过。逐 AU 核对 900 个入链到 Begin 区间，观察器
零丢样，采集和复算退出 0，72 份回包 SHA 匹配。末 IRQ
`34200/0`，私有 SDK 和暂存已清退。
见 `.qa/hevc-main10-ip-10s/wake-prepare/hil-main10-ip-10s-wake-prepare/`
的 `account.json`、`independent-check.log` 和原始时戳。

##### Main10 I/P 十秒 Annex B 与 hvc1 同源对照

163 双锁内用同一十秒原片、唤醒包和 `filesink` 管线，VA 解码器
入口分别协商 `byte-stream, alignment=au` 和 `hvc1, alignment=au`。
VA 两臂从 AU 300 起对解码线程设置 `uclamp.min=512`。原装 OMX
使用原 `byte-stream` 管线。

两轮功能测试从实际解码器入口按 PTS 匹配 600 个 VCL NAL，其负载
SHA 均与原片逐 AU 一致。Annex B 带内的 VPS、SPS、PPS 各一次，
`hvc1` 从 `codec_data` 取得相同的三个参数集，长度前缀为 4 字节。
两臂各 600/600 帧可见 NV12 像素、源 PTS、当前 AU 完成、同对象
SDK 与显示侧归还均通过，自然 EOS。

解析追迹各采一轮，按 AU 301–600 的入链到 `vaBeginPicture` 对齐。

| 300 个 AU 累计（ms） | Annex B | `hvc1` |
| --- | ---: | ---: |
| NAL 边界识别 | 54.802 | 65.458 |
| 切片头解析 | 2.103 | 2.306 |
| 解析器调用合计 | **56.905** | **67.764** |
| 解码器入链到 `vaBeginPicture` | 105.474 | 119.761 |

两种边界识别函数都实见 600 次调用。`hvc1` 走
`gst_h265_parser_identify_and_split_nalu_hevc`。GStreamer 1.26.2
的这一入口也在长度限定的 NAL 内搜索起始码，以处理异常封装。

随后用原计时客户端关闭逐 AU 日志和审计，三种路径轮换顺序。
尾速取第 300 至第 600 帧的交付间隔。

| 顺序 | Annex B（fps） | `hvc1`（fps） | 原装 OMX（fps） | `hvc1` 减 Annex B 尾窗（ms） |
| --- | ---: | ---: | ---: | ---: |
| Annex B→`hvc1`→OMX | 60.975 | 60.566 | 59.909 | +33.190 |
| `hvc1`→OMX→Annex B | 60.606 | 59.676 | 61.314 | +77.112 |
| OMX→Annex B→`hvc1` | 59.696 | 60.041 | 62.710 | −28.847 |
| 中位／最慢 | **60.606／59.696** | **60.041／59.676** | **61.314／59.909** | |

三路均为 2/3 轮达到 60 fps。十三轮均交付 600 帧，源 PTS、自然
EOS／NULL 和 IRQ `+600/+0` 通过。采集及两项复算退出 0，115 份
回包 SHA 匹配。末 IRQ `42000/0`，私有 SDK 和暂存已清退。
见 `.qa/hevc-main10-ip-10s/wake-length4/hil-main10-ip-10s-wake-length4/`
的 `functional-summary.json`、`account.json` 和 `independent-check.log`。

##### Main10 I/P 十秒 Annex B 扫描优化

从相同 Debian `gst-plugins-bad1.0` `1.26.2-3+deb13u3` 源码和交叉
编译配置构建两份进程私有解析库。优化版在
`gst_h265_parser_identify_nalu` 查找后继 Annex B 起始码时，
每轮用 AArch64 NEON 检查 16 个候选位置，尾部沿用原扫描器。
AArch64 QEMU 执行了 NEON 命中分支。57,470 次差分调用的返回状态
和全部 `GstH265NalUnit` 字段一致，覆盖保护页、跨向量起始码、重复
起始码、随机输入和原片 600 帧。两个库的 SONAME、依赖、211 个
导出符号及符号版本需求一致。构建与差分命令见
`.qa/hevc-main10-ip-10s/wake-scan/codecparsers/EVIDENCE.md`。

同一十秒原片的两个 VA 功能轮在实际输入端核对源 VCL 与参数集，每轮
600 张可见 NV12 像素、源 PTS、当前 AU 完成及同对象双侧归还均通过。
VA 进程分别加载两份私有解析库。每轮从 EOS 后的映射快照核对解析库
的实际路径和 SHA。

功能轮附带追迹中，AU 301–600 的 600 次
`gst_h265_parser_identify_nalu` 累计由 **22.079 ms** 降至
**9.315 ms**。两臂在相同像素和输入核验下各采一轮。

随后在 163 双锁内交错计时三组。VA 保持同 AU 唤醒，从 AU 300
起对解码线程设置 `uclamp.min=512`。计时关闭审计、像素读回和逐 AU
日志，按第 300 至第 600 帧的交付间隔复算。每轮实际加载的解析库
依次对应重建的优化前库、优化库和原装 OMX 所用系统库。

| 轮换顺序 | 优化前（fps） | 优化后（fps） | 原装 OMX（fps） | 优化后尾窗缩短（ms） |
| --- | ---: | ---: | ---: | ---: |
| 前→后→OMX | 59.940 | 60.526 | 61.969 | 48.476 |
| 后→OMX→前 | 60.044 | 60.434 | 61.487 | 32.179 |
| OMX→前→后 | 59.757 | 60.154 | 61.257 | 33.149 |
| 中位／最慢 | **59.940／59.757** | **60.434／60.154** | **61.487／61.257** | |

VA 从 1/3 轮达到 60 fps 提高到 3/3，最慢尾速提高 **0.397 fps**，
与同批原装 OMX 的最慢尾速相差 **1.103 fps**。十一轮各交付
600 帧，完整源 PTS、自然 EOS／NULL、IRQ `+600/+0` 通过。采集与
独立复算退出 0，97 份回包 SHA 匹配。末 IRQ `48600/0`，私有 SDK
和暂存已清退。逐轮时戳及实际加载见
`.qa/hevc-main10-ip-10s/wake-scan/hil-main10-ip-10s-wake-scan/`
的 `functional-summary.json`、`timing-summary.json` 和
`independent-check.log`。

##### Main10 I/P 十秒扫描优化版与 OMX 尾窗分账

沿用同一十秒片源和 `filesink` 管线，VA 实际加载 NEON 优化解析库，
启用同 AU 唤醒且从 AU 300 起对解码线程设置 `uclamp.min=512`。
原装 OMX 实际加载系统解析库。按第 300 至第 600 帧的交付时戳
裁剪墙钟，核对 AU 301–600 的 VE 等待、送包入口和上一帧同对象
READ。送包间隔取 `FlushSbmData` 入口减上一帧 READ END 返回，
保留 OMX 在上一帧 READ 结束前送包的负值。

| 配对顺序 | VA／OMX 追迹尾速（fps） | VA／OMX READ（ms） | OMX READ 与 VE 重叠（ms） | VA 减 OMX 的 READ 与 VE 并集（ms） | VA 减 OMX 尾窗（ms） |
| --- | ---: | ---: | ---: | ---: | ---: |
| VA→OMX | 59.605／62.973 | 465.566／1,267.824 | 1,058.547 | +193.468 | +269.214 |
| OMX→VA | 61.807／62.354 | 375.152／1,084.188 | 846.894 | +59.117 | +42.532 |
| VA→OMX | 60.455／61.572 | 443.336／1,208.164 | 963.701 | +110.071 | +90.021 |

VA 的 READ 与 VE 等待重叠均为 **0 ms**。OMX 的重叠占 READ
墙钟 **78.1%–83.5%**，VE 等待外的 READ 为 209.276–244.463 ms。
VA 的 VE 等待每对短 62.821–88.802 ms，READ 在 VE 等待之外每对
多 137.858–256.290 ms。扣除两项并集后，剩余尾窗差为
**+75.745／−16.584／−20.050 ms**。

VA 每轮 300 段 READ END 到下一 AU Flush 入口累计
**290.862／244.312／280.162 ms**。其中到 `vaBeginPicture` 入口为
219.528／181.239／205.939 ms，Begin 到 Flush 为
71.334／63.073／74.224 ms。原装 OMX 每轮 **300/300** 个 Flush
在上一帧 READ END 返回前进入，三轮中位领先
**47.610／34.931／34.516 ms**。按当前 AU 进入 VE 等待为边界，
OMX 每轮 **299/299** 个后继 AU 已完成 Flush，VA 为 **0/299**。

163 双锁内六轮各交付 600 帧，尾窗 301 个源 PTS、自然 EOS／NULL
及 IRQ `+600/+0` 通过。逐 AU 核对 1,800 对整对象 READ，采集及
两项复算退出 0，79 份回包 SHA 匹配，末 IRQ `52200/0`，私有 SDK
和暂存已清退。见
`.qa/hevc-main10-ip-10s/wake-scan-omx/hil-main10-ip-10s-wake-scan-omx/`
的 `account.json`、`independent-check.log` 和 `board.log`。

##### Main10 I/P 十秒单帧下游队列

两组 VA 复用同一十秒片源、NEON 解析库、同 AU 唤醒及解码线程
`uclamp.min=512`。开启组在 `vah265dec` 和 `fpsdisplaysink` 之间加
一帧容量的阻塞队列，关闭字节和时长限制，EOS 时排空队列。
两组均由 `filesink` 无限速消费。诊断按上一帧同对象 READ 对齐
AU 301–600 的 VE 等待，裁剪到第 300 至第 600 帧的交付窗口。

队列开关各通过 **600/600** 帧可见 NV12 像素、源 PTS、VCL 和参数集、
当前 AU 完成及 SDK 和显示双归还。每组核对 1,200 个 READ 租约，
逐个确认实际 DMA-BUF backing 在 `vaUnmapBuffer` 返回前未被作为后续
解码目标复用。

| 追迹轮 | READ 与解码线程 | READ START／END ioctl 累计（ms） | 与下一 AU 的 VE 等待交集（ms） | 映射窗／`writev` 与 VE 等待交集（ms） |
| --- | --- | ---: | ---: | ---: |
| 队列关闭 | 同线程 | 450.513 | 0 | 0／0 |
| 队列开启 | 不同线程 | 1,077.800 | 0 | 0／0 |

两轮各对齐 **300/300** 个上一帧同对象 READ。全尾窗 READ 与任一
VE 等待的交集也为 0。映射窗取 `vaMapBuffer2` 返回到 `vaUnmapBuffer`
入口。本轮驱动的 `vaEndPicture` 在持锁期间等待 VE，READ 映射和解除
映射也持同一把锁。开启队列后，READ 同步调用累计多用 **627.287 ms**。

九轮无追迹计时按第 300 至第 600 帧的交付间隔复算
`300 / (t600 − t300)`，三组轮换的先后顺序为关闭→开启→OMX、
开启→OMX→关闭、OMX→关闭→开启。

| 路径 | 三轮尾速（fps） | 中位／最慢（fps） | 达到 60 fps |
| --- | --- | ---: | ---: |
| VA 队列关闭 | 60.248／60.372／60.528 | **60.372／60.248** | 3/3 |
| VA 队列开启 | 50.057／50.756／58.548 | **50.756／50.057** | 0/3 |
| 原装 OMX | 61.599／61.402／61.094 | **61.402／61.094** | 3/3 |

开启队列后三对尾窗分别增加 **1,013.757／941.444／167.627 ms**。
163 双锁内共十三轮，每轮交付 600 帧、自然 EOS／NULL、IRQ `+600/+0`。
采集与复算退出 0，131 项回包 SHA 匹配，末 IRQ `60000/0`，私有 SDK
及暂存已清退。见 `.qa/hevc-main10-ip-10s/wake-queue/hil-main10-ip-10s-wake-queue/`
的 `account.json`、`timing-summary.json` 和 `board.log`。

###### READ ioctl 前的锁占用

复用此批两轮诊断。对帧 300–599 的同对象 READ，按调用 ID 和线程
配对 `vaMapBuffer2` 到首个 READ START、`vaUnmapBuffer` 到首个 READ
END ioctl 的入口。每组各 300 次 Map 和 Unmap，区间均位于尾窗内，
均一次完成。与 `vaEndPicture` 及其内部 VE 等待的交集按跨线程计算。

| 队列／调用 | 入口至 ioctl 累计（ms） | 中位／p95／最大（ms） | `mmap64` 累计（ms） | 与 `vaEndPicture`／其中 VE 等待的交集（ms） |
| --- | ---: | ---: | ---: | ---: |
| 关闭／Map | 152.677 | 0.442／0.822／1.567 | 150.113 | 0／0 |
| 开启／Map | 463.724 | 1.180／2.149／17.408 | 413.540 | 43.009／40.545 |
| 关闭／Unmap | 1.090 | 0.003／0.006／0.009 | — | 0／0 |
| 开启／Unmap | 43.619 | 0.009／0.011／13.954 | — | 40.574／38.456 |

开启队列时，3 次 Map 和 3 次 Unmap 的 ioctl 前区间与下一 AU 的
VE 等待相交，共 **79.001 ms**。帧 480 的 Map 从入口到 READ START
用 17.408 ms，其中 14.221 ms 落在 AU 481 的 VE 等待内。帧 437 的
Unmap 到 READ END 用 13.954 ms，其中 12.853 ms 落在 AU 438 的 VE
等待内。该驱动在这段 VE 等待中持有 Map 和 Unmap 所需的同一把锁。
追迹的观测点为 API、系统调用与 VE 等待边界，缺少互斥锁获取时戳。

开启后，Map／Unmap 的 ioctl 前累计增加 **353.576 ms**，其中
`mmap64` 调用增加 **263.427 ms**。原始时戳独立复算与逐 AU 账本
一致。复算入口为 `.qa/hevc-main10-ip-10s/wake-queue/lock-gap.py`，
逐调用区间及追迹行号见同批回包 `lock-gap.json`。

###### 驱动锁的请求、获取和释放

隔离 arm64 包 `0.1.0-16~main10-locktrace10s` 在
`vaEndPicture`、`vaMapBuffer2` 和 `vaUnmapBuffer` 的取锁处采集
`CLOCK_MONOTONIC` 时间戳。取锁耗时从请求计至返回，实际释放位于
guard drop 前后两个时戳之间。每条记录在解锁后写入。诊断轮沿用
同片的单帧队列 A/B，通过线程、VA 对象 ID 和调用区间匹配 End 及
同一 DMA-BUF 的 Map／Unmap。

按 AU 301–600 及上一显示帧配对，每列各 300 次。`mmap64` 和 READ
ioctl 位于相应 Map 或 Unmap 的持锁区间内，VE 等待位于 End 的持锁
区间内。

| 累计耗时（ms） | 队列关闭 | 队列开启 |
| --- | ---: | ---: |
| End 请求到获取锁 | 0.053 | 16.331 |
| Map 请求到获取锁 | 0.062 | 15.077 |
| Unmap 请求到获取锁 | 0.060 | 669.218 |
| `mmap64` | 148.891 | 340.290 |
| READ START ioctl | 229.154 | 457.190 |
| READ END ioctl | 224.452 | 413.237 |

开启组 47/300 次 Unmap 的取锁区间与另一线程的 End 持锁相交，
累计 **659.795 ms**，其中 **616.119 ms** 位于 VE 等待。与对应
下一 AU 相交的 End 持锁时间为 **535.354 ms**。例如帧 540 的
Unmap 等锁 **17.221 ms**，与 AU 541 的 End 持锁相交 **16.960 ms**，
其中 **13.586 ms** 位于 VE 等待。反方向，5 次 End 的取锁区间和
Unmap 持锁相交，累计 **15.861 ms**。

163 双锁内两组均交付 600 帧，匹配 301 个尾窗源 PTS。两组各记录
600 次 End、600 次 Map、600 次 Unmap，全部 600 个同对象 READ 租约
和同 AU 完成核对通过。采集与两项复算退出 0，53 项回包 SHA 匹配，
IRQ 每轮 `+600/+0`，末 IRQ `61200/0`，私有 SDK 及暂存已清退。
见 `.qa/hevc-main10-ip-10s/wake-lock/hil-main10-ip-10s-wake-lock/`
的 `account.json`、`independent-check.log`、两份 `lock-spans.trace`
和 `board.log`。ARM64 主包 `make deb`、导出和封装 ABI、宿主双线程
观测验证见相邻 `package/`。

##### Main10 I/P 十秒独立只读租约

隔离包 `0.1.0-16~main10-wake10s+readlease1` 以
`CC_VA_HEVC_MAIN10_READ_LEASE=1` 为已完成的 UHD Main10 派生图像
启用独立只读租约。租约持有原 DMA-BUF 的 CLOEXEC fd。派生图像 ID
仍保留表面所有权，直到读同步及映射均归还并销毁图像。`vaMapBuffer2`
在驱动全局锁内检查图像和映射，随后 `vaUnmapBuffer` 持独立租约锁
执行 READ END 和 `munmap`。

两组 VA 使用同一个驱动包和单帧队列，仅切换租约。用原版 FFmpeg
校验 PRIME2 路径，再用同片排队管线校验派生图像 READ 路径。锁追迹
按上一帧同对象 READ END 对齐 AU 301–600 的 `vaEndPicture` 持锁和
VE 等待，同时记录随后的 `vaDestroyImage` 调用区间。

原版 FFmpeg 的 PRIME2 路径与队列租约开／关两轮各通过 **600/600**
帧高 8 位像素、源 PTS、当前 AU 完成及双侧归还。两组队列功能轮
各核对 1,200 个同对象 READ 租约，诊断轮各核对 600 个。

| 尾窗追迹 | 租约关闭 | 租约开启 |
| --- | ---: | ---: |
| 全片图像 Unmap 获取全局锁次数 | 600/600 | 0/600 |
| READ END 与 End 持锁相交的帧数 | 0/300 | 297/300 |
| READ END 与 End 持锁交集（ms） | 0 | 339.476 |
| READ END 与 VE 等待交集（ms） | 0 | 129.536 |
| `vaDestroyImage` API 与 End 持锁交集（ms） | 428.149 | 3,703.669 |
| Unmap 入口至 DestroyImage 返回累计（ms） | 972.824 | 4,218.001 |

开启组的 READ END 交集出现在读回帧之后第二个 AU，直接后继 AU
的交集为零。帧 459 的 READ END 与 AU 461 的 End 持锁相交
3.204 ms，其中 VE 等待占 2.155 ms。DestroyImage 一栏取外层 API
时戳。原始样本见成功批次 `diag-on.readback.jsonl` 第 3689 行、
`diag-on.lock-spans.trace` 第 920 条记录和 `diag-on.observe.log`
第 2866 行。

按 `300 / (t600 − t300)` 复算完整十秒、600 帧交付的九轮无追迹计时。

| 路径 | 三轮尾速（fps） | 中位／最慢（fps） | 达到 60 fps |
| --- | --- | ---: | ---: |
| VA 单帧队列，租约关闭 | 52.472／51.311／51.495 | **51.495／51.311** | 0/3 |
| VA 单帧队列，租约开启 | 58.214／60.533／61.998 | **60.533／58.214** | 2/3 |
| 原装 OMX | 61.773／62.728／61.757 | **61.773／61.757** | 3/3 |

开启后的配对尾窗缩短 563.920／890.713／986.879 ms，最慢尾速提高
**6.903 fps**，仍低于同批原装 OMX **3.543 fps**。首批发现锁追迹
归档缺项。修复后续跑检查发现 SDDM 会话已变，随后在新会话完成
功能验收与计时。成功批次十四轮各交付 600 帧、自然 EOF／EOS，IRQ 每轮
`+600/+0`。采集与两项复算退出 0，151 项回包 SHA 匹配，末 IRQ
`72000/0`，私有 SDK 和暂存已清退。见
`.qa/hevc-main10-ip-10s/wake-lease/hil-main10-ip-10s-wake-lease-r3/`
的 `account.json`、`independent-check.log` 和 `board.log`。

###### DestroyImage 等锁与帧交付

隔离 arm64 包 `0.1.0-16~main10-wake10s+readlease1+destroytrace1`
在 `vaDestroyImage` 增加 `CLOCK_MONOTONIC` 请求、获取与释放前后
时戳。按图像 ID、线程和调用时间窗关联同对象 READ 归还与 Destroy。
以前一帧的 filesink 交付时戳到下一帧的交付时戳为区间，对齐
同一消费线程的等锁时间及另一线程的 `vaEndPicture` 持锁、VE 等待。

163 上用同一十秒片、单帧队列和只读租约采一轮。全片 600 个 READ
租约各匹配一条 DestroyImage 锁记录，另有一条启动探针记录。下表
统计帧 300–599 的 300 次 DestroyImage，帧 600 用作尾窗终点。

| 区间 | 累计（ms） | 中位（ms） | p95（ms） |
| --- | ---: | ---: | ---: |
| DestroyImage 请求至获取锁 | 3,945.396 | 13.196 | 13.580 |
| 等锁期间与下一 AU 的 End 持锁交集 | 3,938.175 | 13.178 | 13.553 |
| 其中与下一 AU 的 VE 等待交集 | 3,887.938 | 13.042 | 13.384 |
| DestroyImage 获取锁至释放前 | 2.748 | 0.008459 | 0.014417 |

300 次等待均完整位于同一消费线程相邻两次交付之间，占
`t600 − t300` 的 **83.81%**（3,945.396／4,707.355 ms）。每次锁
请求都先于下一 AU 的 End 返回，每次后继交付都晚于它。End
API 返回后仍在等锁的区间出现在 19 帧，累计 **0.966 ms**。
DestroyImage 返回至下一帧交付的中位／p95 为 **90.5／159.2 µs**。
帧 480 的等待为 17.212 ms，与 AU 481 的 End 持锁相交
17.164 ms。对应原始锁记录为 1442 和 1441。

本轮交付 600 帧，尾窗 301 个源 PTS、自然 EOS／NULL 和 IRQ
`+600/+0` 均通过。采集与两项复算退出 0，38 项回包 SHA 匹配，
末 IRQ `72600/0`，私有 SDK 与暂存已清退。见
`.qa/hevc-main10-ip-10s/wake-destroy/hil-main10-ip-10s-wake-destroy/`
的 `account.json`、`independent-check.log`、`diag-on.lock-spans.trace`
及 `board.log`。

###### 已归还只读图像的独立销毁

隔离包 `0.1.0-16~main10-wake10s+readlease1+fastdestroy1` 使用
`CC_VA_HEVC_MAIN10_FAST_DESTROY=1` 启用独立销毁。READ END 和
`munmap` 都成功后，`vaDestroyImage` 可关闭租约自持的 DMA-BUF fd
并移除注册项。FBM 依据同一 backing 的身份及 SDK 和显示两侧
归还决定重用。
同片两组 VA 均开启单帧队列和只读租约，仅切换独立销毁。

宿主回归中，一线程持有全局锁时，另一线程经真实 `vaDestroyImage`
入口完成独立销毁。旧 ID 的 Map、Info 和 Destroy 返回错误，同一
表面可重新派生，并发双销毁有一次成功。两项租约专项分别在独立
进程中通过。arm64 构建与 ABI 核对退出 0，唤醒 anchor 与上一包
逐字节相同。

原版 FFmpeg 的 PRIME2 路径和两组排队管线各通过 **600/600 帧**
可见 NV12 高 8 位像素、源 PTS、当前 AU 完成及双侧归还。排队
功能轮各核对 1,200 个 READ 租约。开启独立销毁的诊断轮中，600
个 READ 租约对应的 Unmap 和 DestroyImage 各有 **0/600** 次
全局取锁，另有一次早期探针沿用全局销毁。593 次同对象再次绑定
均在 READ、SDK 和显示两侧归还后。表面或同一 backing 的后继
解码目标也均在对应 DestroyImage 返回后开始使用。

尾窗 **291/300** 次 DestroyImage 完整落在另一线程的 End 持锁
区间，持锁者为读回帧之后第二个 AU。300 次 DestroyImage 的 API
耗时累计 **4.446 ms**，中位 **14.583 µs**。帧 300 的调用完整落在
AU 302 的 VE 等待内，见成功批次 `diag-on.readback.jsonl` 第
2420 行及 `diag-on.lock-spans.trace` 第 603 条记录。

九轮无追迹计时均完整消费 600 帧，按 `300 / (t600 − t300)`
复算尾速。三组的先后顺序为关闭→开启→OMX、开启→OMX→关闭、
OMX→关闭→开启。

| 路径 | 三轮尾速（fps） | 中位／最慢（fps） | 达到 60 fps |
| --- | --- | ---: | ---: |
| VA 独立销毁关闭 | 58.910／62.198／58.335 | 58.910／58.335 | 1/3 |
| VA 独立销毁开启 | 60.819／61.940／61.215 | **61.215／60.819** | 3/3 |
| 原装 OMX | 61.382／60.754／62.010 | 61.382／60.754 | 3/3 |

开启后的最慢尾速较关闭组提高 **2.484 fps**，比同批 OMX 高
**0.065 fps**。开关两组的配对尾窗差为 −159.791／+20.076／
−241.960 ms（开启减关闭）。

163 双锁内十三轮各交付 600 帧、自然 EOF／EOS，IRQ 每轮 `+600/+0`。
采集与两项复算退出 0，142 项回包 SHA 匹配，末 IRQ `80400/0`，
私有 SDK 与暂存已清退。见
`.qa/hevc-main10-ip-10s/wake-fast-destroy/hil-main10-ip-10s-wake-fast-destroy/`
的 `account.json`、`independent-check.log` 和 `board.log`。

##### Main10 I/P 两秒同片对照

Main10 I/P UHD60 复用 `0.1.0-14` 的原版 FFmpeg 功能回包，120 帧高 8 位可见像素与原装 OMX 一致，
两路 PTS 与原片一致。同一 boot 下按相同顺序交错计时，六轮均交付 120 帧并自然结束，
VE0 IRQ 增加 120，VE2 IRQ 不变。两路最慢轮均低于 60 fps。见 `.qa/standard-va-hevc-ip/timing/report.tar.gz`。

同一 boot 的桌面负载诊断中，SDDM 运行时三轮为 **45.437／46.793／47.001 fps**，每轮交付 120 帧并自然结束。
`/proc` 采样的 SDDM、KWin、Xwayland 和 Plasma 进程 CPU 计数在这三个短窗内没有增加（计数单位 10 ms）。
停用 SDDM 后上述桌面进程退出，`/dev/cedar_dev` 和 `/dev/dma_heap/system` 恢复为 `root:root 0600`。
首次停用测量在创建 VA context 时收到 `SIGSEGV`，复现栈顶为 CedarC `VeGetIcVeVersion`，VE0／VE2 IRQ 均未增加。
桌面停用状态缺少有效吞吐数据，SDDM 已恢复。见 `.qa/standard-va-hevc-ip-publication/` 下的
`sddm-active`、`sddm-inactive`、`sddm-inactive-stack` 和 `sddm-access`。

桌面恢复后用同一 `0.1.0-14` 主包对齐 Main10 I/P 的 SBM 发布与重试时序。按 SBM 实例和 VCL 环形范围
配对 120/120 个有效 `addFramePic`，其中 10 个 VCL 跨环。245 次 SDK 核心调用中，125 次返回
`NO_BITSTREAM`，与 125 次实际 2 ms 休眠一一对应。实测休眠合计 **257.828 ms**，有效帧发布后仍在休眠
**240.402–240.519 ms**（93.24–93.29%）。所有空读均在同 AU 发布返回前开始，其中 2 次在发布返回后结束。
该诊断轮交付 120 帧、自然 EOF，退出码 0，VE0／VE2 IRQ 增量 `+120/+0`。
逐 AU 账本和同钟回包见 `.qa/standard-va-hevc-ip-publication/capture/`。

同包在 SDDM 持续运行时做输入线程 A/B。B 仅在 `-i` 前增加 `-threads:v 1`。
两组各 120/120 帧高 8 位 NV12 像素与参考一致，PTS 逐帧匹配原片，均自然 EOF。
功能轮的 `vaEndPicture` 提交线程数从 9 降为 1。同 boot 以 A/B、B/A、A/B 交错跑
`wrapped_avframe -f null`，默认输入线程三轮 **47.805／47.978／48.301 fps**（中位／最慢 **47.978／47.805**），
单输入线程三轮 **53.158／55.103／54.741 fps**（中位／最慢 **54.741／53.158**）。
驱动每轮 IOVA GET/FREE／命中从 **80/80／40** 变为 **8/8／112**，两组最慢轮均低于 60 fps。
功能回包见 `.qa/standard-va-hevc-ip/threads-ab/report.tar.gz`，计时回包见
`.qa/standard-va-hevc-ip/threads-ab-retest/report.tar.gz`。

单输入线程沿用同钟探针做一轮诊断，SDDM 全程运行。120 个 AU 均按同一 SBM 实例和 VCL 环形范围配到有效发布。
126 次 `NO_BITSTREAM` 后的 2 ms 休眠合计 **259.478 ms**，其中 **240.446–240.556 ms** 位于有效帧发布后。
每个 AU 在发布返回后各有一次成功的 `WAIT_VE_DE`，调用墙钟合计 **1,554.876 ms**（中位／P95 **12.909／13.537 ms**），
占同轮进程墙钟的 **70.15%**。原版 FFmpeg 交付 120 帧并自然 EOF，退出码 0。
逐 AU 账本和实板回包见 `.qa/standard-va-hevc-ip-publication/capture-single-thread/`。

同一单输入线程诊断轮的进程墙钟为 **2,216.596 ms**。启动至首次 `vaEndPicture` 为 **199.070 ms**，
120 次 `vaEndPicture` 累计 **1,908.535 ms**，119 个相邻间隙累计 **71.732 ms**（中位／P95 **0.448／0.633 ms**），
末次 `vaEndPicture` 至退出为 **37.259 ms**。全部 39 次 IOVA GET 和 39 次 FREE 是上述各段的子项，
分别耗时 **10.300／14.955 ms**。其中 **12.484 ms** 在退出阶段，相邻间隙内没有这两类 ioctl。
驱动自报 GET/FREE 各 8 次、命中 112 次。各段和逐 AU 明细见同目录 `phases.json` 与 `phases.tsv`。
`mmap`、`munmap` 和 fd 身份检查仍包含在各段余量中。

启动段可先独立核输入探测。宿主 `ffprobe` 跳过探测后，原 MP4 的 `hvcC` 校验值及 120 个视频包
的 SHA、长度、PTS/DTS 和持续时间均一致。`hvcC` 提供 Main10、High tier L5.2、10-bit 4:2:0、
四字节 NAL 前缀和 VPS/SPS/PPS。

163 板在同一 boot、SDDM 持续运行时完成流探测 A/B。两组都用原版 FFmpeg 单输入线程和 `0.1.0-14`，
B 仅在 `-i` 前增加 `-nofind_stream_info`。默认组的 `avformat_find_stream_info` 读过 1 个视频包。
两组各 120/120 帧可见高 8 位 NV12、PTS 和自然 EOF 核验通过。三对交错无读回计时为默认组
**54.907／54.623／54.572 fps**（中位／最慢 **54.623／54.572**），跳过探测组
**54.409／54.319／54.863 fps**（中位／最慢 **54.409／54.319**）。
B 的三对进程墙钟变化为 **+19.992／+12.287／−11.680 ms**。两组最慢轮均低于 60 fps，
每轮 IOVA GET/FREE 各 8 次、命中 112 次。见 `.qa/standard-va-hevc-ip/skip-stream-info/report.tar.gz`。

同片的单线程功能 trace 收到 120 个 `VASliceDataBuffer`，共 **23,861,492 B**，长度逐 AU 匹配同钟账本的
VCL。`0.1.0-14` 的 `vaRenderPicture` 会再复制一次这批数据。隔离包 `0.1.0-14~render-pin1` 借用
尚未 pin 的 Main10 切片数据缓冲，重映射时由既有写时复制保留提交快照，重复提交已 pin 的缓冲时使用拷贝。
两包均沿用 `queue_au` 写入 SBM、原 2 ms 重试时序、64 次循环上限和当前 AU 同步完成判据。

163 板保持同一 boot 和 SDDM 运行。两包使用同一原版 FFmpeg 7.1.5 单输入线程及默认流探测命令，
各通过 120/120 帧高 8 位线性 NV12 可见像素、PTS 和自然 EOF。三对交错无读回计时中，基线三轮
**54.003／54.874／54.194 fps**（中位／最慢 **54.194／54.003**），隔离包三轮
**54.623／54.729／54.806 fps**（中位／最慢 **54.729／54.623**）。
隔离包相对基线的配对墙钟变化为 **−25.247／+5.802／−24.726 ms**。最慢轮耗时 **2,196.859 ms**，
超过 UHD60 的 120 帧预算 **196.859 ms**。八轮 VE0／VE2 IRQ 增量均为 `+120/+0`，六轮无读回计时的
驱动 IOVA GET/FREE 各 8 次、命中 112 次。见 `.qa/hevc-main10-render-pin/ab/report.tar.gz`。

同片用诊断包 `0.1.0-14~render-pin1+startup1` 和上一轮的原版 FFmpeg 单输入线程命令做了一轮同钟诊断。
进程启动至首个 `vaEndPicture` 入口为 **244.620 ms**。其中驱动入口前 **192.428 ms**，
`__vaDriverInit_1_22` 内 **11.682 ms**，驱动初始化返回至 `vaCreateContext` 入口 **30.802 ms**，
`vaCreateContext` 内 **2.786 ms**，其返回至首个 `vaEndPicture` 入口 **6.923 ms**。

首次能力探测用时 **11.588 ms**，其中六个 anchor 的加载与重复查询合计 **10.831 ms**，
含 `dlmopen` 的 **7.863 ms**。五个非 HEVC codec 的加载与查询合计 **8.662 ms**。
`vaCreateContext` 内 CedarC 创建用时 **0.176 ms**，`InitializeVideoDecoder` 用时 **2.378 ms**。
能力探测和上下文创建各有一次重复的 HEVC 加载校验，两次合计 **0.058 ms**，可分别合并到各自的首个检查。
此前功能轮中原版 FFmpeg 在 `vaCreateContext` 前两次查询全部 profile，延后到该查询仍占首 AU 前墙钟。

这轮交付 120/120 帧并自然 EOF，退出码 0，VE0／VE2 IRQ 增量为 `+120/+0`，SDDM 保持运行。
原始回包及同钟分账见 `.qa/hevc-main10-startup/diagnostic/` 的 `report.tar.gz` 和 `startup.json`。

同一诊断包、片源和 FFmpeg 命令另跑一轮，在 FFmpeg 进程内使用已验的 `LD_AUDIT` 探针。
上轮的驱动入口前墙钟为 192.428 ms，本轮在相同边界实测 **167.762 ms**。

| 同钟区间 | 墙钟 |
| --- | ---: |
| 进程启动 → `la_preinit` | **155.215 ms** |
| `la_preinit` → `avformat_find_stream_info` 入口 | 1.976 ms |
| `avformat_find_stream_info` | 1.663 ms |
| 流探测返回 → `vaInitialize` 入口 | 0.973 ms |
| `vaInitialize` 入口 → `__vaDriverInit_1_22` 入口 | 7.934 ms |

首段含子进程创建、exec、动态链接器装载和初始化，以及审计探针开销。
审计从启动后 **1.591 ms** 开始，`la_preinit` 前记录 213 个加载对象。`audit_begin` 至初始
`CONSISTENT` 为 **137.567 ms**，之后至 `la_preinit` 为 **16.057 ms**。
`vaInitialize` 完整调用为 **19.249 ms**，含驱动入口前的 7.934 ms 和驱动初始化的 11.294 ms。
驱动加载组的审计器 `ADD → CONSISTENT` 区间为 **7.371 ms**，计入 `vaInitialize` 入口至驱动入口。
进程启动至首个 `vaEndPicture` 入口为 **199.193 ms**。
本轮 120/120 帧、自然 EOF、退出码 0，VE0／VE2 IRQ 增量 `+120/+0`，SDDM 持续运行。
见 `.qa/hevc-main10-startup/pre-driver/` 的 `report.tar.gz` 和 `pre-driver.json`。

沿用同片、诊断包和原版 FFmpeg 单输入线程命令，在 FFmpeg 进程内加入 `LD_DEBUG=statistics`。
163 板的 arm64 glibc `2.41-12+deb13u4` 启动输出给出三个计数字段，`number of relocations`
为 **41,073**，`number of relocations from cache` 为 **38,822**，`number of relative relocations`
为 **398,936**。退出累计字段为 **47,277／42,771**。

这三个字段分别对应 `_dl_lookup_symbol_x` 调用次数、重定位符号查询缓存命中次数和装载器按动态表
`DT_RELCOUNT`／`DT_RELACOUNT` 汇总的条目数。
[符号查找](https://sources.debian.org/src/glibc/2.41-12%2Bdeb13u4/elf/dl-lookup.c/#L775) ·
[重定位缓存](https://sources.debian.org/src/glibc/2.41-12%2Bdeb13u4/elf/dl-reloc.c/#L175) ·
[相对重定位计数](https://sources.debian.org/src/glibc/2.41-12%2Bdeb13u4/elf/rtld.c/#L2795)

同轮进程启动至 `la_preinit` 为 **155.222 ms**，期间记录 213 次对象回调。

| 审计边界 | 墙钟 |
| --- | ---: |
| 进程启动 → 初始 `ADD` | 1.780 ms |
| 初始 `ADD` → 最后一个 `la_objopen` | 29.384 ms |
| 最后一个 `la_objopen` → 初始 `CONSISTENT` | 107.779 ms |
| 初始 `CONSISTENT` → `la_preinit` | 16.278 ms |

板端 glibc 在依赖映射后进入主程序依赖的常规重定位循环，完成其余启动准备后发出初始 `CONSISTENT`。
因此 **107.779 ms** 是该循环的墙钟上界。AArch64 的 rtld 以 `HP_TIMING_INLINE=0` 编译，
装载与重定位的墙钟按同轮审计回调区间记录。启动统计在初始 `CONSISTENT` 后、`_dl_init` 执行共享库
构造器前输出，位于 **16.278 ms** 的 `CONSISTENT` → `la_preinit` 区间内。
[板端 glibc 重定位与初始审计事件](https://sources.debian.org/src/glibc/2.41-12%2Bdeb13u4/elf/rtld.c/#L2294) ·
[板端 glibc 启动统计](https://sources.debian.org/src/glibc/2.41-12%2Bdeb13u4/elf/rtld.c/#L502) ·
[AArch64 计时定义](https://sources.debian.org/src/glibc/2.41-12%2Bdeb13u4/sysdeps/aarch64/hp-timing.h/#L27) ·
[AArch64 构造器调用点](https://sources.debian.org/src/glibc/2.41-12%2Bdeb13u4/sysdeps/aarch64/dl-start.S/#L68) ·
[glibc `la_preinit` 调用点](https://github.com/bminor/glibc/blob/glibc-2.41/csu/libc-start.c#L349)

本轮 120/120 帧、自然 EOF，退出码 0，VE0／VE2 IRQ 增量 `+120/+0`，SDDM 持续运行。
见 `.qa/hevc-main10-startup/loader-statistics/` 的 `report.tar.gz` 和 `loader-statistics.json`。

用匹配板端 SHA-256 的 Debian arm64 加载器及 `libc6-dbg` 定位了两段的指令边界。加载器与调试文件的
Build ID 均为 `d7be73c7b2bf2531fb3e11318f0949141af7063a`。
`_dl_map_object_deps` 的调用与返回点位于文件偏移 `0x18a3c` 和 `0x18a40`。
常规重定位从 `0x18c60` 读取 `r_nlist`，遍历 `l_initfini` 后汇合至 `0x18cf0`。
libc 提前重定位发生在循环前，ld.so 再重定位发生在循环后。
四个偏移的原始指令和 DWARF 证据见 `.qa/hevc-main10-loader-boundaries/symbols/`。

独立板测沿用同片、诊断包和原版 FFmpeg 7.1.5 单输入线程命令。GDB 的四个一次性硬件执行断点
依序命中，实载 PC 与解析地址吻合，命中时的四个指令字与匹配 ELF 一致。

| 区间 | 入口继续 → 出口停住 | 入口停住 → 出口停住 |
| --- | ---: | ---: |
| `_dl_map_object_deps` 依赖映射 | **39.622 ms** | 40.638 ms |
| `dl_main` 常规重定位循环 | **110.274 ms** | 110.561 ms |

两列均取自板端 `CLOCK_MONOTONIC`。第一列扣除入口处记录到的停顿，包含 GDB 恢复与停住的周转开销
以及区间内的审计回调开销。两段均在 `la_preinit` 前。循环出口继续至初始 `CONSISTENT` 的间隔为
**550.287 ms**。
本轮沿用原 2 ms 重试和当前 AU 完成判据，交付 120/120 帧并自然 EOF。GDB 和 FFmpeg 均退出 0，
VE0／VE2 IRQ 增量为 `+120/+0`，SDDM 持续运行，暂存已清理。
见 `.qa/hevc-main10-loader-boundaries/diagnostic/` 的 `report.tar.gz` 和 `loader-boundaries.json`。

同片、同包和原版 FFmpeg 单输入线程另做一轮进程专属硬件断点采样。用入口 `x0` 指向的 `link_map`
对照初始审计记录，并用 `x30` 核验常规循环的返回点。四个事件分别捕获 **1／317／212／1** 个样本，
与各事件计数相符，丢样为 0。常规循环内配对 **212 次**，各对象调用一次。
初始审计记录共 213 个对象，循环覆盖其中 212 个，另一个是 `linux-vdso.so.1`。

同一 `CLOCK_MONOTONIC` 上，循环墙钟为 **107.963 ms**，调用累计 **107.307 ms**，
两者相差 **0.657 ms**。调用时间从 `_dl_relocate_object` 入口至相应返回采样点，
覆盖函数执行的 RELRO 保护，包含硬件断点与采样开销。

| 对象 | 调用耗时 | 占调用累计 |
| --- | ---: | ---: |
| `libcrypto.so.3` | **16.407 ms** | **15.29%** |
| `liblapack.so.3` | 4.909 ms | 4.57% |
| `libgnutls.so.30` | 3.617 ms | 3.37% |
| `libssl.so.3` | 3.472 ms | 3.24% |
| `libmbedcrypto.so.16` | 2.907 ms | 2.71% |

本轮 **120/120** 帧自然 EOF，FFmpeg、采样器和 SSH 均退出 0。VE0／VE2 IRQ 增量为 `+120/+0`，
SDDM 持续运行，板端暂存已清理。完整库路径、逐次入口和返回时间见
`.qa/hevc-main10-reloc-objects/diagnostic/` 的 `report.tar.gz` 和 `by-library.json`。

从同一 boot 的板端读取初始装载路径对应的 **212 个 ELF**。FFmpeg、加载器和三份 libva
的 SHA-256 与采样回包一致，全部对象的 `mtime` 和 `ctime` 均早于采样日志。
按 ELF 中原有的 `DT_NEEDED` 顺序广度展开，**920 条引用**均唯一绑定到实载对象，
**210 个依赖对象**的首次映射顺序逐项吻合。[板端 glibc 的依赖展开](https://sources.debian.org/src/glibc/2.41-12%2Bdeb13u4/elf/dl-deps.c/#L173)

| 对象 | 调用耗时 | 首次引入所经过的库，从 FFmpeg 的直接依赖起 |
| --- | ---: | --- |
| `libcrypto.so.3` | 16.407 ms | `libavformat.so.61` → `librabbitmq.so.4` |
| `liblapack.so.3` | 4.909 ms | `libavfilter.so.10` → `libsphinxbase.so.3` |
| `libgnutls.so.30` | 3.617 ms | `libavformat.so.61` |
| `libssl.so.3` | 3.472 ms | `libavformat.so.61` → `librabbitmq.so.4` |
| `libmbedcrypto.so.16` | 2.907 ms | `libavformat.so.61` → `librist.so.4` |
| `libsystemd.so.0` | 2.455 ms | `libavdevice.so.61` → `libpulse.so.0` → `libpulsecommon-17.0.so` |
| `libstdc++.so.6` | 2.230 ms | `libavfilter.so.10` |
| `libgio-2.0.so.0` | 2.122 ms | `libavcodec.so.61` → `librsvg-2.so.2` |
| `libnettle.so.8` | 2.051 ms | `libavformat.so.61` → `libgnutls.so.30` |
| `libavfilter.so.10` | 2.005 ms | FFmpeg 直接依赖 |

`libcrypto.so.3` 的直接上游还包括 `libssh.so.4` 和 `libssl.so.3`。FFmpeg 的直接依赖
`libavdevice.so.61` 和 `libavfilter.so.10` 各有一条经 `libavformat.so.61` 到达
`libcrypto.so.3` 的路径。`liblapack.so.3` 的直接上游是 `libsphinxbase.so.3`，
`libavdevice.so.61` 也经 `libavfilter.so.10` 到达它。
实载路径、ELF 指纹及各直接根的最短路径见 `.qa/hevc-main10-reloc-needed/` 的 `elf.json` 和
`dependency-chains.json`。

以首次 `nanosleep` 入口加 2 ms 为首窗截止，**116/118** 个 P 帧在首窗内完成发布，
这 116 帧在发布后仍处于休眠 **233.097–233.204 ms**。AU 72 和 88 在入睡前已发布，
合计仍休眠 **4.119 ms**。按整个 P 帧组统计，118/118 在首窗截止前发布，发布后休眠 **237.216–237.324 ms**。
当前可选唤醒的实板 A/B 暂缓。通知按代次和 `addFramePic` 返回值置位，宿主机反例确认其他 SBM 的有效帧
及同一 SBM 的无效帧都能触发。回退沿用同一个 2 ms 绝对截止，外层上限为 64 次常规调用。
提前调用若返回 `NO_FRAME_BUFFER` 会终止循环，SDK 返回 `OK` 的分支也可能已清退压缩帧或参考状态。
[通知回调](../src/sbm_wakeup_anchor.rs#L80) · [重试分支](../src/cedar_decoder_stream.rs#L1326)

原装 `omxhevcvideodec` 在同一 boot 用同片补采一轮，九个 CedarC 运行库及配置与 VA 单输入线程回包
的 SHA-256 一致。120 个有效 SBM 发布按 VCL 指纹、长度和 NAL 类型关联源 AU，再按 SBM 环范围及
微秒 PTS 匹配提交。120 个 `FbmShareBuffer` 均用同一 picture 指针、缓冲区和 PTS 的后续取图佐证，
并关联到实际包含该回调的成功解码调用。VA 的当前 AU 完成边界取 `vaEndPicture` 成功返回。

| 118 个 P 帧的同钟区间，中位数 | 原装 OMX | 单输入线程 VA |
| --- | ---: | ---: |
| `FlushSbmData` 返回 → 有效发布返回 | 14.890 ms | 0.081 ms |
| 有效发布返回 → 成功 `VideoEngineDecode` 入口 | 1.475 ms | 1.996 ms |
| 有效发布返回 → 成功 `VideoEngineDecode` 返回 | 14.928 ms | 15.034 ms |
| 有效发布返回 → 各自完成边界 | 14.921 ms | 15.046 ms |

发布返回至成功引擎入口的逐 AU 差值（VA 减 OMX）中位数为 **0.532 ms**。OMX 的 119 对相邻 AU 中，
**119/119** 个后继 AU 在当前成功引擎进入前已提交成功，**50/119** 个在当前 FBM 回调开始前已有效发布。
这 50 个后继 P 帧从各自发布至成功引擎入口的间隔均超过 10 ms。OMX 内外两层解码接口各记录 130 次
`NO_BITSTREAM`，逐次属于同一调用，含一次 `eos=1`。匹配二进制的常规 `rc=5/2` 等待路径调用
`OmxTimedWaitSem`，超时参数为 2 ms，`__liPrepare` 可向该信号量发通知。

OMX 的时序是在后续 AU 已提交的条件下取得。VA 的 118 个 P 帧在发布后仍休眠
**237.216–237.324 ms**。

本轮原装 OMX **120/120** 帧自然 EOS，回到 NULL，退出码 0，VE0／VE2 IRQ 增量为 `+120/+0`，
SDDM 持续运行，板端暂存已清理。逐 AU 的两边独立时间戳及配对证据见
`.qa/hevc-omx-ip-au/diagnostic/` 的 `report.tar.gz` 和 `comparison.json`。

同片用隔离包 `0.1.0-14~early-reentry1` 验证仅当前 AU 入队时的提前重入。原版 FFmpeg 单输入线程的
120 个 `vaEndPicture` 区间互不重叠。首轮 `NO_BITSTREAM` 后收到当前 AU 的同代有效发布通知，
才在原 2 ms 截止内重入一次。

**110/118** 个 P 帧触发提前重入。110 次实际引擎入口均早于截止 **1.689–1.998 ms**
（中位 **1.884 ms**），距前一次 `NO_BITSTREAM` 返回 **4.5–317.2 µs**（中位 **122.3 µs**）。
提前调用均返回 `rc=1`，`RequestPicture` 取回的图像均与当前 AU 已绑定的 FBM 图像指针相同，
并通过原有布局、图像归还及完成检查。其余 8 个 P 帧首轮调用即返回 `rc=1`。

全片 **120/120** 帧可见线性 NV12 的 SHA-256 和 PTS 一致，自然 EOF，退出码 0。VE0／VE2 IRQ
增量为 `+120/+0`，10 个 IOVA 映射均归还，SDDM 持续运行，私有 SDK 与暂存目录已清理。
板端回包和逐次入口、返回值及 FBM 指针见 `.qa/hevc-main10-early-reentry/diagnostic/` 的
`report.tar.gz` 和 `reentry.json`。

同一隔离包、片源和原版 FFmpeg 单输入线程，仅以 `CC_HEVC_EARLY_DIAG=0/1` 做 A/B。
两组先各核对 **120/120** 帧可见线性 NV12 的 SHA-256、PTS 和自然 EOF，通过后按关闭、开启、
开启、关闭、关闭、开启交错运行 `wrapped_avframe -f null`。

| 提前重入 | 三轮无读回 fps | 中位／最慢 fps |
| --- | ---: | ---: |
| 关闭 | 52.818／54.147／54.462 | 54.147／52.818 |
| 开启 | 61.210／59.099／58.477 | 59.099／58.477 |

开启组三轮分别完成 118／118／110 次提前重入。最慢轮用时 **2,052.081 ms**，
比 120 帧的 2 秒预算多 **52.081 ms**。计时从 FFmpeg 启动前到进程退出，包含隔离包自身的重入日志开销。
八轮退出码均为 0，每轮 VE0／VE2 IRQ 增量为 `+120/+0`，SDDM 全程运行，私有 SDK 与暂存目录已清理。
见 `.qa/hevc-main10-early-reentry/ab/` 的 `report.tar.gz` 和 `results.jsonl`。

`0.1.0-14~early-reentry2` 用 `CC_HEVC_EARLY_DIAG_LOG` 控制逐帧重入日志，退出时汇总尝试和完成次数。
提前调用沿用原 2 ms 截止，按当前 AU 已绑定的 FBM 图像确认完成。163 板沿用同一片源和原版 FFmpeg
7.1.5 单输入线程，两组均设 `CC_HEVC_EARLY_DIAG_LOG=0`，只切换 `CC_HEVC_EARLY_DIAG=0/1`。
两组各有 **120/120** 帧线性 NV12 可见像素 SHA-256、PTS 一致，自然 EOF，120 次 End／PRIME2 均成功。

| 提前重入 | 三轮无读回 fps | 中位／最慢 fps |
| --- | ---: | ---: |
| 关闭 | 54.779／54.844／54.510 | 54.779／54.510 |
| 开启 | 60.334／61.320／60.832 | 60.832／60.334 |

功能通过后按 A1、B1、B2、A2、A3、B3 交错运行 `wrapped_avframe -f null`，从 FFmpeg 启动计至退出。
开启组每轮完成 118 次提前重入，最慢轮 **1,988.926 ms**，比 120 帧的两秒预算少 **11.074 ms**。
八轮均退出 0，每轮 VE0／VE2 IRQ 增量为 `+120/+0`，SDDM 同一 PID，私有 SDK 与暂存目录已清理。
命令、实际加载路径、日志和逐轮结果见 `.qa/hevc-main10-early-reentry-log-off/ab/` 的
`report.tar.gz`、`board.log` 和 `results.jsonl`。

Main10 B 的 A1 样片有 2 个 I 图、30 个 P 图和 88 个 B 图。原版 FFmpeg 使用隔离包
`0.1.0-16~hevc-b1`，以 Annex B 提交原 VCL，用 `4/4/0` 合成 DPB minus 1／重排／延迟参数
（原 SPS 为 `4/2/4`）。
120 次 `vaEndPicture` 成功。每帧以只读 PRIME2 导出单对象全尺寸线性 NV12。
可见像素和 PTS 与同源原装 OMX 逐帧一致，自然 EOF。SDK 取还显示图 116 张，
114 张在运行中两侧归还，剩余 6 张在退出 reset 中收回，120 个 IOVA 全部释放。
见 `.qa/standard-va-hevc-b/hil/` 的回包与 `function.json`、`ownership.json`。
同一 boot、同一 SDK 和驱动包，VA 的 `wrapped_avframe -f null` 与 OMX 的 `fakesink` 交错跑三对。
六轮均从进程启动计至自然退出，每轮 120 帧，VE0 IRQ 增加 120，VE2 IRQ 不变。两路最慢轮均低于 60 fps。
见 `.qa/standard-va-hevc-b/timing/report.tar.gz`。

同一 A1 样片的 VPS 和 SPS 均声明 `4/2/4`。隔离包 `0.1.0-16~hevc-b2` 用原值重建
VPS／SPS 的排序字段，保留原 VCL。原版 FFmpeg 与原装 `omxhevcvideodec` 在同一 boot
各交付 **120/120** 帧，可见高 8 位像素 SHA-256 和显示 PTS 逐帧一致，均自然结束。
VA 的 120 个 AU 均在 `eos=0` 下完成，`vaEndPicture` 和单对象线性 NV12 只读 PRIME2 导出均成功。

SDK 显示侧出队并归还 **118** 张图，最迟延后 5 个 AU。**115** 张在运行中完成双侧归还，
**5** 张由退出 reset 收回。AU 118 和 119 在 SDK 中未出队，对应从零起计的显示序号 119 和 118，
FFmpeg 已按 PTS 交付这两帧。IOVA GET／FREE 为 **120／120**，释放错误 0。两路 VE0／VE2 IRQ
各增加 `+120/+0`，SDDM 持续运行，暂存已清理。见 `.qa/standard-va-hevc-b-sps/hil-31/` 的
`report.tar.gz`、`board.log` 和逐 AU 的 `au.json`。

复用该功能回包，在同一 boot 按 VA1、OMX1、OMX2、VA2、VA3、OMX3 的顺序做无读回计时。
VA 使用原版 FFmpeg `wrapped_avframe -f null`，原装 OMX 使用 `fakesink sync=false`。
两路均用实际交付的 120 帧除以从进程启动至退出的墙钟。六轮均自然 EOF／EOS，退出码 0，
每轮 VE0／VE2 IRQ 增量为 `+120/+0`，板端暂存已清理。

| 路径 | 三轮 fps | 中位／最慢 fps | 最慢轮用时 |
| --- | ---: | ---: | ---: |
| VA `4/2/4` | 42.557／39.776／39.243 | 39.776／39.243 | 3,057.847 ms |
| 原装 OMX | 34.931／34.673／34.945 | 34.931／34.673 | 3,460.910 ms |

两路最慢轮均超过 120 帧的 2 秒预算。逐轮墙钟和客户端日志见
`.qa/standard-va-hevc-b-sps/timing-31/` 的 `timed.jsonl`、`board.log` 和 `report.tar.gz`。

同一 boot、同一隔离包复用最慢轮的 FFmpeg 命令，以进程私有 `LD_AUDIT` 补采一轮。诊断轮
交付 120 帧并自然 EOF，进程墙钟 **3,110.437 ms**。120 个 `vaEndPicture` 分布在 9 个线程，
区间互不重叠，合计 **2,600.159 ms**。首个 End 之前、119 个 End 间隙和末个 End 之后分别耗时
**255.365／175.324／79.589 ms**。

| 调用 | 次数 | 累计墙钟 |
| --- | ---: | ---: |
| `WAIT_VE_DE` | 120 | 1,614.818 ms |
| `NO_BITSTREAM` 后的 2 ms 休眠 | 275 | 566.503 ms |
| `libVE` IOVA GET／FREE | 155／155 | 209.233 ms |

`VideoEngineDecode` 的 395 次调用共 **1,698.025 ms**，包含表中的 VE 等待和 **7.642 ms**
引擎内 IOVA。275 次休眠均在同一 AU、同一线程内与 `rc=5` 及后续引擎调用配对。
其中 11 个 AU 各重试 6–14 次，合计休眠 **209.831 ms**。VE 等待和重试休眠合计 **2,181.321 ms**，
已超过 120 帧的两秒预算。驱动自己的 IOVA GET／FREE 计数为 **120／120**。VE0／VE2 IRQ
增量为 `+120/+0`，SDDM 同一 PID，板端暂存已清理。
见 `.qa/standard-va-hevc-b-sps/diagnostic-31/` 的 `report.tar.gz`、`phases.tsv` 和 `phases.json`。

同一 boot 用原版 FFmpeg 和同一 `4/2/4` 隔离包补采 SBM 发布时序，120 帧自然 EOF，探针零丢记录。
120 次 `FlushSbmData` 与 `bValidFlag=1`、返回 0 的 `addFramePic` 按同一 SBM、环及实际 VCL
范围唯一配对。提交侧 VCL 长度与原片逐 AU 相同。发布侧把固定尾 AUD 的首零计入 VCL，
按这一个字节归一。发布的 NAL 总数为首 AU 4 个、其余各 5 个，原提交各为 4 个。

278 次 `NO_BITSTREAM` 后的休眠共 **572.777 ms**。以 `addFramePic` 的返回和入口为两端，
发布后的实际休眠合计 **110.384–110.535 ms**。以每次休眠入口加 2 ms 截断，
**111/120** 个 AU 在发布返回后仍有余量，合计 **103.568 ms**，按发布入口计的上界 **103.709 ms**。
首次重试覆盖 **34** 个 AU、**6.168 ms**，后续重试覆盖 **77** 个 AU、**97.399 ms**。
全部 `rc=5` 的调用都在本 AU 发布返回前开始。

后续重试中的余量值得做一次当前 AU 的隔离唤醒验证。成功仍以该 AU 实际绑定的 FBM 图像和归还检查为准。
本轮测得的截止内余量约为正式最慢轮 **1,057.847 ms** 超时的十分之一。
见 `.qa/standard-va-hevc-b-sps/publication-31/` 的 `report.tar.gz`、`publication.tsv` 和 `publication.json`。

隔离包 `0.1.0-16~hevc-b3` 在同一 A1 样片上验证了提前重入。按当前 AU 的提交缓冲范围、
SBM、VCL 范围和代次核对有效发布，在该次 `NO_BITSTREAM` 的 2 ms 截止内最多提前重入一次。
**106/120** 个 AU 实际提前进入 `VideoEngineDecode`，其中 **67** 个发生在第二次及之后的重试。
实测引擎入口距截止 **0.029–1.999 ms**，中位 **0.743 ms**。提前调用返回 `rc=1` 共 104 次，
`rc=3` 共 2 次，完成的图像指针逐 AU 与该次绑定的 FBM 图像一致。

同一 boot 上，原版 FFmpeg **120/120** 帧可见高 8 位 NV12 像素和 PTS 与原装 OMX 一致，自然 EOF。
120 次 End 和单对象只读 PRIME2 导出均成功。SDK 显示侧出队并归还 118 张，115 张在运行中完成双侧归还，
5 张由退出 reset 收回，IOVA GET／FREE 为 120／120。板端 VE0／VE2 IRQ 增量 `+120/+0`，
SDDM 同一 PID，私有 SDK 与暂存均已清理。见 `.qa/standard-va-hevc-b-reentry/hil-31-r2/` 的
`report.tar.gz`、`board.log` 和逐 AU 的 `reentry.json`。

`0.1.0-16~hevc-b4` 用 `LIBVA_CEDARC_HEVC_A1_PUBLISH_LOG` 独立控制逐 AU 发布日志。两组均设为 `0`，
同时关闭 `LIBVA_CEDARC_HEVC_A1_AUDIT`，仅切换 `LIBVA_CEDARC_HEVC_A1_EARLY_DIAG=0/1`。
两组先各通过 **120/120** 帧可见 NV12 的 SHA-256、PTS 和自然 EOF 核验，再在同一 boot 按
A1、B1、B2、A2、A3、B3 交错运行原版 FFmpeg `wrapped_avframe -f null`，按进程启动至退出计时。

| 提前重入 | 三轮无读回 fps | 中位／最慢 fps |
| --- | ---: | ---: |
| 关闭 | 39.714／39.670／40.421 | 39.714／39.670 |
| 开启 | 40.400／41.085／41.864 | 41.085／40.400 |

开启组三轮分别完成 109／109／112 次提前重入，其中 76／76／71 次在第二次及之后的重试。
三对进程墙钟分别减少 **51.251／104.179／102.392 ms**。开启组最慢用时 **2,970.332 ms**，
比两秒预算多 **970.332 ms**，两组均未达 UHD60。八轮各交付 120 帧并自然 EOF，均退出 0，
每轮 VE0／VE2 IRQ 增量 `+120/+0`，SDDM 同一 PID，私有 SDK 与暂存已清理。
见 `.qa/standard-va-hevc-b-reentry-log-off/ab-r2/` 的 `results.jsonl`、`board.log` 和 `report.tar.gz`。

同片用隔离包 `0.1.0-16~hevc-b5` 做封装 A/B。`LIBVA_CEDARC_HEVC_IP_LENGTH4=0/1` 分别选择
Annex B 和四字节 NAL 长度前缀。Annex B 用尾 AUD 定界，长度前缀组按各 NAL 的长度定界。
两组均使用原 SPS 排序值 `4/2/4`，关闭提前重入及 IOVA 缓存。原版 FFmpeg 两组各通过 **120/120**
帧可见 NV12 的 SHA-256、PTS、自然 EOF 和只读 PRIME2 导出。逐 AU 的 FBM 完成和归还账本均通过，
两组各出队取还 118 张，115 张在运行中完成双侧归还，5 张在退出 reset 时收回。

功能通过后在同一 boot 交错测量 `wrapped_avframe -f null`，从 FFmpeg 启动计至退出。

| 封装 | 三轮无读回 fps | 中位／最慢 fps |
| --- | ---: | ---: |
| Annex B | 39.872／43.499／39.644 | 39.872／39.644 |
| 四字节长度前缀 | 43.942／44.495／45.327 | 44.495／43.942 |

长度前缀组三对墙钟分别减少 **278.803／61.698／379.523 ms**。最慢轮用时 **2,730.856 ms**，
比两秒预算多 **730.856 ms**，两组均未达 UHD60。八轮各交付 120 帧并自然 EOF，退出码均为 0。
每轮 VE0／VE2 IRQ 增量为 `+120/+0`，IOVA GET／FREE 为 120／120，私有 SDK 与暂存已清理。
见 `.qa/standard-va-hevc-b-framing/ab-r2/` 的 `results.jsonl`、`board.log` 和 `report.tar.gz`。

在同一 boot 复用长度前缀最慢轮的包、片源、原版 FFmpeg 命令和解码环境，增加进程私有
`LD_AUDIT` 补采一轮无读回诊断。该轮交付 120 帧并自然 EOF，进程墙钟 **2,602.825 ms**，
120 个 `vaEndPicture` 累计 **2,148.347 ms**。探针记录完整，板测及分账均退出 0。

| 调用 | 次数 | 累计墙钟 | 每 AU 中位（End 内） |
| --- | ---: | ---: | ---: |
| `WAIT_VE_DE` | 120 | 1,605.355 ms | 13.388 ms |
| `NO_BITSTREAM` 后的 2 ms 休眠 | 69 | 142.345 ms | 2.057 ms |
| `libVE` IOVA GET／FREE | 155／155 | 204.268 ms | 1.753 ms |

189 次 `VideoEngineDecode` 共 **1,675.351 ms**，含 VE 等待及 **6.816 ms** 引擎内 IOVA。
53 个 AU 首次进入引擎即完成，66 个重试一次，1 个重试三次。两秒扣除 VE 等待还剩
**394.645 ms**，再扣除重试与 IOVA 后剩 **48.032 ms**。首 End 前除 IOVA 之外已用
**207.222 ms**，119 个 End 间隙用 **188.087 ms**。驱动自报 IOVA GET／FREE 为 120／120。
VE0／VE2 IRQ 增量为 `+120/+0`，SDDM 同一 PID，私有 SDK 和暂存已清理。
见 `.qa/standard-va-hevc-b-framing/diagnostic-length4-31-r2/` 的 `report.tar.gz`、`phases.tsv`
和 `phases.json`。

同一 boot、`0.1.0-16~hevc-b5` 和四字节长度前缀下，仅在 `-i` 前切换 `-threads:v 1`。
两组功能轮各匹配 **120/120** 帧可见 NV12 SHA-256 和 PTS，自然 EOF，FBM 账本各关闭 120 项，
`vaEndPicture` 提交线程数为默认 **9**、显式单线程 **1**。默认线程首轮无读回 **44.216 fps**。
单线程首轮输出 58 帧后退出 `251`，VE0／VE2 IRQ 增量为 `+60/+0`。交错计时停在第一对。

沿用失败轮命令，仅开启 `A1_AUDIT=1` 单独复跑，复现 58 帧、退出 `251` 和 `+60/+0`。第二个 IDR
（AU 61）打包成功，请求的 backing 与 AU 55 持有的映射同为 dev／ino `9/6671`。AU 55
已完成显示侧归还，SDK 在 reset 中才归还。`map_busy` 使 AU 61 在入队前返回 VA 状态 23。
两次失败均释放 **60/60** 个 IOVA，私有 SDK 与暂存均已清理。
见 `.qa/standard-va-hevc-b-framing/threads-ab-31/` 的 `results.jsonl` 和
`.qa/standard-va-hevc-b-framing/threads-diag-31/` 的 `ffmpeg.log`、`process.json` 和 `board.log`。

隔离包 `0.1.0-16~hevc-b6` 将独立 `IDR_N_LP` 的忙目标延迟到当前 AU 的 FBM 请求再绑定。
同片四字节长度前缀的单输入线程诊断以 `eos=0` 正常提交 AU 61。SDK 先归还已交还显示侧的
AU 55，驱动解绑后才把同一 DMA-BUF 和 IOVA 交给 AU 61。AU 59、58 分别在 AU 61、62
交还显示侧。原版 FFmpeg 无读回交付 **120/120** 帧，输出 PTS 全部匹配并自然 EOF。
SDK 显示侧在流末仍留有 AU 118、119，两张图由退出 reset 收回。
驱动关闭 120 笔 FBM 租约，实做 **119/119** 个 IOVA GET／FREE 和 **1** 次移交。
诊断退出 0，VE0／VE2 IRQ 为 `+120/+0`。见 `.qa/standard-va-hevc-b-busy-idr/diagnostic/`。

b6 在同一 boot 用原版 FFmpeg 7.1.5 复测输入线程 A/B。两组各匹配 **120/120** 帧可见
NV12 SHA-256 和 PTS，均自然 EOF，120 次 `vaEndPicture` 和 PRIME2 导出均成功，FBM 租约全部归还。
功能轮记录的 `vaEndPicture` 线程数为默认 9、单输入线程 1。

正式计时按 A1、B1、B2、A2、A3、B3 交错。两组命令仅在 `-i` 前相差 `-threads:v 1`，
均使用 `wrapped_avframe -f null`。每轮以实际交付的 120 帧除以进程墙钟。

| 输入线程 | 三轮 fps（各组顺序） | 中位 fps | 最慢 fps | 最慢轮超出两秒预算 |
| --- | --- | ---: | ---: | ---: |
| A 默认 | 43.519／44.698／44.241 | 44.241 | 43.519 | 757.419 ms |
| B `-threads:v 1` | 49.365／48.288／51.515 | 49.365 | 48.288 | 485.099 ms |

B 组最慢轮提高 **10.96%**，仍低于 UHD60。B 组三轮分别移交 1 次同对象映射，各做 119/119 次
物理 GET／FREE，A 组三轮均为 120/120。两组均关闭 IOVA 空闲缓存。正式八轮均退出 0，
VE0／VE2 IRQ 每轮 `+120/+0`，SDDM 同一 PID，私有 SDK 与暂存已清理。
首次功能批的 `hwmap` 日志打断一条 End 成功记录，修正该记录的解析后用同一包通过。
原始回包保存在 `.qa/standard-va-hevc-b-busy-idr/formal/`，正式结果见 `formal-r2/` 的
`results.jsonl` 和 `board.log`。

在同一 boot 复用 b6 正式最慢轮 `formal-r2:timed-B2` 的命令，单独用既有 AArch64 探针采样。
FFmpeg 交付 **120/120** 帧并自然 EOF，120 次 `vaEndPicture` 在同一线程，探针记 1,164 条、
丢失 0 条。诊断进程墙钟 **2,435.564 ms**。以下区间互不重叠，IOVA 按实际调用所在的窗口计入。

| 区间 | 次数 | 墙钟 |
| --- | ---: | ---: |
| `WAIT_VE_DE` | 120 | 1,607.434 ms |
| `NO_BITSTREAM` 后的 2 ms 休眠 | 126 | 259.016 ms |
| 匹配命名空间 `libVE` 的 IOVA GET／FREE | 154／154 | 142.831 ms |
| 相邻 `vaEndPicture` 间隙 | 119 | 80.742 ms |
| 首 End 前其余耗时 | — | 198.716 ms |
| End 内其余耗时 | — | 127.733 ms |
| 末 End 后其余耗时 | — | 19.092 ms |

AU 1 重试 7 次，后续 119 个 AU 各 1 次。126 次休眠均在同线程配对到 `VideoEngineDecode`
返回 `rc=5`，请求时长合计 252 ms。VE 等待中位 **13.418 ms**，End 间隙中位／p95
**0.433／2.134 ms**。IOVA 中 **119.093 ms** 位于 End 内、已探测的 `VideoEngineDecode`
调用之外。驱动自报 **119/119** 次 GET／FREE 和 **1** 次移交，AU 61 是唯一没有 GET 的 AU。

驱动下一处可优化的开销是长度前缀路径的重试休眠。按当前 AU 的有效 SBM 发布时间核对
2 ms 窗内的可提前量。诊断墙钟扣去全部重试休眠仍为 **2,176.548 ms**。
板测和分账均退出 0，VE0／VE2 IRQ 为 `+120/+0`，SDDM 同 PID，私有 SDK 和暂存已清理。
见 `.qa/standard-va-hevc-b-busy-idr/phases-31/` 的 `report.tar.gz`、`phases.tsv` 和 `phases.json`。

同一 b6 单输入线程无读回配置补采 SBM 发布。沿用 length4 探针的环形解析和时间戳，
补上对 wakeup anchor 的同命名空间调用观测。**120/120** 对提交和 `addFramePic` 有效发布
按 SBM、环基址及容量、VCL 环偏移、长度、NAL 类型和个数唯一配对，包含 11 个跨环 VCL。
原版 FFmpeg 交付 120 帧、自然 EOF，板测和分账均退出 0。诊断墙钟 **2,403.667 ms**，
探针记录 1,292 条、丢失 0 条，VE0／VE2 IRQ 为 `+120/+0`，驱动 IOVA 119/119、移交 1 次。

本轮 70 次 `NO_BITSTREAM` 后休眠共 **144.034 ms**，发布返回后还实际休眠 **137.303 ms**。
对每次休眠截在入口加 2 ms 和实际结束的较早处，再扣去同 AU 发布返回前的部分。
68 个 AU 的余量共 **133.391 ms**，按发布入口计算的上界为 **133.504 ms**。其中首次重试
覆盖 67 个 AU、**131.391 ms**，后续重试来自首个 IDR、**2.000 ms**。70 次空读均在同一 AU
发布返回前开始，其中 9 次跨过发布返回。先前的 **259.016 ms** 来自单独的相位采样，
本轮占比以 **144.034 ms** 为分母。确认可安全缩短的时长还需用提前重试验收当前 AU 的完成与归还。

旧探针首轮硬解 120 帧，漏记 anchor 转接的发布。补上绑定后首轮在 AU 62 入队前返回 VA 23，
该回包配对了前 61 个 AU，67 次休眠 **137.940 ms**，原截止前余量 **116.267 ms**。
原样复采通过。各轮的私有 SDK 与暂存均已清理，回包保存在
`.qa/standard-va-hevc-b-busy-idr/{publication-31,publication-31-r2,publication-31-r3}/`。
完整轮的 `publication.tsv` 保存逐 AU 记录，`publication.json` 另含逐次重试时间戳。

隔离包 `0.1.0-16~hevc-b7` 在 length4 路径复用同 AU、同代次的有效发布，每个 AU 最多提前调用一次。
原 2 ms 截止和 64 次常规调用上限保留。两组单线程功能轮各通过 120/120 帧可见 NV12 像素、
PTS、自然 EOF、PRIME2 和 FBM 账本。开启组有 **44** 次逐 AU 核实的提前入口，全部完成同一 FBM
图像并归还，入口比截止早 **0.343–1.999 ms**，中位 **1.929 ms**。

b7 首对无读回为关闭 **48.339 fps**、开启 **53.982 fps**。计时 B2 输出 60 帧后退出 251。
同命令开启 A1 审计复现了 AU 62 的映射冲突，目标与 AU 59 同为 dev／ino `9/9848`。
AU 59 在 IDR 61 后已归还显示侧，SDK 归还发生在退出 reset 中。通过轮中，当 AU 62 使用另一
DMA-BUF 时，SDK 会在新 FBM 绑定前自然归还 AU 59。见 `.qa/standard-va-hevc-b-length4-reentry/`
的 `function-31/early.json`、`timing-31/` 和 `audit-31/`。

隔离包 `0.1.0-16~hevc-b8` 将延迟绑定覆盖到独立 IDR 成功后的第一张已校验单片 P。
目标须属于前一 GOP，显示侧已归还，实际 SDK 返回并解绑后才可移交同一映射。
宿主定向回归验证了 AU 59 到 AU 62 的移交和拒绝条件，arm64 `make deb` 退出 0。
初次实板无读回审计和六轮正式计时各发生一次 IDR 映射移交。

同一 b8 包和 FFmpeg 单输入线程无读回命令在 CPU 7 的单核诊断中复现 AU 62 请求 AU 59 的
同一 DMA-BUF。AU 59 在 AU 61 已由显示侧归还，开始 AU 62 时 SDK 仍持有该缓冲。
AU 62 入队后收到运行中 `sdk_return(valid=1)`，随后 `detach(cause=returned)`，
以相同 dev／ino `9/10413` 和 IOVA `0xde000000` 绑给 AU 62。新绑定的图像以 `rc=1` 完成，
`vaEndPicture` 返回 0。FFmpeg 无读回交付 **120/120** 帧，零解码错误，自然 EOF，
FFmpeg、板测和账本复核均退出 0。驱动记录 **118/118** 次 IOVA GET／FREE 和 **2** 次映射移交，
VE0／VE2 IRQ 为 `+120/+0`。板端已清退，见 `.qa/standard-va-hevc-b-length4-reentry-busy/audit-31-cpu/`。

复跑可用 `--single-cpu` 让 FFmpeg 从启动器继承单核亲和性。命令使用新的回包目录。

```sh
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B \
  .qa/standard-va-hevc-b-length4-reentry/audit-failure.py \
  --locked --b8 --single-cpu audit-31-cpu-replay
```

两组各过 **120/120** 帧可见 NV12 SHA、原 PTS、自然 EOF、PRIME2、`vaEndPicture` 和
FBM 归还。开启组 **72** 次在同一 AU 有效发布后实际提前进入 `VideoEngineDecode`，
返回 `rc=1` 70 次、`rc=3` 2 次。完成图像与实际绑定一致，入口比原截止早
**0.441–1.998 ms**，中位 **1.918 ms**。其中 1 次在后续重试窗口发生。开启组另外保留了
**6** 次常规等待，逐次均至少 2 ms。

正式两组用同包、同一 boot 和原版 FFmpeg 单输入线程，仅切换提前重试，按 A1、B1、B2、
A2、A3、B3 交错。计时从进程启动到退出，每轮交付 120 帧，使用 `wrapped_avframe -f null`。

| 提前重试 | 三轮无读回 fps（各组顺序） | 中位 fps | 最慢 fps | 最慢轮超出两秒预算 |
| --- | --- | ---: | ---: | ---: |
| 关闭 | 49.163／48.857／49.136 | 49.136 | 48.857 | 456.127 ms |
| 开启 | 54.222／54.476／54.178 | 54.222 | 54.178 | 214.929 ms |

开启组三轮各有 **120** 次提前调用完成，最慢轮吞吐提高 **10.89%**，墙钟少 **241.198 ms**，
仍低于 UHD60。两组功能及六轮计时均退出 0，各轮 VE0／VE2 `+120/+0`，SDDM 同 PID，
私有 SDK 和暂存均已清理。见 `.qa/standard-va-hevc-b-length4-reentry-busy/`
的 `function-31/early.json`、`audit-31/ffmpeg.log` 和 `timing-31/results.jsonl`。

复用 b8 正式最慢轮 `timed-B3` 的原版 FFmpeg 命令，在同一 boot 用现有相位探针单独采样。
硬解交付 120/120 帧并自然 EOF，进程墙钟 **2,178.108 ms**，完成 47 次提前重试，
探针共记录 961 条、丢失 0 条。匹配命名空间的 `libVE` 有 154 次 GET、154 次 FREE，
分别占 **57.143 ms**、**85.385 ms**，合计 **142.528 ms**。其中 `vaEndPicture` 内
**126.466 ms**（`VideoEngineDecode` 内 7.258 ms），首 End 前 **0.491 ms**，末 End 后
**15.572 ms**。驱动自报 IOVA 为 119/119，移交 1 次。

119 个相邻 `vaEndPicture` 的间隙合计 **81.790 ms**，中位 **0.433 ms**，p95 **2.088 ms**。
间隙内 IOVA 调用为 0，两项合计占 **224.318 ms**。FFmpeg、板测和分账均退出 0，
VE0／VE2 IRQ 为 `+120/+0`，SDDM 同 PID，私有 SDK 和暂存已清理。
见 `.qa/standard-va-hevc-b-length4-reentry-busy/phases-31/` 的 `report.tar.gz`、`phases.tsv` 和 `phases.json`。

隔离包 `0.1.0-16~hevc-b9` 在 A1 length4 显式开启 IOVA 缓存时，每个上下文最多保留 4 个
双侧归还并解绑的空闲映射。两组都用单输入线程和提前重试，仅切换 IOVA 复用开关。
功能轮各过 **120/120** 帧可见 NV12 SHA、原 PTS、自然 EOF、PRIME2、End 和 FBM 归还。
关闭组 GET／FREE **120/120**，开启组 **52/52**。开启组核对了 **68** 次空闲复用，每次均在
先前的 AU 完成双侧归还和解绑后，按同一 DMA-BUF、映射 fd、IOVA 及偏移重新绑定。
例如 AU 4 由显示侧归还，SDK 在 AU 5 归还并解绑，AU 6 以 dev／ino `9/11217`、
IOVA `0xe1000000` 绑定新图。已空闲映射保留数在 End 返回时最多为 4。

功能通过后，同一 boot、同包按 A1、B1、B2、A2、A3、B3 交错执行原版 FFmpeg
`wrapped_avframe -f null`。每轮交付 120 帧并自然 EOF，从进程启动至退出计时。

| IOVA 复用 | 每轮 GET／FREE | 三轮 fps（各组顺序） | 中位 fps | 最慢 fps |
| --- | ---: | --- | ---: | ---: |
| 关闭 | 118／118 | 54.188／53.631／54.539 | 54.188 | 53.631 |
| 开启 | 7／7 | 57.567／57.244／57.791 | 57.567 | 57.244 |

开启组每轮的 GET 和 FREE 均减少 **94.07%**，最慢吞吐提高 **6.74%**，最慢轮用时
**2,096.301 ms**，超出两秒预算 **96.301 ms**。功能、账本复核和六轮计时均退出 0，
各轮 VE0／VE2 IRQ 为 `+120/+0`，私有 SDK 与暂存均已清理。
见 `.qa/standard-va-hevc-b-iova-reuse/` 的 `function-31/function-B-ownership.json`、
`function-31/function-B.log` 和 `timing-31/results.jsonl`。

同一 boot 按 b9 复用开启组正式最慢轮 `timed-B2` 的原版 FFmpeg 命令单独采样。硬解交付
120/120 帧并自然 EOF，完成 119 次提前重试。诊断进程墙钟 **2,083.946 ms**，探针记录
809 条、丢失 0 条。以下区间互不重叠，IOVA 按实际调用窗口归入该项。

| 区间 | 墙钟 |
| --- | ---: |
| 进程启动至首 End，扣除 IOVA | 197.298 ms |
| `WAIT_VE_DE`，120 次 | 1,623.039 ms |
| 相邻 `vaEndPicture` 间隙，119 个 | 84.477 ms |
| 匹配命名空间 `libVE` 的 IOVA GET／FREE | 28.895 ms |
| End 内其余耗时 | 110.350 ms |
| 末 End 后其余耗时 | 39.886 ms |

进程启动至首个 `vaEndPicture` 入口共 **197.786 ms**，其中 4 次 IOVA GET 占 **0.488 ms**。
匹配 `libVE` 的 42 次 GET 和 42 次 FREE 分别占 **12.063 ms**、**16.833 ms**，
FREE 全部在末 End 后。驱动自报 GET／FREE 为 **7/7**，映射复用命中 113 次。提交间隙
中位 **0.458 ms**、p95 **2.139 ms**，期间 IOVA 调用为 0。

首 End 前是本轮最大的独立软件区间。下一处优先用已有加载器探针拆分 ELF 装载与重定位，以及
`la_preinit` 后至首 End 的输入和 VA 初始化。相同 FFmpeg 二进制的 I/P 诊断曾记录常规重定位
**110.274 ms**，见 `.qa/hevc-main10-loader-boundaries/diagnostic/`。
本轮板测和分账均退出 0，VE0／VE2 IRQ `+120/+0`，SDDM 同 PID，SDK 和暂存已清理。
见 `.qa/standard-va-hevc-b-iova-reuse/phases-31/` 的 `report.tar.gz`、`phases.tsv` 和 `phases.json`。

沿用 b9 `timed-B2` 的原版 FFmpeg 命令和环境补采启动分段。加载器 SHA-256 与已解析的
Build ID `d7be73c7b2bf2531fb3e11318f0949141af7063a` 对应。依赖映射和常规重定位的四个
进程专属硬件执行采样点各命中一次，地址及指令字吻合，丢样 0。同钟审计记录
`la_preinit` 和第一个实际 `vaEndPicture`。

| 启动区间 | 本轮墙钟 |
| --- | ---: |
| exec 停住至采样器放行 | 19.242 ms |
| `_dl_map_object_deps` 依赖映射 | 39.775 ms |
| `dl_main` 常规重定位循环 | 108.798 ms |
| `la_preinit` 前其余耗时 | 25.689 ms |
| `la_preinit` 至首个 `vaEndPicture` | 46.175 ms |

本轮启动总计 **239.680 ms**，扣除观测到的探针架设停顿后为 **220.438 ms**。
先前的 **197.786 ms** 来自独立相位采样，上表各区间取本轮同钟的时间戳。
`la_preinit` 之后，`avformat_find_stream_info` 占 **1.657 ms**，`vaInitialize` 占
**24.334 ms**，打开 DRM render node 和 `vaGetDisplayDRM` 共 **0.119 ms**，
至首 End 的其余耗时为 **20.066 ms**。

板测、四点采样和离线分账均退出 0。原版 FFmpeg 交付 **120/120** 帧、零解码错误并自然 EOF，
VE0／VE2 IRQ `+120/+0`，SDDM 同 PID，板端已清退。
见 `.qa/standard-va-hevc-b-iova-reuse/loader-31/` 的 `trace.json`、`startup.log`、
`observe.log` 和 `loader-breakdown.json`。

复算 `phases-31` 的首个 `vaEndPicture` 得 **81.701 ms**。VE 等待 **14.203 ms**，
32 次 IOVA GET 合计 **9.045 ms**，`VideoEngineDecode` 内剔除两项后剩 **52.670 ms**，
End 内引擎外剔除 IOVA 后剩 **5.783 ms**。

同一 `timed-B2` 命令加测匹配 SDK 的 FBM 和分配入口。首个 `vaEndPicture` 为 **89.869 ms**，
以下均取该轮 `CLOCK_MONOTONIC` 时间戳。

| 首 End 内的区间 | 墙钟 | 已归因 |
| --- | ---: | --- |
| SDK `FbmCreate` | 51.900 ms | DMA-heap 分配 16.600 ms、CPU 映射 3.678 ms、IOVA GET 5.693 ms、其余 25.928 ms |
| `VideoEngineDecode` 内建池之外 | 21.463 ms | VE 等待 14.233 ms，另有 20 次 `1,306,624 B` 分配 |
| End 内 `VideoEngineDecode` 之外 | 16.506 ms | IOVA GET 0.808 ms，其余含外层 SDK 调用 |

唯一的 `FbmCreateBuffer` 占 **51.896 ms**，成功申请 11 个 `15,644,160 B` DMA-BUF，
合计 `172,085,760 B`，并按返回的 fd 与长度逐个匹配 CPU 映射。匹配 SDK 的
`HevcSetNewRef` 将 `VConfig` 中的显示持有数和流畅解码附加数计入建池数。b9 对两项各传 2。

实测命令为 `flock -x /tmp/opencode/remote-192.168.2.163 python3 -B .qa/standard-va-hevc-b-iova-reuse/fbm.py --locked`。
板测与分账均退出 0，两套探针分别记录 817 条和 72 条，丢失均为 0。硬解交付 **120/120** 帧，
零解码错误，自然 EOF，VE0／VE2 IRQ `+120/+0`，SDDM 同 PID，板端已清退。
见 `.qa/standard-va-hevc-b-iova-reuse/fbm-31/` 的 `board.log`、`report.tar.gz` 和 `first-fbm.json`。

同片隔离包 `0.1.0-16~hevc-b10` 在 A1 路径上对照 `nDecodeSmoothFrameBufferNum` 的 2 和 1。
两组共用同一包、SDK 和原版 FFmpeg 命令，使用四字节长度前缀、提前重试和 IOVA 复用。
匹配的 `FbmCreateBuffer` 记录从 11 个减为 10 个 `15,644,160 B` 缓冲。两组各通过 120/120 帧
可见 NV12 像素、PTS、自然 EOF、End 和 PRIME2，120 笔租约全部关闭。两组均有 115 张在运行中
完成双侧归还、5 张在退出时由 SDK reset 收回，其中 AU 118、119 此前未从 SDK 显示侧出队。

功能门通过后，同一批双锁内按 `A1 B1 B2 A2 A3 B3` 交错三对。计时为原版 FFmpeg
`wrapped_avframe -f null` 交付 120 帧除以进程墙钟。

| 流畅解码附加数 | 三轮 fps | 中位 fps | 最慢 fps | 最慢轮超出 2 s |
| ---: | --- | ---: | ---: | ---: |
| 2（A） | 57.102／57.653／57.513 | 57.513 | 57.102 | 101.485 ms |
| 1（B） | 58.280／57.717／55.728 | 57.717 | 55.728 | 153.298 ms |

两组最慢轮均低于 UHD60。按最慢轮判定，减少一个缓冲后吞吐下降 **2.41%**，建池申请减少
`15,644,160 B`。计时各轮驱动 GET／FREE 为 7/7，映射命中 113 次。八轮各退出 0、
VE0／VE2 IRQ `+120/+0`，SDDM 批内同 PID，板端已清退。`make deb` 和宿主 `rust-check-submit`
亦退出 0。实测入口为 `flock -x /tmp/opencode/remote-192.168.2.163 python3 -B .qa/standard-va-hevc-b-smooth1/run.py --locked`。
原始记录见 `.qa/standard-va-hevc-b-smooth1/ab-31/`。

原 `timed-B3` 比 `timed-A3` 多 **66.820 ms**。复用两轮的原版 FFmpeg 命令和环境，
仅给子进程加载现有相位探针，同批交错采三对。下表为每对的 B−A（ms），正值表示 B 更慢。

| 对次 | 进程墙钟 | 启动至首 End | VE 等待 | 同 AU 重试间隙 | 相邻 End 提交间隙 | 其余 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | −1.473 | +2.148 | +14.635 | +0.387 | −10.320 | −8.323 |
| 2 | −12.674 | +6.239 | +4.658 | −9.159 | −3.301 | −11.111 |
| 3 | +12.845 | +1.186 | +13.548 | +0.771 | −1.886 | −0.775 |

原时差在本批相位采样中未重现。B 在第三对慢 **12.845 ms**，主要落在 `WAIT_VE_DE`，
由 **1,615.281 ms** 增至 **1,628.829 ms**。重试间隙取同一 AU 中 `NO_BITSTREAM`
返回至下次 `VideoEngineDecode` 入口，表中扣除了其中已单列的 IOVA 时间。六轮 `nanosleep`
采样均为 0，间隙仍覆盖绝对时钟等待、唤醒和调用间的其它工作。

六轮各有 120 次真实 `vaEndPicture` 和 120 次 VE 等待，交付 120 帧，零错误，自然 EOF。
驱动 IOVA GET／FREE 均为 7/7，探针零丢样，实板和分账均退出 0。VE0／VE2 每轮 IRQ
`+120/+0`，SDDM 批内同 PID，板端已清退。
实测入口为 `flock -x /tmp/opencode/remote-192.168.2.163 python3 -B .qa/standard-va-hevc-b-smooth1/phases.py --locked`。
见 `.qa/standard-va-hevc-b-smooth1/phases-31/` 的 `report.tar.gz`、`board.log` 和 `phase-comparison.json`。

#### 十一面方案的逐 AU 分账

用上批十一面组三份原始回包复算。每轮 120 个 `vaEndPicture` 各配对一次 `WAIT_VE_DE`。
相邻 End 间隙按上一个 End 返回至下一个 End 入口计算。

| 相位轮 | VE 等待合计 | `NO_BITSTREAM` 次数 | 同 AU 重试间隙 | 相邻 End 间隙 | 启动至首 End |
| --- | ---: | ---: | ---: | ---: | ---: |
| A1 | 1,609.803 ms | 125 | 18.353 ms | 96.174 ms | 195.106 ms |
| A2 | 1,615.410 ms | 126 | 17.567 ms | 89.935 ms | 198.375 ms |
| A3 | 1,615.281 ms | 126 | 17.852 ms | 87.735 ms | 195.750 ms |

首个 AU 占重试间隙约 14 ms，其余 119 个 AU 合计 3.530–4.311 ms。相邻 End 的
间隙中位数为 0.440–0.466 ms，AU2–7 之前的六个间隙合计 27.503–34.727 ms。
历史最慢轮距两秒预算 101.485 ms。SDK 重试间隙本身小于这段差值，因此用进程亲和性
对照验证 CPU 调度能节省多少墙钟。板端 CPU 6、7 容量为 1024，CPU 0–5 为 385。

首轮继续使用 b10 和同一份 A1。A 继承 CPU 0–7，B 只用 CPU 6、7，两臂均为 11 面。
A 通过 120/120 可见像素、PTS 和自然 EOF。B 在 AU11 选择了 AU9 的同一 DMA-BUF，
当时显示侧已归还，SDK 仍持有。驱动在入队前返回 VA 23，FFmpeg 退出 251，交付 8 帧。
A 的 AU11 选到另一块 DMA-BUF，在入队后观察到 SDK 先归还 AU9，再绑定 AU11。
首轮采集退出 1，VE0 IRQ 分别增加 120 和 10，板端已清退。见
`.qa/standard-va-hevc-b-smooth1/affinity-31/` 的 `board.log`、`function-A.log` 和 `function-B.log`。

隔离包 `0.1.0-16~hevc-b11` 允许通过 RPS 校验的 A1 单片 P/B 先入队，再绑定当前图。
绑定同一 DMA-BUF 前，仍由 SDK 回调确认旧图归还并完成解绑。
同包复验两种亲和性，两组各 120/120 可见 NV12 像素、PTS、End 和 PRIME2，自然 EOF。
两轮功能账本均关闭全部租约，未触发同 AU 延迟绑定。

单独补采一对 b11 相位。CPU 6、7 组在启动至首 End 和首 End 非等待部分分别少用
30.539 ms 和 10.060 ms，VE 等待多 9.831 ms，相邻 End 间隙多 2.986 ms。
两轮各完成 120 次 End 和 VE 等待，板端采集退出 0。控制机将两臂的缓冲配置误校为
2／1，修正为 2／2 后用同一回包复核退出 0。原始相位记录位于
`.qa/standard-va-hevc-b-smooth1/affinity-phases-31/`。

定向功能轮使用同一份 b11 和 A1 样片，在 CPU 6、7 上运行原版 FFmpeg。持续以 0.25 倍速
读入、初始突发窗口设为 1 ms 时，AU11 选中了 AU9 的 surface 2，DMA-BUF 的
`dev/ino` 为 `9/22421`。AU10 已归还 AU9 的显示租约，AU11 入队时 SDK 仍持有 AU9。
SDK 在 AU11 的解码调用中归还 AU9，驱动解绑后沿用原 IOVA `0xec000000` 绑定 AU11，
随后收到当前图完成，End 返回 0。持续节流到 AU62 时，它选中的 AU58 仍由 SDK 持有，
也没有显示归还记录，驱动在入队前拒绝该目标。FFmpeg 退出 251，前 60 帧可见 NV12 和 PTS 全部匹配。
见 `.qa/standard-va-hevc-b-smooth1/au11-paced-31-burst/function-B.log`。

在同一次功能轮中，只将原片前 14 个 AU 的供给间隔设为 85 ms，随后让 FFmpeg 读完原片。
AU11 再次选中 AU9 的 surface 2、DMA-BUF `dev/ino=9/24411`、IOVA `0xec000000`。
AU10 归还了 AU9 的显示租约。AU11 遇到旧图仍由 SDK 持有后入队，SDK 归还 AU9，
驱动解绑旧图，再将同一对象绑定到 AU11。对应 `function-B.log` 第 2664、2678–2679、
2681–2682 和 2685–2686 行。AU11 的 End 返回 0。AU62 选用了 AU51 已归还的缓冲，End 也返回 0。

原版 FFmpeg 自然 EOF，**120/120 帧**的 UHD 可见 NV12 哈希和 PTS 与参考逐帧一致，
120 次 `vaEndPicture` 和 PRIME2 导出均成功。整片记录到 3 次同 AU 交接，120 笔租约全部关闭。
离线复核与双锁采集均退出 0，VE0／VE2 IRQ `+120/+0`，两引擎已休眠，板端暂存已清退。
见 `.qa/standard-va-hevc-b-smooth1/au11-paced-prefix14-31-r2/` 的 `au9-au11-verified.json`、
`function-B.framehash.log` 和 `board.log`。

两轮的 VA 参考列表说明了 AU58（P，POC 59）在哪些图中用于预测。AU59 和 AU60 分别将
它列在 `L1[0]` 和 `L1[1]`。AU61 是新 GOP 的 IDR，参考列表为空。AU62（P，POC 4）
只通过 `L0[0]` 引用 AU61（POC 0），L1 为空。AU62 是否能写 AU58 的 DMA-BUF，还取决于
CedarC 的显示归还和解码端归还。以下行号来自两轮各自的 `function-B.log`。

| AU58 的租约 | 持续慢速，AU62 选中 AU58 的 `9/22457` | 首段节流，AU62 使用另一对象 `9/24446`，AU58 为 `9/24448` |
| --- | --- | --- |
| AU61 结束 | 显示侧归还 AU59，随后队列为空（3863–3864） | 同样归还 AU59，队列为空（3864–3865） |
| AU62 绑定与完成 | 旧图 `complete=1 sdk=0 display=0`，入队前拒绝（3878–3879），End 23 | 绑定先前由 AU51 归还的目标，解码完成（3882、3887、3890） |
| AU58 的显示归还 | 至清退仍为 `display=0`（3887） | AU62 解码完成后 `display_put` 返回 0（3892） |
| AU58 的 SDK 归还与解绑 | reset 内归还（3883），随后按 `cause=reset` 解绑（3887） | AU63 入队（3905）后归还并按 `cause=returned` 解绑（3906–3907） |

在成功轮中，AU58 到 AU63 才具备双侧归还并解绑的证据，晚于 AU62 的绑定点。按当前 SDK
和同步 End 合同，慢速轮遇到该对象时应保留 VA 23。VA 参考列表见 `au11-paced-31-burst/`
的 `function-B.trace.063156.thd-0x00056932` 第 11875–11893、11991–11995 行，以及
`au11-paced-prefix14-31-r2/` 的 `function-B.trace.083237.thd-0x0005fe82` 第 11977–11995、
12093–12097 行。

#### 原装 OMX 在 AU62 的取面顺序

在同一 boot 和同一套 CedarC 库下，原装 `omxhevcvideodec` 解码同一份 A1 原片。
输入按慢速 VA 失败轮前 62 次 `vaEndPicture` 的入口间隔调度，其后按原片 DTS 和
0.25 倍输入速率继续。AU58 至 AU62 的 VA 入口间隔合计 **267.146 ms**，OMX 实际
`SubmitVideoStreamData` 入口间隔合计 **267.153 ms**。启动时首图遇到 1,000 次空 FBM 请求，
前 62 个 AU 相对各自首次提交的时序偏差最大为 1.130 s，至 GOP 边界已追上输入节奏。

按原片的 VCL 指纹、长度和 NAL 类型识别 AU，再以同一 FramePic、PTS 和线程上的
`HevcSetNewRef` 调用窗口识别其 FBM 请求。下表以 AU62 首次请求主输出缓冲的入口为零点。

| 相对时间 | 原装 OMX 事件 | `observe.jsonl` 行 |
| ---: | --- | ---: |
| −652.463 ms | 显示侧归还 AU52 的槽 12（`dev/ino=9/25512`） | 2967 |
| −601.349 ms | SDK 归还同一槽 12 | 3019 |
| 0 | AU62（POC 4）首次请求就取得槽 12。AU58（POC 59）仍使用同池的槽 8（`9/25508`） | 3609–3610 |
| +16.504 ms | AU58 的 `ReturnPicture` 正常返回，内层 `FbmReturnPicture` 返回 0 | 3620–3621 |
| +66.633 ms | SDK 在 AU63 的解码调用中归还 AU58，随后 AU63 请求并取得槽 7 | 3673–3674 |

原装 OMX 能选择池中已归还的图。慢速 VA 轮中，客户端为 AU62 指定了仍由 SDK 持有、
尚无显示归还记录的 AU58。原装 OMX 交付 120/120 帧，输出 PTS 与原片一致，丢帧 0，自然 EOS。
采集及离线对账均退出 0，VE0／VE2 IRQ `+120/+0`，SDDM 批内同 PID，板端已清退。
原始记录和逐 AU 对账见 `.qa/hevc-omx-a1-boundary/hil-31/` 的 `observe.jsonl`、
`au-boundary.json` 和 `board.log`。

#### FFmpeg 在 AU62 前如何选面

持续慢速失败轮中，AU58（POC 59）和 AU62（POC 4）的 VA 当前解码目标都是 `0x1e`。
FFmpeg 先在输出线程同步 `0x1e`，以只读 PRIME2 导出 AU58。解码线程随后将 `0x1e`
传给 `vaBeginPicture`。该轮三个线程的 libva trace 共记录 62 次 Begin、62 次 End、
60 次 Sync、60 次导出，`vaQuerySurfaceStatus` 为 0 次。上下文创建时 `num_render_targets=0`。

FFmpeg 7.1.5 的 VAAPI 帧池在最后一个 `AVBufferRef` 释放时，通过 `pool_release_buffer`
将条目放回空闲链表头。`av_buffer_pool_get` 优先取链表头，仅在链表为空时申请新面。
HEVC 提交从当前帧的 `data[3]` 取得已选好的 ID。`vaBeginPicture`、`vaRenderPicture`
或 `vaEndPicture` 返回 BUSY 或解码错误时，FFmpeg 将错误传给调用方。这条路径没有重选
表面的重试。`-extra_hw_frames` 的增量只用于初始容量非零的池，本次为动态 VA 池。
见上游 [缓冲池](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavutil/buffer.c#L345)、
[VAAPI 取帧](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavutil/hwcontext_vaapi.c#L713)、
[HEVC 目标](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavcodec/vaapi_hevc.c#L143)和
[提交错误处理](https://github.com/FFmpeg/FFmpeg/blob/n7.1.5/libavcodec/vaapi_decode.c#L169)。

同片、同包和同一慢速命令复测，直接采集 libavutil 在池锁内完成入链和出链的事件。
下表以 AU62 的 `vaBeginPicture` 入口为零点，均为同一进程的单调时钟。

| 相对时间 | 调用线程 | surface `0x1e` 的事件 |
| ---: | --- | --- |
| −48.581 ms | 输出线程 427810 | `vaSyncSurface` 成功返回 |
| −48.558 ms | 输出线程 427810 | AU58 的 `vaExportSurfaceHandle` 成功返回 |
| −42.385 ms | 输出线程 427810 | 最后一个软件引用释放，条目进入 VA 表面池的空闲链表 |
| −0.154 ms | 解码线程 427811 | 从同一池头取出同一条目，数据字段仍是 `0x1e` |
| 0 | 解码线程 427811 | AU62 以 `0x1e` 为目标开始提交 |

两次池操作之间相隔 **42.231 ms**。全轮 `vaQuerySurfaceStatus` 调用为 0 次。
AU62 入队前驱动核到 AU58 的 DMA-BUF `dev/ino=9/26274` 仍为 `sdk=0 display=0`。
首轮双审计器在加载时收到 SIGSEGV，VE IRQ 无增量。改用单审计器后取得上述 484 条事件，
零丢失，前 60 帧的像素与 PTS 全部匹配，AU62 End 返回 23，FFmpeg 退出 251，板端已清退。
见 `.qa/hevc-a1-ffmpeg-pool/hil-31-single/` 的 `pool-observe.jsonl`（第 476–482 行）、
`function-B.log`、`au58-au62-pool.json` 和 `board.log`。

原版 FFmpeg 通过私有帧池决定解码目标；驱动直到 Begin 才收到所选 ID。按现有同对象
写入和同步 End 合同，仅调整驱动的表面状态或 BUSY 返回值无法让该客户端改选空闲面。
客户端若能控制选面，可延长相应的软件引用或从其他可写目标中选择。保留原版客户端时，
该工况需要 SDK 在当前图绑定前完成旧对象的双侧归还。

#### AU62 前能否排空旧 GOP

对照慢速 b11 和原装 OMX 的实载 SHA，核对了匹配的九个 CedarC 库、OMX 组件和安装头
`vdecoder.h`。在这版 SDK 中，未找到 `eos=0` 时可由调用方在 AU62 绑定前排空旧 GOP、
取得 AU58 双侧归还并保留 AU61 参考图的接口。

| 候选入口 | 该版本实际处理的对象 | 对 AU58／AU61 的影响 |
| --- | --- | --- |
| `RequestPicture` / `ReturnPicture` | 已进入 FBM 显示队列的图像 | AU61 已取空该队列。AU58 此时还在 HEVC DPB 中。 |
| `SetVideoFbmBufRelease` / `RequestReleasePicture` / `ReturnReleasePicture` | 显示缓冲重配置与 backing 回收 | 已标记且空闲的槽进入 release 队列。`FbmFlush` 遇到解码器仍持有的槽会保留其持有状态。 |
| `DecodeVideoStream` / 私有 `HevcDecOutputAllPictures` | 取流返回 `NO_BITSTREAM` 后，HEVC 检查 EOS 才进入全部输出分支 | 全部输出循环没有旧 GOP 停止条件。另有在分辨率变化时触发的强制输出分支，A1 的两个 GOP 尺寸相同。 |
| 私有 `HevcOutputFrame` / `HevcReturnUnusedBuffer` | 前者按内部输出序列和 POC 选图，后者回收 DPB 标记已为零的条目 | 单主图路径向 FBM 发布图像后，仍需实际的显示归还与 SDK 归还。这两个函数使用私有 HEVC 上下文，组合调用缺少在 AU58 停止并保留 AU61 的接口保证。 |
| OMX Flush / `ResetVideoDecoder` / `ReopenVideoEngine` | 重置解码器或重新创建 codec 实例 | 慢速失败轮的 reset 回调同时归还 AU61 和 AU58，AU58 仍记录 `display=0`。AU62 唯一的 L0 参考是 AU61。 |

具体调用点在匹配的 `libawh265.so`（`6adc1bba…`）：常规完成调用 `HevcOutputFrame(ctx, 0)`
的位置为 `0xba28`，空输入路径在 `0xbbe8` 检查 EOS，随后在 `0xbc20` 调用全部输出函数。
慢速轮 `function-B.log` 第 3864、3878 和 3882–3883 行分别记录显示队列已空、同对象仍忙、
reset 归还新旧两图。`check-drain-api.py` 对照这些记录和匹配 ELF 的调用点，退出 0。
证据见 `.qa/standard-va-hevc-b-smooth1/drain-api-check.log`。原 b11 在该慢速工况返回 VA 23。
AU61 已解码时的定向归还仍待厂商提供 SDK 入口及归还契约。

#### A1 在 AU61 入队前归还旧 GOP

失败回包在 AU60 完成时还有 AU54、55、58、59、60 共五个旧绑定，
各自的图像写入已完成。AU58、59 尚无显示归还记录。该轮已由
`RequestPicture` 取出的 59 张图都有成功的 `ReturnPicture`。

隔离候选 `0.1.0-16~hevc-b11+slicereuse1+idrreset1` 将清退放在后续
独立 IDR 映射和入队之前。`LIBVA_CEDARC_HEVC_A1_IDR_RESET_DIAG=1`
只在既有 A1 length4 路径启用。提交前检查同一 FBM 池中旧图已完成、
实际 backing 和布局一致、显示持有与队列之和为零，且解码持有计数
与租约相符。reset 后核实同池的逐图 SDK 归还，再解绑并释放 IOVA。
失败分支保留租约到既有上下文清退，覆盖计数相符但缺少归还回调、
显示计数非零和正常归还的定向回归退出 0。源改动、交叉构建和 ABI
见 `.qa/hevc-main10-b-a1-10s/au62-boundary/package/`。

163 双锁下复用持续 `-readrate 0.25 -readrate_initial_burst 0.001`
的 A1 两秒原片及 CPU 6–7。AU61 入队前，匹配池的解码持有数由
**5** 变为 **0**，显示计数保持 **0**，空闲数由 **6** 变为 **11**。
五个旧绑定均收到同 backing 的 SDK 归还回调，并在 AU61 入队前
解绑和 FREE。AU62 再用 AU58 的 DMA-BUF `dev/ino=9/15457`，
实际 L0 只有在 reset 后完成的 AU61，后者的绑定保留到 AU62 完成。

原版 FFmpeg 的 120 次 `vaEndPicture` 和只读 PRIME2 导出均成功，
**120/120 帧**可见 NV12 匹配软件 `>>2` 参考，源 PTS 一致，自然
EOF。120 个 AU 均以 `eos=0` 完成。FBM 观察器核对同一个 11 槽池，
72 条记录零丢失，IOVA GET／FREE 为 14／14，VE0／VE2 IRQ
增量 `+120/+0`。采集及复算退出 0，23 项回包 SHA 匹配，末 IRQ
`100320/0` 并清退。见 `.qa/hevc-main10-b-a1-10s/au62-boundary/hil-1/`
的 `gop-review.json`、`candidate-function.log` 和 `fbm-check.json`。

```bash
q=.qa/hevc-main10-b-a1-10s/au62-boundary
candidate=fb350c7ac914cba7c64c6e1ff27ca029fc136e4833d409b013f49701d30b8532
python3 -B "$q/run.py" --check --candidate-sha256 "$candidate" hil-1
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B "$q/run.py" \
  --locked --candidate-sha256 "$candidate" hil-1
python3 -B "$q/review.py" "$q/hil-1"
```

#### 十一面方案的尾速

尾速复测使用原版 FFmpeg 7.1.5 的 `wrapped_avframe -f null`。`-stats_mux_pre` 每送入
muxer 一帧就输出帧号、PTS 和时基。控制端在板上用单调时钟为管道记录标时，取第 60 张到
第 120 张的墙钟差作为 60 张尾段帧的计时窗。

| FFmpeg 进程可用 CPU | 三轮尾速（fps） | 中位（fps） | 最慢（fps） |
| --- | --- | ---: | ---: |
| 0–7 | 70.438／70.746／70.877 | 70.746 | 70.438 |
| 6、7 | 71.592／71.433／71.519 | 71.519 | 71.433 |

两组最慢轮均超过 60 fps。六轮各交付 120 帧，输出 PTS 为 `i/60`，自然 EOF 且退出 0。
各轮 VE0／VE2 IRQ `+120/+0`，SDDM 批内同 PID，板端已清退。实测命令为
`flock -x /tmp/opencode/remote-192.168.2.163 python3 -B .qa/standard-va-hevc-b-smooth1/affinity-tail.py --locked`。
逐帧时间戳及退出状态见 `.qa/standard-va-hevc-b-smooth1/affinity-tail-31/` 的
`*-tail.jsonl`、`results.jsonl` 和 `board.log`。

##### b11 同源尾段的 VE、交付与归还

复用 A1 原片 `07f83cc9…` 和 b11 回包。按原包 DTS 序及唯一 PTS
关联 120 个 AU。显示帧 60 对应 AU58，显示帧 61–120 全部来自
AU61–120，含 1 I、15 P、44 B。仅按有序交付的 PTS 约束，
必须完成的最靠后输入 AU 比当前图最多晚 3 个位置。

六轮原版 FFmpeg `wrapped_avframe -f null` 逐帧复算如下。全程以
进程启动至退出计，尾窗以第 60 帧至第 120 帧的 muxer 交付记录计。

| CPU | 全程中位／最慢（fps） | 尾窗中位／最慢（fps） | 最慢全程超出 2 s（ms） |
| --- | ---: | ---: | ---: |
| 0–7 | 57.533／57.382 | 70.746／70.438 | 91.252 |
| 6、7 | 59.274／59.242 | 71.519／71.433 | 25.578 |

CPU 6、7 最慢的 B2 从进程启动至第 60 帧用 1,130.131 ms，
第 60 至 120 帧用 839.954 ms，第 120 帧至进程退出用 55.494 ms。
`affinity-phases-31` 两个相位进程中，各 120 个 End 都能以同线程和
调用区间匹配一次真实 `WAIT_VE_DE`。对应尾段输入的分账如下。

| CPU | AU61 End 入口至 AU120 End 返回（ms） | VE 等待（ms） | End 内其余（ms） | 59 段相邻 End 间隙（ms） |
| --- | ---: | ---: | ---: | ---: |
| 0–7 | 848.113 | 799.236 | 21.572 | 27.304 |
| 6、7 | 854.506 | 804.902 | 21.220 | 28.384 |

VE 等待占上述 End 窗约 94%。同 AU 重试间隙仅 1.485／1.416 ms，
该段探针记录的 IOVA GET／FREE 均为零。整片性能缺口集中在首段
和退出的墙钟。相位轮在首个 End 前分别用 **202.333／171.794 ms**，
首个 End 的非 VE 部分另用 **61.819／50.613 ms**。对应功能轮的
首次 `FbmCreate` 用 **38.142／37.408 ms**，均建 11 面。标准
VA 路径的分账重点是初始化、首图建池和提交间隙。

两组功能凭证各通过 120/120 帧像素、PTS 和同 AU 完成。对应尾段，
Cedar 显示侧取还 58/60，较本图解码序的中位／最大距离为 1.5／5 AU。
SDK 运行中归还 55/60，中位／最大距离为 2／9 AU。55 图运行中
双还，3 图到 reset 才双还。AU118 和 AU119 在 reset 时由 SDK 归还，
均有 FFmpeg PRIME2 导出与像素凭证。两组各有 11 帧在最后一个 End
返回后才进入 PRIME2 导出。导出属于带像素校验的功能轮，采用
libva 追迹时钟。

相位、功能与无追迹交付各用自身采集进程和时钟，按源 AU／PTS
关联。相位批与尾速批同 boot，SDDM PID 分别为 315751 和 342200。
合并账本和复算入口见 `.qa/hevc-main10-b-a1-tail-ledger/` 的
`account.json`、`account.py`、`phases.py` 和 `lifecycle.py`。

##### Main10 B A1 十秒原包交错对照

以原 A1 两秒片的压缩视频包拼接五遍。600 包的净荷 SHA、原
hvcC、PTS 和 DTS 周期均经核对，保留首 DTS `−512`（时基
`1/15360`）。十秒片为 3840×2160p60 HEVC Main10 High Tier
L5.2，含 10 I、150 P、440 B，压缩包净荷平均 **98.401352 Mbps**，
按显示 PTS 的一秒滑窗峰值 **99.334992 Mbps**。600 帧软件高位
NV12 参考采用 `>>2`，逐帧匹配已验原 A1 像素的五个周期。

从隔离源码重新交叉构建 `0.1.0-16~hevc-b11`，主包与原包逐字节
一致。两路沿用 163 当批的 CPU 亲和性和系统配置。VA 计时用原版
FFmpeg 的 `wrapped_avframe -f null`，OMX 计时用原装
`omxhevcvideodec` 到不限速 `fakesink`。分别在 muxer 前记录的
读取端和 OMX sink pad 标记交付时戳。

原版 FFmpeg 的只读 PRIME2 路径和原装 OMX 各与软件高位参考匹配
**600/600 帧**，自然 EOF／EOS。OMX 可见区域为 3840×2160，
分配高度为 2176。源 PTS 按 segment 换算，误差至多 1 ns。
计时沿用 CPU 0–7，取 `300 / (t600 − t300)`。保留首对有效计时，
并在同 boot、同运行库及配置下续跑剩余计划轮次。桌面 PID 随批次
分别记录。

| 无追迹轮次 | b11 VA 尾速（fps） | 原装 OMX |
| --- | ---: | --- |
| 1 | 61.200 | 56.313 fps，600 帧 |
| 2 | 61.249 | 598 帧，重试 599 帧 |
| 3 | 59.548 | 598 帧 |

VA 三轮各交付 600 帧，中位／最慢尾速为 **61.200／59.548 fps**，
2/3 轮达到 60 fps。OMX 四次尝试仅有首轮产生有效尾速，三轮
最慢值缺少样本。三次缺帧均自然 EOS，管线进入 NULL，进程退出 0，
计时校验退出 75。598 帧轮缺显示帧 599、600（源 AU599、598），
599 帧轮缺显示帧 600。所有功能和计时进程的 VE0／VE2 IRQ 增量
均为 `+600/+0`。

首批在遗留的 `prior_gate` 中止于解码前。修复后取得两路功能回包，
随后固定私有 GStreamer 注册表的更新策略并复用功能凭证。最终
逐帧复算退出 0，末 IRQ `85800/0`，板端已清退。相关记录位于
`.qa/hevc-main10-b-a1-10s/`，其中 `hil-main10-b-a1-10s-r2/`
保留功能回包，`r3`、`r4`、`r5` 后缀目录保留各次计时原件。
`hil-main10-b-a1-10s-r5/independent-check.log` 汇总实际交付时戳、
缺帧 PTS 和有效尾速。

##### Main10 B A1 的 b11 五秒尾窗分账

同一十秒片的显示帧 300、600 分别来自输入 AU298、598。先前无追迹
轮的第 300–600 帧窗口为 **4,901.969／4,898.000／5,037.923 ms**。
r5 慢轮相对 5 秒预算超 **37.923 ms**，相对同批快轮多 **139.923 ms**，
其中第 360–420 帧多 **83.917 ms**。旧回包在此窗只测量了帧交付。

在 163 双锁内用同包、CPU 0–7 和原版 FFmpeg 的 `wrapped_avframe`
到 null muxer 连采三轮，只在 FFmpeg 子进程加载原 VE 观察器。
同进程的 End、`WAIT_VE_DE` 与 pre-mux 读取时戳共用
`CLOCK_MONOTONIC`。以实际 `t300`、`t600` 裁切墙钟，三轮的
`t300` 均落在 AU301 与 AU302 的 End 之间。

| 追迹轮次 | 尾窗（ms） | 超 5 s（ms） | VE 等待（ms） | End 内其余（ms） | 相邻 End 间隙（ms） | 最后 End 至第 600 帧（ms） |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 5,037.188 | +37.188 | 4,144.769 | 424.720 | 466.863 | 0.836 |
| 2 | 4,982.730 | −17.270 | 4,143.960 | 397.120 | 440.936 | 0.714 |
| 3 | 5,326.942 | +326.942 | 4,152.646 | 468.412 | 502.335 | 203.548 |

第 1 轮复现了约 37 ms 的尾窗超额。相对达标的第 2 轮，多出的
**54.458 ms** 包含 VE 等待 **+0.809 ms**、End 内其余
**+27.600 ms**、相邻 End 间隙 **+25.927 ms**、末界 **+0.122 ms**。
End 内增量中 **21.227 ms** 落在已观测 SDK 调用区间之外，
**6.373 ms** 落在 SDK 调用内的非 VE 等待部分。三轮尾窗均无
探针所覆盖的 IOVA GET／FREE 或 `nanosleep` 调用。

第 3 轮另有末尾交付停顿。显示帧 598 在最后一个 End 返回后
**0.528 ms** 被读取，第 599 帧在 **203.334 ms** 被读取，
两次读取间隔 **202.805 ms**。

三轮均交付 600 帧，源 PTS 全匹配，自然 EOF。每轮有 600 次成功
End 和 600 次同线程、同 End 内的 VE0 等待，观察器零丢样，VE0／
VE2 IRQ 各增量 `+600/+0`。采集及独立复算退出 0，30 项回包 SHA
匹配，末 IRQ `94200/0` 并清退。逐 AU 账本、五个 60 帧子窗和
原始证据见 `.qa/hevc-main10-b-a1-10s/va-phases/hil-1/`。

```bash
q=.qa/hevc-main10-b-a1-10s/va-phases
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B "$q/run.py" --locked hil-1
python3 -B "$q/account.py" "$q/hil-1" > "$q/hil-1/account.json"
```

##### b11 尾窗的在核时间与 VA 提交

在同一十秒片与 b11 包上加采原版 FFmpeg 解码线程的
`PERF_RECORD_SWITCH` 和周期 500 µs 的用户态指令样本。
沿用 CPU 0–7 和实际 `t300`、`t600`，记录 VA Begin、CreateBuffer、
Render、End、DestroyBuffer 的调用区间。三轮尾窗为 **5,107.209／
4,969.867／4,845.957 ms**。最后一次调入以同线程的末次 VA 返回
或 PERF 样本封界。两项主分账均由调度记录完整覆盖。其他离核按
未判定记录，`PERF_RECORD_SWITCH` 的抢占标记单列。

| 最慢第 1 轮相对最快第 3 轮 | 墙钟增量（ms） | 在核（ms） | 抢占离核（ms） | 其他离核（ms） |
| --- | ---: | ---: | ---: | ---: |
| End 内扣除 `VideoEngineDecode` | +86.396 | +99.928 | +1.910 | −15.442 |
| 相邻 End 间隙 | +119.612 | +120.813 | −1.201 | 0 |

两项合计在核多 **220.741 ms**，离核少 **14.733 ms**。
`VideoEngineDecode` 墙钟另多 55.789 ms，末界少 0.545 ms，
合计尾窗多 **261.252 ms**。三轮中，两项在 CPU 6、7 的驻留
占在核时间 **20.3%／46.7%／68.7%**，各轮同时存在 CPU 落点差异。

End 内扣除 `VideoEngineDecode` 后，慢轮的 390 个用户态样本含
`memcpy` 140 个和 `memchr` 120 个。b11 的 `hevc::has_start_prefix`
在校验 slice 时调用 `memchr`，`AnnexB::publish_inner` 为 length4
AU 分配并复制有效载荷。间隙的在核增量中 **96.607 ms** 位于
已测 VA 调用之外，慢／快两轮的 FFmpeg `ff_h2645_extract_rbsp`
分别命中 354／225 个样本。

在驱动可控制的路径上，慢／快两轮的 `VASliceDataBufferType`
创建在核为 **35.714／23.510 ms**，每 AU 第二次
`vaRenderPicture` 在核为 **29.633／21.266 ms**。慢轮 type 5 创建
的 74 个样本全在 `memcpy`，两次 Render 合计 60 个样本中有 56 个
在 `memcpy`。`create_buffer` 已为客户端数据分配自有缓冲，
HEVC 的 `VASliceDataBufferType` 提交分支又分配并复制一次。
这一处可检验复用 VA 缓冲区中的压缩数据，同时保留同步
EndPicture 的映射与销毁语义。定位使用匹配 SHA 的 ELF 符号区间，
指令样本数单列于调用时长。

三轮各交付 600 帧和完整源 PTS，自然 EOF。采集、分账与独立复算
均退出 0，核对 **7,324** 条调度切换、**8,191** 个指令样本及
33 项回包 SHA，无丢样。末 IRQ `96000/0`，板端已清退。
逐 AU、同线程时钟边界和热点见
`.qa/hevc-main10-b-a1-10s/va-phases/sched/hil-1/` 的
`account.json`、`independent-check.log` 和 `user-samples.json`。

```bash
q=.qa/hevc-main10-b-a1-10s/va-phases/sched
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B "$q/run.py" --locked hil-1
python3 -B "$q/account.py" "$q/hil-1" > "$q/hil-1/account.json"
python3 -B "$q/symbolize.py" "$q/hil-1" > "$q/hil-1/user-samples.json"
```

##### b11 复用 VA 切片缓冲

隔离候选 `0.1.0-16~hevc-b11+slicereuse1` 在既有 A1 Main10 UHD
流路径中借用首组符合条件的 VA 自有切片缓冲。相同缓冲的后续提交组
仍各保留一份快照。重新映射时用写时复制保住已提交的字节，客户端
提前销毁缓冲时由提交组接管，最后由同步 `vaEndPicture` 或失败清理
解除借用。

从冻结 b11 源码构建 arm64 主包。定向测试在原构建的地址复用断言
处退出 101，候选通过同一测试并核对重复 ID、Map 写时复制、
Destroy 后的快照和失败回收。交叉构建和 ABI 检查均退出 0，
唤醒 anchor 与原 b11 逐字节一致。见
`.qa/hevc-main10-b-a1-10s/slice-reuse/package/` 的 `source.diff`、
`host-test.log`、`build.command` 和 `abi-check.log`。

163 双锁下的候选功能轮用原版 `/usr/bin/ffmpeg`，自然 EOF，
只读 PRIME2 导出的可见 NV12 与软件 `>>2` 参考匹配 **600/600 帧**，
源 PTS 全部匹配。功能追迹的 600 次 Begin–End 各有两次 Render
和一个 SliceData 缓冲，片内压缩切片共 122,999,290 B。
原版的功能凭证复用同片 r2 回包。

本批原版与候选的 FFmpeg 子进程都固定 CPU 6–7，采集进程沿用
CPU 0–7。原版、候选正反交错各三轮，`wrapped_avframe -f null`
无追迹、无像素读回。六轮均交付 600 帧、源 PTS 齐全、自然 EOF。
尾速按第 300 至 600 帧的 `300 / (t600 − t300)` 计算。

| 构建 | 三轮尾速（fps） | 中位（fps） | 最慢（fps） | 达 60 fps |
| --- | --- | ---: | ---: | ---: |
| 原版 b11 | 63.001／63.142／63.110 | 63.110 | 63.001 | 3/3 |
| 首组切片复用 | 63.164／63.429／63.628 | 63.429 | 63.164 | 3/3 |

候选最慢轮尾窗 **4,749.545 ms**，比同批原版最慢轮短
**12.282 ms**。两版及所有轮次的运行条件和加载指纹见
`.qa/hevc-main10-b-a1-10s/slice-reuse/hil-1/`。采集、独立复算均
退出 0，58 项回包 SHA 匹配，末 IRQ `100200/0`，板端清退。
`independent-check.log` 保留逐轮 `t300`、`t600` 与中位、最慢值。

```bash
q=.qa/hevc-main10-b-a1-10s/slice-reuse
candidate=fb616a746412a60aae5ffecf94426cef4e3c07308d1871eb78466689d2959648
bash "$q/package/host-test.sh"
python3 -B "$q/run.py" --check --candidate-sha256 "$candidate" hil-1
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B "$q/run.py" \
  --locked --candidate-sha256 "$candidate" hil-1
```

##### b11 IDR 前清退的十秒功能与尾速

用同一 A1 原包十秒片比较 `slicereuse1` 与 `slicereuse1+idrreset1`，
后者启用 `LIBVA_CEDARC_HEVC_A1_IDR_RESET_DIAG=1`。首批准入发现
163 已切换内核，在传包前退出 75。重新核验 `6.6.98-17+gpudf1-aw2511`
的镜像和运行库后，两版在同一 boot 和 SDDM 会话各做一次 600 帧功能轮。
准入记录见
`.qa/hevc-main10-b-a1-10s/au62-boundary/ten-second/requalify-current.log`。

两版只读 PRIME2 导出的可见 NV12 均匹配软件 `>>2` 参考 **600/600 帧**，
源 PTS 一致并自然 EOF。各有 600 次成功的 `vaEndPicture`，SDK
均以 `eos=0` 完成。候选在 AU61、121、181、241、301、361、421、
481、541 入队前清退旧 GOP。每次均在同一 FBM 池收到五个旧图的 SDK
归还回调，FBM 的解码持有数 **5→0**、显示计数 **0→0**、空闲数
**6→11**，随后解绑并释放对应 IOVA。两版功能轮的 IOVA GET／FREE
分别为 316／316 和 340／340。

功能门通过后，原版 `/usr/bin/ffmpeg` 固定 CPU 6–7，以
`wrapped_avframe -f null` 无追迹交付。按基准 1、候选 1、候选 2、
基准 2、基准 3、候选 3 的顺序跑完六轮，每轮均从头交付 600 帧，
源 PTS 齐全并自然 EOF。尾速取 `300 / (t600 − t300)`。

| 构建 | 三轮尾速（fps） | 中位（fps） | 最慢（fps） | 达 60 fps |
| --- | --- | ---: | ---: | ---: |
| `slicereuse1` | 61.869／61.686／61.525 | 61.686 | 61.525 | 3/3 |
| `slicereuse1+idrreset1` | 59.902／60.079／60.314 | 60.079 | 59.902 | 2/3 |

候选最慢尾窗为 **5,008.172 ms**，比同批基准最慢窗多 **132.069 ms**，
超过 60 fps 对应的 5 秒预算 **8.172 ms**。

预检、采集、独立复算均退出 0，67 项回包 SHA 匹配。八轮各增加
VE0／VE2 IRQ `+600/+0`，末 IRQ `4800/0`。设备引用归零、两路 PM
进入 `suspended`，私有 SDK 和暂存清退。`hil-2/board.log` 记录
准入、功能门与清退，`hil-2/independent-check.log` 保留逐轮原始
交付时戳的复算。`hil-2/report.tar.gz` 的 SHA256 为
`c50b799db54f6690b4fe28a89125a8e2bef961d8c6d7e1fa8dab693036bffc64`。

```bash
q=.qa/hevc-main10-b-a1-10s/au62-boundary/ten-second
python3 -B "$q/run.py" --check
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B "$q/run.py" --locked
(cd "$q/hil-2" && sha256sum --strict --status -c report-files.sha256)
python3 -B "$q/review.py" "$q/hil-2"
```

##### Main10 B A1 同包开关 IDR 前清退的逐 AU 分账

对同一 `slicereuse1+idrreset1` 主包设置
`LIBVA_CEDARC_HEVC_A1_IDR_RESET_DIAG=0` 或 `1`。沿用 A1 原包十秒片、
原版 `/usr/bin/ffmpeg`、CPU 6–7 和 `wrapped_avframe -f null`。
开关两轮各核对 600 帧只读 PRIME2 像素、源 PTS 和自然 EOF，
然后分别交错采集无追迹和带探针的三对完整尾窗。

首批准入在传包前发现 163 已切换启动，退出 75。重新核对镜像及
运行库后，`6.6.98-18+gpudf2-aw2511` 同一 boot 和 SDDM 会话完成
两轮功能验收。开关两态各匹配软件 `>>2` 参考 **600/600 帧**，
清退分别执行九次和零次。十二轮计时各交付 600 帧，源 PTS 一致并
自然 EOF。

| 同包无追迹 | 三轮尾速（fps） | 中位（fps） | 最慢（fps） | 达 60 fps |
| --- | --- | ---: | ---: | ---: |
| 关闭 IDR 前清退 | 61.899／64.724／18.332 | 61.899 | 18.332 | 2/3 |
| 开启 IDR 前清退 | 59.963／60.530／59.542 | 59.963 | 59.542 | 1/3 |

关闭第 3 轮的尾窗为 16,364.495 ms，其中第 598 至 599 张显示图间隔
**11,471.084 ms**。第 598 张显示图对应解码顺序的最后一个 AU600。
该轮计入最慢值。

探针在已核对指纹的匹配 SDK 中，以 `VideoEngineReset` 入口至
`ResetVideoDecoder` 末尾清零调用返回作为 SDK reset 主体窗口。
IOVA FREE 和 GET 取 VE0 ioctl 的调用时长。三类事件按同线程
`vaEndPicture` 区间归入解码顺序的 AU，再用实际第 300、600 帧
交付时戳裁切。SDK 内的 VE 等待、其余 SDK 时间、其余 End 时间
和 End 外时间一并核算，窗口内各段互不重叠。

带探针三对的开启态尾窗均多约 161 ms。以下为逐对的开启减关闭，
单位 ms。

| 尾窗分段 | 第 1 对 | 第 2 对 | 第 3 对 |
| --- | ---: | ---: | ---: |
| SDK reset 主体 | +10.120 | +10.701 | +10.100 |
| IOVA FREE | +43.296 | +43.352 | +43.239 |
| IOVA GET | +46.331 | +47.912 | +46.112 |
| VE 等待 | −0.239 | −16.696 | −2.438 |
| SDK 其余 | +1.864 | +0.210 | +1.024 |
| End 其余 | +44.159 | +37.543 | +44.285 |
| End 外 | +15.736 | +38.528 | +18.338 |
| 尾窗合计 | **+161.267** | **+161.549** | **+160.661** |

开启态每个后续 IDR 的 End 内均依次观测到 SDK reset、7 次 FREE
和首次 GET。整轮驱动 GET／FREE 由关闭态的 7／7 增至开启态的
70／70。AU301 的 reset 在第 300 帧交付前完成，尾窗内四次 reset
位于 AU361、421、481、541，伴随 28 次 FREE；同一尾窗累计
33–34 次 GET。IOVA ioctl 合计增加 **89.351–91.263 ms**，
占尾窗差额 **55.6%–56.5%**。加上 SDK reset 主体共增加
**99.451–101.964 ms**。

采集和独立复算均退出 0，100 项回包 SHA 匹配。六轮诊断各记录
600 个成功的 End，零丢样。十四轮各增加 VE0／VE2 IRQ `+600/+0`，
末 IRQ `8400/0`，设备引用归零，两路 PM 均为 `suspended`，私有
SDK 和暂存清退。逐 AU 原始调用和裁切结果见 `reset-phases/hil-2/`
的 `*-observe.log`、`*.deliveries.jsonl` 和 `account.json`。
板端回包 `report.tar.gz` 的 SHA256 为
`1e77e5e2b6f9fbe7147e2b0ce1c84f6fb5698f974470e470203729273ea55293`。

```bash
q=.qa/hevc-main10-b-a1-10s/au62-boundary/ten-second/reset-phases
probe=b833b582fff2ff42c794f08b39f1d074f79d15de7dcf2abc522c4fa2cacc8a71
admission=24b733ef7af800115b5bc90c5e434923767731f7a12fe1f74a378284504ca19b
args=(--observer-sha256 "$probe" --requalify-log "$q/requalify-current.log"
      --requalify-sha256 "$admission" hil-2)
python3 -B "$q/run.py" --check "${args[@]}"
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B "$q/run.py" --locked "${args[@]}"
(cd "$q/hil-2" && sha256sum --strict --status -c report-files.sha256)
python3 -B "$q/account.py" "$q/hil-2"
```

##### Main10 B A1 reset 后保留 IOVA

隔离包 `0.1.0-16~hevc-b11+slicereuse1+idrreset1+iovaret1` 在既有
IDR 前清退开关上另开 `LIBVA_CEDARC_HEVC_A1_IDR_RETAIN_IOVA_DIAG=1`。
匹配 SDK 的 `ResetVideoDecoder` 归还 HEVC 参考并复位 FBM／SBM
队列状态，沿用原 VE 上下文。SDK 调用链及本批 VE 模块取证位于
`.qa/hevc-main10-b-a1-10s/au62-boundary/iova-reuse/`。

清退前后逐槽核对同一 VE、FBM、DMA-BUF、布局及 IOVA。完成且已双归还
的同对象映射可进入原有四槽空闲表，退出仍在原 VE 上完成 FREE。
宿主定向回归、arm64 构建及 ABI 核验退出 0。唤醒 anchor 与
`idrreset1` 逐字节一致。失败回归覆盖归还回调缺失、显示计数非零
和 reset 后 IOVA 发生变化。源码差异和回归日志见 `iova-reuse/package/`。

163 的 `6.6.98-18+gpudf2-aw2511` 启动下，原版 FFmpeg 按
`-readrate 0.25 -readrate_initial_burst 0.001` 解码两秒原片，
**120/120** 帧可见高 8 位 NV12 与软件 `>>2` 参考一致，源 PTS
全部匹配并自然 EOF。AU61 入队前保留四个已双归还的映射，随后四个
映射均实际跨 reset 命中。

| 原 AU → 新 AU | DMA-BUF `dev/ino` | 保留的 IOVA |
| --- | --- | --- |
| 55 → 61 | `9/1302` | `0xdf000000` |
| 54 → 64 | `9/1300` | `0xe1000000` |
| 60 → 65 | `9/1298` | `0xe3000000` |
| 51 → 68 | `9/1299` | `0xe2000000` |

以 AU55→61 为例，原 `/dev/cedar_dev` fd 11、DMA-BUF dup fd 55
和 IOVA 持续有效，在同一 VE fd 上完成 AU61 的 WAIT、最终 FREE
和 CLOSE。reset 回调归还 AU58、59 的 SDK 引用。两者没有显示归还
记录，解绑后均释放映射。AU62 重新映射 AU58 的对象，L0 只引用 AU61，
其绑定保持到 AU62 完成。FBM 保持 11 槽，驱动整轮 GET／FREE 为 8／8。

首批慢放的 FFmpeg 退出 0。板端旧复算门要求在 AU60 与 AU61 间
观测硬件 `0x104` reset，因而退出 75。修正后以两次 VE WAIT 夹住
软件 reset，同一份回包复算退出 0。34 项回包 SHA 匹配，末 IRQ
`8520/0`，已清退。`iova-reuse/hil-1/` 的 `paced-recheck.json`
和 `ve-audit.log` 保留逐对象和设备 fd 账本。

###### 同启动十秒 VA 与原装 OMX 对照

在同一 `6.6.98-18+gpudf2-aw2511` boot 和 SDDM 会话，候选 VA 与
原装 `omxhevcvideodec` 的功能轮各交付 **600/600 帧**，可见高 8 位
像素均与软件 `>>2` 参考一致，源 PTS 齐全且自然 EOF／EOS。
OMX 使用原装配置，PTS 换算最大误差为 1 ns。

十秒续跑的首个 OMX 工作者误选诊断入口，在提交前退出 2，IRQ
增量 `0/0`。双锁内复核该进程已退出、设备空闲以及留存文件 SHA
后，使用已验 OMX 工作者从原私有暂存接续，复用此前通过的 VA
功能轮和同一片源。准入证据见 `hil-2-recovery-admission.log`，
接续回包的 `previous-report.sha256` 固定前序归档。

原版 FFmpeg 用 `wrapped_avframe -f null`，原装 OMX 用
`fakesink sync=false`。两路固定 CPU 6–7，无追迹，按
VA 1、OMX 1、OMX 2、VA 2、VA 3、OMX 3 的顺序分别从头解码。
尾速取 `300 / (t600 − t300)`。

| 路径 | 三轮交付（帧） | 三轮尾速（fps） | 中位（fps） | 最慢（fps） |
| --- | ---: | ---: | ---: | ---: |
| VA `iovaret1` | 600／600／600 | 60.618／61.456／61.079 | 61.079 | **60.618** |
| 原装 OMX | 599／599／599 | — | — | — |

VA 三轮均达到 60 fps，每轮驱动 IOVA GET／FREE **34／34**。
原装 OMX 三轮均自然 EOS 并进入 NULL，各缺最后一个源 PTS
`9.983333333 s`。三轮都缺第 600 帧的交付时戳，尾速无法计算。
六轮计时的 VE0／VE2 IRQ 增量均为 `+600/+0`。

接续采集和独立复算均退出 0，76 项回包 SHA 匹配，末 IRQ
`13320/0`。设备引用归零，两路 PM 均为 `suspended`，私有 SDK
和暂存已清退。`iova-reuse/hil-3/` 保留 `board.log`、原始交付时戳
和 `timing-review.json`。该批 `report.tar.gz` SHA256 为
`fab26d45c02a3b9d9f29391c9ada0b731a52ea74dcd6bf3f5706b7d24cb8a441`。
`recover.py` 使用本次由 `hil-2` 留存的板端暂存。

```bash
q=.qa/hevc-main10-b-a1-10s/au62-boundary/iova-reuse
python3 -B "$q/paced_gate.py" "$q/hil-1"
python3 -B "$q/recover.py" --check
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B "$q/recover.py" --locked hil-3
(cd "$q/hil-3" && sha256sum --strict --status -c report-files.sha256)
python3 -B "$q/review_timing.py" "$q/hil-3"
```

###### A1 原装配置无追迹复测

`iova-reuse/stock-untraced/` 复用上表的原片、VA 候选、原装
OMX 配置及六轮顺序。VA 取原版 FFmpeg 逐帧统计行的读回时戳，
OMX 取缓冲区到达 `fakesink` 输入端的时戳，并按 GStreamer
segment 换算源 PTS。完整轮使用第 300 和 600 帧的单调时钟差，
存在缺帧时登记其源帧号及 PTS。

`stock-untraced/hil-1/` 与 `stack-tail/hil-17/` 处于同一 boot
和 SDDM 会话（PID 100597）。本批两路独立功能轮的可见高 8 位
像素及源 PTS 均通过 600/600 帧核验，VA 自然 EOF，原装 OMX
自然 EOS 后进入 NULL。

| 计时路径 | 三轮交付（帧） | 第 300→600 帧尾速（fps，按轮次） | 三轮最慢（fps） |
| --- | --- | --- | ---: |
| VA `iovaret1` | 600／600／600 | 61.184／60.999／60.161 | **60.161** |
| 原装 OMX | 599／599／600 | —／—／56.239 | — |

**缺帧轮次**为 OMX-1、OMX-2。两轮均在交付前 599 个源 PTS 后
自然 EOS，各缺第 600 帧（源 PTS `9.983333333 s`），尾速留空。
OMX-3 的 600 个源 PTS 齐全。六轮各自自然结束，VE0/VE2 IRQ
均增加 `600/0`。逐帧复算见本批 `timing-review.json`。板测、复算
退出 0，71 项回包 SHA 匹配，末 IRQ `65400/0`，两路 VE 休眠，
私有 SDK 和暂存已清退。

```bash
q=.qa/hevc-main10-b-a1-10s/au62-boundary/iova-reuse/stock-untraced
python3 -B "$q/run.py" --check
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B "$q/run.py" --locked hil-1
python3 -B "$q/review.py" "$q/hil-1"
```

###### 默认包的 A1 功能与尾速

接入 A1 前的默认包在项目 amd64 开发容器中执行 `make deb`，
产出 arm64 `0.1.0-16` 主包，SHA-256 为
`eeb972506ef964500d01ca3705aada1f433edfcdd6cfffde0eac501da7e1983b`。
普通 HEVC anchor 通过绝对 RPATH 加载系统 `hevc-matched` 目录中的
九个 SDK 库。`iovaret1` 使用唤醒版 anchor、单独的 SDK 路径和
A1 的 B 图像提交、IDR reset、跨 reset 保留已归还 IOVA 的代码。
默认构建的 Main10 I/P 路径已默认启用 length4 和空闲 IOVA 复用。
候选由 `LIBVA_CEDARC_HEVC_A1_DIAG=1` 选入独立的 A1 提交路径；
`iovaret1` 增量负责跨 reset 的映射保留。默认源码在
`src/hevc.rs` 的 `check_slice` 中拒绝非重排模式的 B slice。
两包的实际 ELF、RPATH 及依赖列表见
`iova-reuse/default-a1/package/compare-elf.json`。

163 双锁下，原版 FFmpeg 从本次默认包加载驱动和普通 HEVC anchor，
在命名空间 6 中加载九个 SDK 库。九库 SHA 与 `iovaret1` 板测使用的
九库逐项一致。相同 A1 原片的前三个 AU 按解码
顺序为 I（POC 0）、P（POC 4）、B（POC 2）。前两次 `vaEndPicture`
成功，第三次在首张 B 图上返回 `VA_STATUS_ERROR_DECODING_ERROR`
（23）。这与默认 Main10 组包只接受 I/P 的代码边界一致。

FFmpeg 退出 251，实际交付 **0/600 帧**，像素、源 PTS 和自然
EOF 验收失败，三轮尾速跳过。板测功能门退出 3，VE0/VE2 IRQ
增量 `+2/0`，22 项回包 SHA 匹配，设备引用归零、两路 VE
休眠，暂存已清退。逐 AU 对账见
`iova-reuse/default-a1/hil-1/local-au-review.json`。

###### 将 A1 单片重排路径接入普通包

前三个 AU 的回归复用 FFmpeg 的标准 VA 长格式缓冲。旧库在 POC
0、4、2 的三个 AU 上分别返回 `0/0/-95`，接入后为 `0/0/0`。
B 图的 L0 指向 POC 0，L1 指向 POC 4。三个原始 VCL 字节和
按显示顺序软解得到的三帧 10-bit 像素逐项相同。
本地有 A1 原片时可用 `make rust-check-hevc-a1` 复现。

普通 anchor 第一版合成 `4/4/0`。`default-a1/hil-2` 的功能轮通过
600/600 帧高 8 位像素、源 PTS、只读 PRIME2 和自然 EOF。第一轮
无追迹在 AU66 遇到忙目标，VE0 IRQ 增加 65，交付了前 63 帧。
第二版选择单层、UHD Main10、WPP、单片、DPB minus1 为 4 的受限
子集，合成 High tier L5.2 的 `4/2/0`。从独立 IDR 起，驱动检查
每个 AU 的 POC 位宽、范围和排序，允许最多两张先解码、后显示的
前序图。十个 IDR 段各 60 张图，POC 为 0–59，各段实测最大值均为 2。
SDK 返回当前 AU 完成并核实 FBM 实际绑定后，`vaEndPicture` 才成功。
空闲映射的复用另核同一 backing、布局、VE、IOVA 和双侧归还。

`default-a1/hil-3` 使用普通 `0.1.0-16` arm64 主包，SHA-256 为
`7dbd8e7910addae4f1e298737c6c7dafe46e8151430e4de695c3c0a488a69804`。
163 双锁下，原版 FFmpeg 的 600 次 `vaEndPicture` 和 600 次只读
PRIME2 导出均成功，单对象线性 NV12 的可见像素逐帧匹配同源
软件 `>>2`，600 个源 PTS 一致并自然 EOF。

| 无追迹轮次 | 交付（帧） | 第 300→600 帧尾速（fps） |
| --- | ---: | ---: |
| VA 1 | 600 | 54.043 |
| VA 2 | 600 | 58.525 |
| VA 3 | 600 | 56.865 |

CPU 6–7 上，三轮中位 **56.865 fps**、最慢 **54.043 fps**。
板测、逐帧复算均退出 0，38 项回包 SHA 匹配，末 IRQ `68467/0`，
设备引用归零、两路 VE 休眠、私有暂存清退。原始时戳和复算结果见
`iova-reuse/default-a1/hil-3/local-review.log`。

###### A1 普通包尾窗逐帧对账

`default-a1/hil-3/va-1` 的 300 个显示帧交付间隔合计
**5.551175124 s**，超出 5 秒预算 **551.175124 ms**。
262 个间隔比 `1/60 s` 长，共超出 671.222 ms，其余较短间隔
抵减 120.047 ms。超过 30 ms 的八处均在 GOP 边界附近，
共占净缺口 192.057 ms（34.8%）。第 598→599 和第 599→600 帧
间隔分别为 0.214 和 0.167 ms。

取每个 IDR 显示帧及之前两帧为间隔终点，落在尾窗内的
13 个间隔合计净超额 **133.269 ms（24.2%）**。其余 287 个间隔
平均 **18.123 ms**，合计净超额 **417.906 ms（75.8%）**。

| 显示帧交付间隔 | 无追迹间隔（ms） | 诊断间隔（ms） | 与 `VideoEngineDecode` 重合（ms） |
| --- | ---: | ---: | ---: |
| 300→301 | 40.087 | 35.117 | 27.826 |
| 358→359 | 41.666 | 45.596 | 14.637 |
| 360→361 | 34.950 | 36.883 | 28.079 |
| 418→419 | 47.949 | 46.730 | 14.430 |
| 420→421 | 40.509 | 39.113 | 27.850 |
| 480→481 | 39.042 | 39.836 | 27.740 |
| 538→539 | 44.739 | 44.053 | 14.455 |
| 540→541 | 36.449 | 38.295 | 27.963 |

全量时戳、源 AU 映射和逐秒分账见
`iova-reuse/default-a1/tail-timing/baseline-review.json`。

163 双锁下复用同一 arm64 主包、FFmpeg、原片和 CPU 6–7。诊断轮
仍为同一 boot，实际 SDDM PID 为 127915。两只 `LD_AUDIT` 探针
采集同钟调用起止，核对 600 次成功 `vaEndPicture`、600 个源 PTS、
自然 EOF 和 600 条统计写读逐字节一致，零丢失。八处诊断间隔合计
325.624 ms，与 `vaEndPicture` 重合 307.630 ms。整个诊断尾窗内
`VideoEngineDecode` 占 4,243.097 ms（含 VE 等待 4,136.535 ms），
另有 289 次 2 ms 请求的常规重试睡眠，实耗 602.275 ms。

第 359、419、539 帧到达前的长间隔与下一张 IDR（AU361、421、541）
重合。三次 `vaEndPicture` 各耗时 42.766–43.562 ms，进入第一
次 `VideoEngineDecode` 前已用 26.207–26.789 ms。每次有五次
解码侧 `FbmReturnBuffer`，最后一次返回到首个 IOVA FREE
入口间有 19.398–20.004 ms，段内调用尚未采到。每个 IDR 的
三次 FREE 合计 4.653–4.664 ms。其余五个长间隔跨后续 P/B 图的提交。

FBM 账本以实测 `VideoPicture` 指针及其再次绑定的时刻区分
生命周期，共记录 600 次解码侧归还和 580 次显示侧归还。
例如显示帧 421 的绑定在 AU421，显示侧在 AU423 归还，解码侧在
AU428 归还。EOF 对应的 `av_read_frame` 括区是 6.042 µs，EOF
日志前缀和正文的写入括区合计 67.375 µs，正文在第 599 帧统计
写入前 159.445 ms 已返回。末两个交付间隔合计 0.444 ms。

预检、板测和复算退出 0，24 项回包 SHA 匹配，末 IRQ
`69067/0`，VE 休眠，暂存已清退。原始事件及同钟对账见
`iova-reuse/default-a1/tail-timing/hil-1/` 的 `va-diag-observe.log`、
`va-diag.stderr-eof.log` 与 `local-review.json`。

###### A1 的 SBM 发布与 SDK 首调

`tail-timing/hil-1` 的 289 次尾窗睡眠逐笔落在同一 AU 的
`NO_BITSTREAM` 返回与下一次 SDK 调用之间。其中 B 图 213 次、
443.927 ms，P 图 72 次、150.050 ms，IDR 4 次、8.298 ms。

`default-a1/sbm-timing/hil-2/` 在 `6.6.98-18+gpudf2-aw2511` 的
新启动上，用原普通包和原版 FFmpeg 交付 600 帧，源 PTS 一致，
自然 EOF。600 个 AU 均按同一 SBM、环基址和容量、VCL 环偏移
及长度、NAL 类型和数目匹配到有效 `addFramePic` 返回，零丢样。
`FlushSbmData` 返回是实际入队前的提交内时戳。

第 300→600 帧尾窗的 286 次 `NO_BITSTREAM` 首调均在有效发布
返回前开始。其中 258 次在发布返回前已经结束，另 28 次跨过
发布返回。597.839 ms 常规重试睡眠中，595.484 ms 在发布返回后。
P、B 从 `FlushSbmData` 返回到发布返回的第 95 百分位分别为
97.829、86.038 µs。按 125 µs 门槛计算，尾窗内 295 个 P/B AU
有 290 个在该时间内发布。

以 B 图 AU305 的 `FlushSbmData` 返回作零点，`VideoEngineDecode`
首调在 16.208 µs 进入、36.457 µs 返回 `NO_BITSTREAM`。
有效发布在 37.207 µs 返回。常规睡眠从 68.830 µs 开始，
成功解码的第二次调用在 2.163110 ms 进入。

隔离候选只在已验证的重排 P/B 图成功入队后、首次常规解码前
加一次 125 µs 请求等待。IDR 直接进入首调。首调收到
`NO_BITSTREAM` 时走 2 ms 常规等待，常规解码上限为 64 次。
候选使用普通 HEVC anchor，由 `make deb` 生成 arm64 主包。
逐 AU 对账在 `sbm-timing/hil-2/local-sbm-review.json`。

切换至 `6.6.98-19+hwperf1-aw2511` 后，原包和候选在同一 boot、
SDDM PID 10371 下各采一轮。两轮均核对 600 个有效发布、源 PTS、
自然 EOF 和当前 AU 的 SDK 完成及 FBM 绑定，探针零丢样。
实际入队落在 `FlushSbmData` 返回与首次 SDK 或发布入口的较早者
之间。原包 600 个入队括区的宽度中位为 16.917 µs，第 95 百分位
为 43.876 µs。

| 第 300→600 帧诊断尾窗 | 原包 `hil-4` | 125 µs 候选 `hil-5` |
| --- | ---: | ---: |
| 首调 `NO_BITSTREAM` | 297 | 1 |
| 2 ms 常规重试睡眠次数 | 303 | 1 |
| 常规重试睡眠实耗（ms） | 631.296 | 2.066 |
| 首调前等待实耗（ms） | 0 | 60.322 |
| 两类等待合计（ms） | 631.296 | 62.387 |

候选全片 590 个 P/B 图各执行一次首调前等待。尾窗 295 个 P/B
首调均成功，仅一次常规睡眠来自 IDR。两类等待合计减少
**568.909 ms**。按实际绑定的 `VideoPicture` 及再次绑定时戳
复核，两轮各有 580 次绑定可对上双侧归还，另 20 次对上解码侧
归还。25 项 SHA 每轮核对通过，结束 IRQ
分别为 `600/0`、`1200/0`，设备和暂存均清退。

候选诊断轮的 EOF 日志前缀及正文括区合计 830.933 ms，其中
684.795 ms 与第 598→599 帧交付间隔重合。两个包的原始事件和
逐 AU 账本位于 `sbm-timing/hil-4/` 与 `sbm-timing/hil-5/`。

`sbm-timing/paired-2/` 在同一 `hwperf1` boot 及本批 SDDM
PID 13713 下，用相同原版 FFmpeg、A1 原片和 CPU 6–7 交错运行。
候选包 SHA-256 为
`44ef9238d654b3010291620d6e460cdbd4e82188b67eb65e470bfa00dbbe4362`。
候选功能轮的单对象只读 NV12 PRIME2 输出通过 600/600 帧
高 8 位像素、源 PTS 与自然 EOF 核对。六轮无追迹各交付 600 帧，
源 PTS 全部一致，自然 EOF。

| 第 300→600 帧尾速（fps） | 第 1 轮 | 第 2 轮 | 第 3 轮 | 中位 | 最慢 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 原包 | 54.188 | 54.088 | 54.644 | 54.188 | 54.088 |
| 125 µs 候选 | 60.634 | 59.578 | 61.849 | 60.634 | 59.578 |

三对尾窗分别减少 588.573、511.058、639.519 ms。候选最慢轮
`B2` 耗时 5,035.422 ms，比 5 秒预算多 35.422 ms。该轮最大
交付间隔是第 360→361 帧的 35.613 ms，598→599 帧为 0.176 ms。

首次配对的传包受组合控制机时限中断。双锁复核 IRQ 为 `1200/0`、
无设备占用后清退该轮暂存。独立配对板测和复算分别退出 0，
59 项回包 SHA 匹配，末 IRQ `5400/0`，设备和暂存已清退。
`paired-2/board.log` 及 `local-review.json` 保留实载身份、
逐轮时戳和结论。

###### A1 GOP 边界清退分账

`paired-2/B2` 尾窗的五组 GOP 边界包含 13 个交付间隔，按每帧
`1/60 s` 扣除预算后净超额 65.498 ms，其余 287 个间隔抵减
30.077 ms。逐帧复算见 `default-a1/gop-timing/b2-review.json`。

同 boot 的补采 `default-a1/sbm-timing/gop-1/` 使用相同 125 µs
包和原片，SDDM PID 18098。原版 FFmpeg 完整交付 600 帧，源 PTS
一致并自然 EOF，VE0／VE2 IRQ 增量 `600/0`。600 次 `vaEndPicture`、
SDK 解码完成、FBM 绑定和解码侧归还逐一对齐，其中 580 次可配对
显示侧归还。探针记录 7,656 条，丢失 0 条。

| IDR AU | End 到 SDK 首调（ms） | 末次解码侧归还到首个 FREE（ms） | 区间内 SBM reset 等待（ms） | 三次 FREE 合计（ms） | VE 等待（ms） |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 301 | 8.956 | 2.150 | 2.071 | 4.689 | 14.037 |
| 361 | 7.927 | 3.783 | 3.748 | 2.892 | 14.254 |
| 421 | 8.605 | 1.691 | 1.632 | 4.672 | 14.025 |
| 481 | 8.873 | 1.758 | 1.697 | 4.675 | 14.264 |
| 541 | 8.352 | 1.856 | 1.793 | 4.698 | 14.076 |

这五个 IDR 各收回 5 张旧图，其中 3 张已有显示侧归还记录。
`FbmFlush` 自身耗时 0.584–1.459 µs。表内 `SemTimedWait`
合计 10.941 ms，15 次 IOVA FREE 合计 21.626 ms，均取自本轮
同钟记录。板测和复算退出 0，25 项回包 SHA 匹配，末 IRQ
`6000/0`，VE 与暂存已清退。原始事件和逐 AU 分账见
`gop-1/va-diag-observe.log` 和 `gop-1/gop-review.json`。

###### A1 首组切片缓冲借用对照

在 125 µs 包上借用符合单片、length4 重排条件的首组 VA 切片
缓冲，消除 `vaRenderPicture` 中的一次压缩数据复制。重复提交、
映射时写时复制和提前销毁均通过提交回归。16 项提交回归、
`make deb` 和包内驱动及 anchor 的 ABI 对照退出 0。隔离候选
arm64 主包 SHA-256 为
`af8ad21efa2b9629f5c61c0c0c56fb5c27e8af107d0c9b25a92a5e5599a45d65`。

`default-a1/sbm-timing/slice-borrow-1/` 在同一 `hwperf1` boot、
SDDM PID 29494、CPU 6–7 下交错运行 125 µs 包与首组切片借用包。
候选功能轮通过单对象只读 NV12 PRIME2、高 8 位像素、源 PTS
及自然 EOF 核验，完整交付 600/600 帧。六轮无追迹也各交付
600 帧，源 PTS 一致并自然 EOF。

| 第 300→600 帧尾速（fps） | 第 1 轮 | 第 2 轮 | 第 3 轮 | 中位 | 最慢 | 达到 60 fps |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 125 µs 包 | 59.785 | 59.469 | 60.510 | 59.785 | 59.469 | 1/3 |
| 首组切片借用包 | 59.807 | 61.106 | 61.105 | 61.105 | 59.807 | 2/3 |

三对尾窗分别少用 1.869、135.121、48.316 ms。候选最慢轮 `B1`
超出 5 秒预算 16.142 ms，五组 GOP 边界净超额 80.971 ms，
其余间隔抵减 64.829 ms。该轮最长间隔为第 420→421 帧的
40.652 ms，598→599 帧为 0.197 ms。板测和复算退出 0，
59 项回包 SHA 匹配，末 IRQ `10200/0`，VE 与暂存已清退。
逐帧时戳、实载身份和命令见 `slice-borrow-1/` 回包。

###### A1 第 421 帧的同钟交付时序

首组切片借用包的 `B1` 在 `hwperf1` 测得第 420→421 帧间隔
40.652 ms。补采前板已启动 `6.6.98-20+hwperf2-aw2511`，重新在
双锁内核对镜像、VE 模块及实载库。`sbm-timing/slice-borrow-gop-2/`
用同包同片完整交付 600 帧，源 PTS 一致并自然 EOF，探针零丢样。

新启动的第 420→421 帧间隔为 **37.158 ms**。窗口覆盖 AU422 和
423 的完整 `vaEndPicture` 及 AU424 开头 3.694 ms，合计
34.950 ms。SDK 解码调用覆盖 27.817 ms，其中 VE 等待
27.118 ms。两次 IOVA GET 合计 2.786 ms，统计行从开始写入到
采集端收到第 421 帧为 0.396 ms。

第 421 帧来自 IDR AU421，FBM 在处理 AU423 时显示归还该图，
在 AU428 解码侧归还。AU421 的三次 FREE 共 1.957 ms，落在
更早的第 418→419 帧间隔。它的 SBM reset 等待共 4.530 ms，
和第 418→419 帧间隔重合 4.302 ms。

本次诊断的最长尾窗间隔是第 358→359 帧的 48.685 ms，覆盖
AU361 的 SBM reset 等待 20.076 ms、三次 FREE 共 4.630 ms 和
VE 等待 14.229 ms。原始事件及逐段分账见
`slice-borrow-gop-2/va-diag-observe.log` 和 `frame421-review.json`。
采集和复算退出 0，25 项回包 SHA 匹配，末 IRQ `600/0`，
VE 和暂存已清退。

###### A1 首组切片借用包与原装 OMX 三轮对照

首次配对 `stock-slice-borrow/hil-hwperf2-1/` 的功能轮遇到根分区
`ENOSPC`，VE0 IRQ 增加 366，批次退出 75。随后在双锁下复核
截断日志、IRQ 与设备归还，清退本轮暂存。详见 `recovery.log`。

`stock-slice-borrow/hil-hwperf2-2/` 在诊断的 `hwperf2` boot 和
SDDM PID 2397 下，使用 `/dev/shm` 私有暂存、同一 A1 原片及
CPU 6–7。候选功能轮 600/600 帧逐帧匹配高 8 位参考，源 PTS、
单对象只读 NV12 PRIME2 和自然 EOF 通过。随后按 VA1、OMX1、
OMX2、VA2、VA3、OMX3 计时。VA 使用原版 FFmpeg
`wrapped_avframe -f null`，原装 OMX 使用系统配置的
`omxhevcvideodec → fakesink sync=false`。六轮均自然结束。

| 第 300→600 帧尾速（fps） | 第 1 轮 | 第 2 轮 | 第 3 轮 | 完整交付 |
| --- | ---: | ---: | ---: | ---: |
| VA 首组切片借用包 | 59.955 | 60.749 | 61.458 | 3/3 |
| 原装 OMX | 缺末帧 | 57.567 | 缺末帧 | 1/3 |

VA 的中位／最慢尾速为 **60.749／59.955 fps**，最慢轮
`va-1` 超 5 秒预算 3.729 ms。该轮最长间隔是第 360→361 帧
的 37.802 ms，第 598→599 帧为 0.222 ms。`omx-1` 与 `omx-3`
各交付 599 帧，均缺源 PTS `9.983333333 s` 的第 600 帧。
板测和逐帧复算退出 0，65 项回包 SHA 匹配，末 IRQ `5166/0`，
VE 和暂存已清退。逐轮命令、实载指纹和时戳见本批
`board.log`、`*.clock.json` 和 `timing-review.json`。

###### A1 SBM reset 的请求与回执

`sbm-timing/reset-wake-2/` 在同一 `hwperf2` boot、SDDM PID 5232
和 `/dev/shm` 工况下，用切片借用包和原片采集 600 个 AU。
探针按队列地址、消息 3 及其回执信号量关联入队、取队和完成，
并按工作线程 TID 关联输入等待。修正版复核两个数据等待调用
的返回地址，通过 AArch64 夹具的双线程和三信号量身份检查。

AU361 发布 reset 时，工作线程已在另一信号量上等输入。该次
等待请求 20 ms，实耗 20.059 ms，返回 `-1` 后工作线程取得
reset 消息。消息队列收到通知后过 3.602 ms 才取到消息，
同期输入信号量无已记录的提交通知。

| AU361 提交线程等待回执的分段 | 耗时 |
| --- | ---: |
| 开始等回执至工作线程取到消息 | 3.600 ms |
| 其中与工作线程的输入等待重合 | 3.596 ms |
| 取到消息至开始通知回执 | 10.916 µs |
| 开始通知回执至提交线程收到回执 | 7.292 µs |
| 提交线程等待合计 | 3.619 ms |

九个热 IDR 都观察到输入等待先返回，随后才取 reset 消息。
较早 `slice-borrow-gop-2` 的 AU361 从上一 AU 的发布返回至本次
reset 回执共 40.186 ms，同轮其余八处为 20.066–20.136 ms，
符合多等一轮输入的时长。两次采集的调用区间分别记账。
本轮 600 次当前 AU 完成与 FBM 绑定均对齐，其中 580 次有双侧
归还。板测与复算退出 0，25 项回包 SHA 匹配，末 IRQ `6366/0`
且已清退。原始事件和逐笔信号量身份见 `reset-wake-2/` 的
`va-diag-observe.log` 与 `reset-review.json`。

###### A1 IDR 分段提交候选

隔离候选用已有同步 SBM 分段写入承载独立单片 `IDR_N_LP` 的
参数集、length4 长度和原 VCL，省掉 reset 前的一次整 AU 临时
复制。386997 B VCL 夹具确认新旧 AU 逐字节一致，三种不合格
IDR 均被拒绝。17 项提交回归、arm64 `make deb`、驱动和 anchor
的 ABI 对照退出 0。候选主包 SHA-256 为
`e50013427205fb081421d7dc2d8c567df2bb6df5d2b25da63a3b45acbbf40870`。

同 boot、SDDM PID 5232、同片 tmpfs 的 `reset-wake-2/` 与
`reset-wake-idr-spans/` 均有 600 次实际绑定和解码侧归还，
各 580 次配对显示侧归还。九个热 IDR 的 End 至 reset 消息
入队入口中位从 1.023 ms 缩至 0.897 ms，回执等待中位为
2.015→2.260 ms。AU361 的回执等待为 3.619→3.077 ms。
从前个 AU 发布返回到取出 reset 消息，两轮九处分别为
20.062–20.112 ms 与 20.071–20.109 ms。两份追迹回包各
25 项 SHA 匹配，复算退出 0，候选追迹末 IRQ `6966/0` 并清退。

`sbm-timing/paired-idr-spans-1/` 在相同 boot、SDDM 及 CPU 6–7
的私有 tmpfs 工况交错运行。候选功能轮 600/600 帧高 8 位像素、
源 PTS、只读 PRIME2 和自然 EOF 均通过。六轮无追迹均交付
600 帧，源 PTS 一致并自然 EOF。

| 第 300→600 帧尾速（fps） | 第 1 轮 | 第 2 轮 | 第 3 轮 | 中位 | 最慢 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 首组切片借用基线 | 61.100 | 61.029 | 60.401 | 61.029 | 60.401 |
| IDR 分段候选 | 60.102 | 60.285 | 60.172 | 60.172 | 60.102 |

两包本批各 3/3 达到 60 fps。候选三对尾窗分别多用
81.473、60.630、18.952 ms，后续沿用首组切片借用包为基线。
板测和复算退出 0，59 项回包 SHA 匹配，末 IRQ `11166/0`，
VE 和暂存已清退。逐轮命令与时戳见回包 `board.log`、
`*.clock.json` 和 `local-review.json`。

###### A1 默认包启用切片借用与首调等待

默认构建对符合 UHD Main10 单片重排条件的提交借用首组
VA 切片缓冲。重排 P/B 图成功入队后，驱动在首次常规 SDK
调用前请求一次 125 µs 睡眠。16 项提交回归核验了首组借用、
重复提交、映射时写时复制及提前销毁。

用当前工作树的源码快照经普通 `make deb` 重建
`libva-cedarc_0.1.0-16_arm64.deb`，与已验切片借用包逐字节一致，
SHA-256 为
`af8ad21efa2b9629f5c61c0c0c56fb5c27e8af107d0c9b25a92a5e5599a45d65`。
源码快照、测试和构建命令见 `default-a1/integrated-slice-wait/package/`。

`default-a1/hil-slice-wait-1/` 在 163 双锁下用新产物复核
同一 A1 十秒原片。四轮使用 `6.6.98-20+hwperf2-aw2511` 同一
boot、SDDM PID 5232、CPU 6–7 和 `/dev/shm` 私有暂存。原版
FFmpeg 功能轮逐帧匹配高 8 位软件参考 **600/600**，通过源 PTS、
单对象只读 NV12 PRIME2 和自然 EOF 核验。

原版 FFmpeg `wrapped_avframe -f null` 三轮各交付 600 帧。
第 300→600 帧尾速为 **60.690／60.282／60.883 fps**，
中位／最慢为 **60.690／60.282 fps**，三轮均达到 60 fps。
板测和逐帧复算退出 0，39 项回包 SHA 匹配，末 IRQ `13566/0`，
VE 和暂存已清退。精确命令、实载指纹及逐轮时戳见
`board.log`、`*.clock.json` 和 `local-review.json`。

###### 同启动十秒 VA 与 OMX 私有 EOS 配置对照

补充对照使用 A1 原包十秒片、同一 `iovaret1` 候选和原装 OMX 库。
从已验归档取私有 `gstomx.conf`，只在 `omxhevcvideodec` 的 `hacks`
字段追加 `signals-premature-eos`。板测核对配置 SHA、插件实际报告
的 `hacks` 及加载库。两路固定 CPU 6–7，沿用 `wrapped_avframe -f null`
与不限速 `fakesink`，以第 300 至 600 帧的交付间隔复算尾速。

首批在传包前发现 SDDM 会话已切换，退出 75。接续批次在双锁内
记录起点的 SDDM 会话，`6.6.98-18+gpudf2-aw2511` 同一 boot、
SDDM PID 24722 下，两路各通过 **600/600 帧**可见高 8 位像素、
源 PTS 和自然 EOF／EOS。OMX 功能轮与三轮计时均核实了
`signals-premature-eos` 和实际配置 SHA
`4ba849e1df0cdea360fa68993dfde0d797b1881c28549f0e82be4b00352daa7f`。

| 路径 | 三轮交付（帧） | 三轮尾速（fps） | 中位（fps） | 最慢（fps） | 达 60 fps |
| --- | ---: | ---: | ---: | ---: | ---: |
| VA `iovaret1` | 600／600／600 | 61.158／36.241／60.852 | 60.852 | **36.241** | 2/3 |
| OMX 私有 `signals-premature-eos` | 600／600／600 | 57.356／57.585／55.844 | 57.356 | **55.844** | 0/3 |

六轮均交付完整源 PTS 并自然结束，VE0／VE2 IRQ 增量各为 `+600/+0`。
VA 第 2 轮的尾窗为 **8,277.831 ms**，其中第 598 到 599 张显示图
的交付间隔为 **3,412.424 ms**。这两张显示图分别对应 AU600 和
AU599，该间隔计入最慢值。VA 三轮每轮 IOVA GET／FREE 均为 34／34。

采集和独立复算均退出 0，73 项回包 SHA 匹配，末 IRQ `18120/0`。
设备引用归零，两路 PM 均为 `suspended`，私有 SDK 和暂存已清退。
`iova-reuse/private-eos/hil-2/` 保留原始交付时戳、`timing-review.json`
及 `board.log`。`report.tar.gz` 的 SHA256 为
`e8611deea0c9e63696e7f31b947ec4fedbf76e74a6603b74848f409589d8723a`。

```bash
q=.qa/hevc-main10-b-a1-10s/au62-boundary/iova-reuse/private-eos
admission=6c7791869f2dbdb9ce26383be53cb1947ad88892def9e336e47b73ea377c24ca
args=(--requalify-log "$q/requalify-current.log" --requalify-sha256 "$admission" hil-2)
python3 -B "$q/run.py" --check "${args[@]}"
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B "$q/run.py" --locked "${args[@]}"
(cd "$q/hil-2" && sha256sum --strict --status -c report-files.sha256)
python3 -B "$q/../review_timing.py" "$q/hil-2"
```

###### A1 显示末两帧的 EOF 排空

沿用同一 `iovaret1` 主包、A1 十秒片、原版 FFmpeg 和 CPU 6–7。
诊断在 FFmpeg 子进程中记录 `vaEndPicture`、VE 等待、
`av_read_frame` 的 EOF、解码器空包与收帧、滤镜输入与输出以及
`pipe:1` 帧统计的 `avio_flush`。采集端也用 `CLOCK_MONOTONIC`，
按显示顺序对齐第 598 至 600 帧。每轮诊断在板端复算后再放行
VA 与私有 `signals-premature-eos` OMX 的无追迹交错计时。

首批两路功能和首轮诊断均完成。复算多要求了一次滤镜读取返回 EOF，
批次退出 75。修正后以实测的 `av_buffersrc_close` 和完整交付
核验滤镜结束。首轮同一回包的 7,030 条记录复算通过，显示帧
598→599 间隔为 0.202 ms。接续保留该轮的原 SDDM 会话及回包
指纹，在新会话重验两路功能并采集后五轮诊断。

六轮诊断均记录 600 次成功的 `vaEndPicture` 和 600 次 VE 等待。
最后一次 End 返回领先显示帧 598 的交付 0.422–1.620 ms。
598→599 的交付间隔为 0.183–0.549 ms。接着交错各三轮无追迹
计时，两路每轮均交付 600 帧及源 PTS，自然 EOF／EOS。

| 路径 | 三轮尾速（fps） | 中位（fps） | 最慢（fps） |
| --- | ---: | ---: | ---: |
| VA `iovaret1` | 60.879／64.434／39.983 | 60.879 | **39.983** |
| OMX 私有 `signals-premature-eos` | 56.438／59.036／58.574 | 58.574 | **56.438** |

无追迹 VA 第 3 轮在显示帧 598→599 之间再次出现长间隔，为
**2,610.195 ms**。该轮 FFmpeg 自身的终报 `speed=0.797x`，
前次 3.412 秒间隔轮的终报为 `0.762x`。终报在 `sch_stop` 和写完
trailer 后读取 FFmpeg 进程内的单调时钟。采集与复算退出 0，
118 项回包 SHA 匹配，末 IRQ `27720/0`，已清退。
`eof-tail/hil-2/` 保留六轮诊断与无追迹计时原始时戳。

```bash
base=.qa/hevc-main10-b-a1-10s/au62-boundary/iova-reuse
q="$base/private-eos/eof-tail"
observer=f830bbd8e9d9c5c82be6c8d55f3e3f7f4d87c29ee3eaae01da5859bfd0a16d07
admission=eb102ee706779ab3c87bf6f1c50aa2d5e0ea8fb8103c5447ad08e45bcac0fa94
prior=e339a4dd2917e0bb62ef6da57289a38ee328b09557590176ea37db1206bf3be7
args=(--observer-sha256 "$observer" --requalify-log "$q/requalify-resume.log"
      --requalify-sha256 "$admission" --resume "$q/hil-1" --resume-sha256 "$prior" hil-2)
python3 -B "$q/run.py" --check "${args[@]}"
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B "$q/run.py" --locked "${args[@]}"
for job in diag-{1..6}; do
    python3 -B "$q/diagnose.py" "$q/hil-2" "$job"
done
python3 -B "$base/review_timing.py" "$q/hil-2"
```

###### 第 598 帧后的进程外采样

首版采集器在第 598 帧后首次导入采样模块。六轮中，进入采样器前
已用 18.426–31.942 ms，进入时管道均可读。修正版在启动 FFmpeg
前导入模块，采集线程沿用原来的阻塞 `readline()`。旁线程收到第
598 帧通知后，若第 599 帧迟到 100 ms，采集子进程各线程状态、
采集线程状态、统计管道待读字节，以及 FFmpeg 当时写出的 EOF 日志。

修正版连续十轮 VA 均交付 600 帧及源 PTS，自然 EOF。
598→599 间隔为 **0.389–0.617 ms**。采集及复算通过，97 项回包
SHA 匹配，末 IRQ `37320/0`，已清退。连续运行结果见
`eof-tail/poll-tail/hil-2/`，两次秒级间隔来自前序 VA／私有 OMX
交错批次。

交错采样沿用原来的 VA、OMX 顺序，每块各三轮，最多两块。
旁线程只在 VA 工作进程对应的采集端启用。捕到至少 200 ms 的长间隔且取得样本时，
同批重新验两路像素及 PTS，再放行各三轮无追迹计时。

两块交错采样共十二轮，每轮完整交付 600 帧。六轮 VA 的
598→599 间隔为 **0.407–0.741 ms**，未触发长间隔采样。
两次秒级间隔均发生在最后解码的 AU600 已作为显示帧 598 交付之后，
且 FFmpeg 自身的转码完成时间也延长。当前仍缺秒级间隔现场的
FFmpeg 线程状态与排空事件时戳，具体阻塞点未确定。

正式三轮结果见 `eof-tail/hil-2/timing-review.json`。本次交错
采样与复算退出 0，105 项回包 SHA 匹配，末 IRQ `44520/0`，
私有 SDK 和暂存已清退。`eof-tail/poll-tail/hil-3/` 归档原始时戳、
逐轮采样结果和板测日志。

```bash
q=.qa/hevc-main10-b-a1-10s/au62-boundary/iova-reuse/private-eos/eof-tail/poll-tail
python3 -B "$q/run.py" --check --interleave hil-3
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B "$q/run.py" --locked --interleave hil-3
```

###### 第 598 帧后的双进程抓栈

采集端继续阻塞读原版 FFmpeg 的统计管道。独立进程在第 598 帧后观察
200 ms 阈值，触发时先取 EOF 日志及管道积压，再用板上 GDB 抓
FFmpeg 和采集进程的线程栈。真栈与快速路径已通过本机夹具，板端
同 UID 兄弟进程抓栈和分离已通过。

第一批在交错六对后遇到断电，SSH 退出 255。新启动后取回旧暂存，
108 项文件 SHA 匹配并清退。原 boot 的六轮 VA 都完整交付 600 帧、
源 PTS 一致（自然 EOF）。显示帧 598→599 间隔 **0.452–62.587 ms**，
各轮均低于阈值。按第 300 至 600 帧复算的最慢尾速为 **60.133 fps**
（抓栈诊断轮）。私有 OMX 五轮有完整逐帧记录，第六轮保留 600 帧
完成摘要，逐帧文件为全零，尾速不可复算。
见 `eof-tail/poll-tail/stack-tail/hil-1/recovered/`。

第三块在新 boot `3a2b7f26-e639-4642-a0fb-41c3f6fa28f4` 单独执行。
固定 CPU 6–7，VA 与私有 OMX 各通过 600/600 帧可见像素、源 PTS
和自然结束。交错六轮均完整交付。VA 的 598→599 间隔为
**0.460–0.468 ms**，`stack_gate=no-hit`。第 300 至 600 帧最慢
诊断尾速为 VA **60.392 fps**、私有 OMX **55.969 fps**。
准入、板测及复算均退出 0，80 项回包 SHA 匹配，末 IRQ `4800/0`，
两路 VE 休眠，私有 SDK 和暂存已清退。秒级停顿仍待现场归因。
见 `eof-tail/poll-tail/stack-tail/hil-2/`。

```bash
q=.qa/hevc-main10-b-a1-10s/au62-boundary/iova-reuse/private-eos/eof-tail/poll-tail/stack-tail
admission=987483ad4acc62a507d204573c46697fa5d2861a677341887e94c89100f4928f
args=(--requalify-log "$q/requalify-after-power.log" --requalify-sha256 "$admission" hil-2)
python3 -B "$q/run.py" --check "${args[@]}"
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B "$q/run.py" --locked "${args[@]}"
```

同一监视进程随后加入第 598 帧后的 **50 ms** 只读快照。快照
记录 EOF 日志、统计管道 `FIONREAD` 及双方线程状态，开始和结束
均在原始第 599 帧到达前才计为有效。双栈仍从第 598 帧计 **200 ms**。
本机 63.142 ms 的定向夹具在第 598 帧后 50.694–51.070 ms 取得
三类现场，GDB 未启动。快速夹具无快照，2.500 s 夹具完成两份
GDB 栈与分离。三组均逐字节保留 600 行，旧回包九轮复算一致。
见 `eof-tail/poll-tail/stack-tail/light-fixture.log`。

50／200 ms 版在同 boot、同 SDDM 和 CPU 6–7 再验。原版 FFmpeg VA
与私有 OMX 各通过 600/600 帧可见像素、源 PTS 和自然结束。
交错各三轮均交付 600 帧，VA 的 598→599 间隔为 **0.450–0.496 ms**，
三轮均无快照或 GDB 日志。按第 300 至 600 帧复算的最慢诊断尾速为
VA **60.501 fps**、私有 OMX **55.466 fps**。预检、板测和复算均
退出 0，80 项回包 SHA 匹配，末 IRQ `9600/0`，私有 SDK 与暂存
已清退。以上命令的批次名改用 `hil-3`，回包位于
`eof-tail/poll-tail/stack-tail/hil-3/`。

追加诊断可用 `--reuse-functions hil-4` 复用 `hil-3` 两路功能证据。
入口校验封存回包、候选包、片源、私有配置和运行库，板端在传包前
核对同 boot 的 SDDM 会话，再执行原顺序的最多三对交错诊断。
`hil-4` 收到 `function_gate=reused`，新增六轮各交付 600 帧。
VA 第 598→599 帧间隔为 **0.432–0.565 ms**，原始时戳复算确认
两档采样均未触发。VA／私有 OMX 最慢诊断尾速为
**60.663／57.079 fps**。预检、板测和复算均退出 0，76 项回包
SHA 匹配，末 IRQ `13200/0`，私有 SDK 与暂存已清退。
见 `eof-tail/poll-tail/stack-tail/hil-4/`。

###### 统计管道写入与采集端读返回

诊断版用进程私有 `LD_AUDIT` 仅观察 libavformat 对统计管道的
`write`。原版 FFmpeg 为 `pipe:1` 复制了描述符，观察器用 stdout
FIFO 的设备号和 inode 匹配实际 fd。写调用前后打 `CLOCK_MONOTONIC`
时戳，成功写入的原字节退出时才落盘。采集端仍使用阻塞 `readline()`，
在返回时取同钟时戳。分账按原始读窗口夹取写入入口和返回时刻。

`hil-5` 复用旧功能凭证时在传包前因 SDDM 会话换代退出 75。
`hil-6` 同一 boot、CPU 6–7，在批次实际 SDDM PID 11055 下重新验
两路功能，VA 与私有 OMX 各通过 600/600 像素、源 PTS 和自然结束。
交错各三轮都交付 600 帧。VA 三轮共 **1,800/1,800** 条写入与读取
逐字节匹配，写入均来自各轮同一个 mux 线程和 fd 4。

`stack-8` 显示帧 598→599 的 **9.880334 s** 分账如下。

| 写入开始前 | 写调用括区 | 写返回到读返回 |
| ---: | ---: | ---: |
| **9.880091 s** | **9.375 µs** | **233.459 µs** |

第 598 帧后的 **55.993 ms**，demux 线程处于 `D`，AArch64 系统调用
为 `write(2, …, 48)`，等待点是 JBD2 的 `do_get_write_access`。
stderr 指向 `/dev/mmcblk1p3` 上 ext4 暂存中的普通日志文件。
快照看到的 stderr 文件长 2,744 字节，最终日志在这个偏移处的
48 字节正是 `EOF while reading input` 的 demux 日志前缀。对应
FFmpeg 7.1.5 源码先写此日志，再排空 demux。采集线程在第 598 帧
后 57.943 ms 处于 `pipe_read`，快照开始时管道待读 0 字节。

50 ms 快照开始于第 598 帧后 50.783 ms，原始线程记录落在停顿内，
整份快照却到第 599 帧后 0.297 ms 才完成。复核为 `outside_window`，
后续 200 ms 双栈未启动。此次等待点已取得现场，较早两次秒级
停顿和 JBD2 等待的具体触发条件仍待对应证据。

预检、板测、写读复算及日志字节边界复算均退出 0。87 项回包
SHA 匹配，末 IRQ `18000/0`，私有 SDK 与暂存已清退。
见 `eof-tail/poll-tail/stack-tail/hil-6/stack-8.pipe-review.json`、
`stack-8.stack-watch.json`、`stack-8.log` 和 `board.log`。

```bash
q=.qa/hevc-main10-b-a1-10s/au62-boundary/iova-reuse/private-eos/eof-tail/poll-tail/stack-tail
admission=7459f898519384d1c2b7daa61d94c63e7b57402dafb2f1c84b2220d8203319dd
observer=144872ba16cce64077b1b694356f3775b01c553b804916795e4ac27397a850fb
args=(--requalify-log "$q/requalify-pipe-current.log" --requalify-sha256 "$admission"
      --pipe-write-observer "$q/pipe-observer/pipe-write.so" --pipe-write-sha256 "$observer" hil-6)
python3 -B "$q/run.py" --check "${args[@]}"
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B "$q/run.py" --locked "${args[@]}"
```

###### ext4 与私有 memfd 的 stderr 对照

`hil-7` 沿用 A1 十秒原片、原版 `/usr/bin/ffmpeg`、CPU 6–7 和同一
统计写入观察器。163 在同 boot、实际 SDDM PID 25018 下通过一次
VA 功能门，复验 600/600 帧可见像素、源 PTS 和自然 EOF。
三对诊断仅改变 stderr 落点，两臂同用原阻塞读返回时戳和 50／200 ms
监视器。每轮核对实际 fd 2 的设备号、inode 与目标，确认普通
文件在 ext4。私有 memfd 的日志在 FFmpeg 退出及计时结束后写回。

| 交错顺序 | ext4 尾速（fps） | memfd 尾速（fps） |
| --- | ---: | ---: |
| ext4 → memfd | 60.594 | 62.474 |
| memfd → ext4 | 60.889 | 60.916 |
| ext4 → memfd | 60.488 | 60.462 |
| 最慢 | **60.488** | **60.462** |

六轮各 600 帧，源 PTS 和自然 EOF 通过。用同一 `CLOCK_MONOTONIC`
复算了 **3,600/3,600** 条逐字节匹配的写读记录。第 598→599 帧读
间隔为 ext4 **0.444–0.478 ms**、memfd **0.451–0.471 ms**。
第 599 帧写调用在第 598 帧读返回前 **59.417–294.334 µs** 已完成，
所以这六个读窗全计入写返回后的分段。两档采样均未触发。本批
ext4 未复现秒级停顿，memfd 对该故障的效果仍待带故障对照。

预检、板测及复算退出 0，91 项回包 SHA 匹配。末 IRQ `22200/0`，
两路 VE 休眠，私有 SDK 与暂存已清退。入口用 `--stderr-ab` 并指定
同一冻结 `--pipe-write-observer` 及其 SHA。实际命令的准入文件为
`requalify-after-power.log`，回包位于 `eof-tail/poll-tail/stack-tail/hil-7/`。

###### demux EOF 日志与第 599 帧对齐

EOF 日志观察版用同一个进程私有 `LD_AUDIT` 记录 libavutil 对
stderr 的 `fputs` 调用和 libavformat 对统计管道的 `write`。
demux 前缀与 `EOF while reading input` 正文按同一线程、顺序和日志
原字节配对。两段 `fputs` 记录起止时戳，使用同一个
`CLOCK_MONOTONIC` 与第 599 帧统计写入、阻塞读返回对齐。对账保留
写调用的时间括区，分段只计入原始 598→599 读窗覆盖的时间。

`hil-8` 沿用 A1 原片、原版 FFmpeg、CPU 6–7 和 `hil-7` 的交错
顺序，在同 boot、实际 SDDM PID 33747 下重验 VA 功能。功能轮
600/600 帧像素一致。诊断各三轮都交付 600 帧，源 PTS 与自然 EOF
通过。原统计写读逐字节匹配 **3,600/3,600** 条，六组 EOF 前缀
和正文也与各轮 stderr 逐字节一致。两组实载同一新观察器且核对
了 fd 2 的落点，memfd 的日志在退出和计时结束后写回。

| 诊断量 | ext4 文件 | 私有 memfd |
| --- | ---: | ---: |
| EOF 前缀 `fputs` 括区（µs） | 58.167–79.833 | 23.208–27.792 |
| EOF 正文 `fputs` 括区（µs） | 4.833–4.916 | 3.167–3.250 |
| EOF 正文返回至第 599 帧写入开始（ms） | 141.016–144.331 | 140.712–143.256 |
| EOF 正文返回至第 599 帧读返回（ms） | 141.793–144.633 | 140.939–143.608 |
| 598→599 读间隔（ms） | 0.426–0.533 | 0.241–0.442 |
| 第 300→600 帧最慢尾速（fps） | **60.331** | **60.138** |

六轮 EOF 正文返回均早于第 598 帧读返回 **140.528–144.100 ms**，
两次 `fputs` 与 598→599 读窗的交集均为 0。50／200 ms 两档采样
均未触发，秒级故障对照仍待复现。

预检、板测及复算退出 0，97 项回包 SHA 匹配，末 IRQ `26400/0`，
两路 VE 休眠，私有 SDK 与暂存已清退。入口用 `--stderr-ab
--stderr-eof` 及 `--pipe-write-observer "$q/pipe-observer/pipe-write-eof.so"`，
观察器 SHA-256 为 `ba65c59224240dc1cbf666283e25df76dfc0e421438d7a784ec163a2c5ef4137`。
实际准入沿用 `requalify-after-power.log`。回包、起止时戳和写读
分账见 `eof-tail/poll-tail/stack-tail/hil-8/`。

###### 私有 ext4 文件写入负载下的对照

两组都在板端 ext4 暂存目录内创建一个私有负载文件。ext4 组的
stderr 也位于该目录。写入进程固定 CPU 2，逐块写入 96 KiB 并调用
`fdatasync`。发起写入的间隔至少 64 ms，共 256 块、24 MiB，
30 秒为发起写入的截止时间。每次写入与同步的时戳在内存中记录，
关文件和删除负载文件后归档。两组的 FFmpeg 均固定在 CPU 6–7，
用同一个 `CLOCK_MONOTONIC` 验证负载覆盖 demux EOF，并与第 599 帧
统计写入和读返回对账。

`hil-9` 沿用 `hil-8` 的探针、原版 FFmpeg 和十秒原片，实际 SDDM
PID 为 40325。功能门通过 600/600 帧可见像素与源 PTS。六轮
均交付 600 帧、源 PTS 匹配并自然 EOF。五轮负载各完成
**24 MiB、256 次同步**，活跃区间均覆盖 demux EOF 写入开始。
前两对各臂都有等量负载，诊断结果如下。

| 完整交错顺序 | ext4 尾速（fps） | memfd 尾速（fps） |
| --- | ---: | ---: |
| ext4 → memfd | 63.800 | 62.771 |
| memfd → ext4 | 62.850 | 62.594 |
| 最慢 | **62.850** | **62.594** |

第二对 ext4 的 demux EOF 前缀 `fputs` 持续 **19.582306 ms**，
在第 598 帧读返回前 **116.498 ms** 已返回。该轮 598→599
间隔为 **10.450111 ms**，其中第 599 帧写入前 **10.349361 ms**、
写调用括区 **4.042 µs**、写返回到读返回 **96.708 µs**。前缀
调用与该读窗的交集为 0。本批 ext4 的 EOF 写入未复现秒级等待。

第三对 ext4 也写满负载，尾速 **61.824 fps**。第三对 memfd
的 FFmpeg 完整交付后 **13.411 s**，负载进程发起了一次历时
**47.998 s** 的 `fdatasync`，最终触及写入截止，只完成
**233/256** 块（22,904,832 B）。板测等待写入器超时，退出 75。
该轮 600 条统计写读仍逐字节匹配。成对尾速采用前两对。

113 项回包 SHA 匹配，独立复算退出 0。后续在双锁内确认写入器
退出、负载文件已删、旧 SDK 与暂存清退，清退退出 0，末 IRQ
`30600/0`。同一启动的 SDDM 在清退前已换会话。入口在 `hil-8`
命令上加 `--write-load`，回包位于 `eof-tail/poll-tail/stack-tail/hil-9/`。

###### 第 570 帧触发的 EOF 附近负载

`hil-8` 和 `hil-9` 的 11 个合格轮中，第 570 帧读返回早于 demux EOF
前缀调用 **296.442–318.794 ms**。聚焦 EOF 的负载用第 570 帧的原始
读返回时戳通知已就绪的写入进程。两组都在 CPU 2 写 32 个 96 KiB
块，共 3 MiB。每块 `fdatasync`，写入发起间隔至少 64 ms。
计时复核用原始统计行核对该触发时戳，确认 demux EOF 前缀进入
实际首写到最后一次同步返回的窗口。

`hil-10` 沿用 `hil-8` 的同钟探针和交错顺序。163 在同 boot、SDDM
PID 41984 完成功能门和诊断六轮，各交付 600 帧、源 PTS 一致并
自然 EOF。诊断 **3,600/3,600** 条写读逐字节匹配。六轮的第 570
帧时戳与负载触发凭证相同，各完成 **32 块、3 MiB**。首写至最后
同步返回跨 **2.100–2.733 s**，EOF 前缀在触发后
**304.433–311.011 ms** 进入，覆盖 **6/6**。

| stderr 落点 | EOF 前缀 `fputs` 括区 | 598→599 读间隔（ms） | 第 300→600 帧最慢尾速（fps） |
| --- | ---: | ---: | ---: |
| ext4 文件 | 38.292 µs–22.377 ms | 0.306–0.454 | **60.356** |
| 私有 memfd | 10.875–15.041 µs | 0.408–0.431 | **60.508** |

第二对 ext4 的 EOF 前缀调用耗时 **22.376790 ms**，全段与
第 5 次 `fdatasync` 重叠，早于第 598 帧读返回 **116.691 ms**
结束。EOF 正文返回到第 599 帧写入开始为 **116.486 ms**。
第 599 帧写完早于第 598 帧读返回 **177.708 µs**。六轮的
598→599 读窗均落在第 599 帧写返回后。两档采样均未触发，
秒级故障对照仍待复现。

预检、板测和复算退出 0，115 项回包 SHA 匹配。末 IRQ
`34800/0`，两路 VE 休眠，私有 SDK、负载文件和暂存已清退。
入口在 `hil-9` 参数上加 `--write-load-eof`，回包位于
`eof-tail/poll-tail/stack-tail/hil-10/`。

###### EOF 前缀 10 ms 等待点采样

EOF 前缀诊断用独立非阻塞管道接收 demux 日志前缀 `fputs` 的
入口和返回通知。入口时戳与 stderr 账本相同，取于单条通知和
原 `fputs` 调用前。到入口后 10 ms 尚未返回时，监视器读取
demux 和负载写入器各自的 `/proc` 线程状态及等待点。复算用
同线程 EOF 正文与 stderr 原字节选中实际前缀，再核对采样区间
和第 599 帧写读时戳。第 598 帧之后的 200 ms 双栈继续用于
捕捉长读间隔。

本机 90.081 ms 的调用夹具在窗口内取得两个线程的等待点，
1.073 和 2.185 ms 的短调用均无采样。`strace` 核对关键窗
只读 procfs，账本在通知管道 EOF 后写入。见 `eof-prefix-fixture.log`。

`hil-11` 沿用 `hil-10` 第 570 帧触发的 3 MiB 负载与三对交错。
163 同 boot、实际 SDDM PID 55028 下，功能门和六轮均交付
600/600 帧，源 PTS 与自然 EOF 通过。3,600 条统计写读逐字节匹配，
六轮负载都覆盖 EOF，36 对前缀通知完整并确认零丢失。六个
实际 EOF 前缀与 stderr 账本的线程及起止时戳一致。

| stderr 落点 | EOF 前缀最长括区 | 598→599 读间隔（ms） | 第 300→600 帧最慢尾速（fps） |
| --- | ---: | ---: | ---: |
| ext4 文件 | 10.121047 ms | 0.437–0.820 | **58.101** |
| 私有 memfd | 36.208 µs | 0.237–0.465 | **58.603** |

`stack-7` 的 ext4 前缀 **10.121047 ms** 全段与负载第 1 次
`fdatasync` 重叠。超过 10 ms 后只剩 **121.047 µs**，复核为
`missed_snapshot`。前缀返回后 **137.270 ms** 开始写第 599 帧，
写完早于第 598 帧读返回 **35.917 µs**。该轮的 598→599 读间隔
为 **0.438040 ms**，其余五轮 EOF 前缀均低于采样阈值，200 ms
双栈未触发。

预检、板测和复算退出 0，133 项回包 SHA 匹配，末 IRQ `39000/0`，
两路 VE 休眠，私有 SDK 与暂存已清退。入口在 `hil-10` 的参数
上加 `--eof-prefix-watch`，改用 `pipe-write-eof-live.so`，SHA-256
为 `3cabaa4ea51892e5ed775b9024a35a8dfdb28f4fd956b524b227fe97ef1245d8`。
回包位于 `eof-tail/poll-tail/stack-tail/hil-11/`。

后续将 `poll()` 的整毫秒超时替换为 `select()` 的剩余秒数。
每次等待都从原始 `CLOCK_MONOTONIC` 的 10 ms 截止时刻重新计算，
收到返回通知时优先结账。仍分别记录 demux 和负载写入器的采样
起止，两份记录都落在阈值后、前缀调用返回前才判为捕获。

确定性夹具使用 `hil-11` 的 **10.121047 ms** 间隔和模拟时钟，
实际传给等待的剩余时间为 **9.678877 ms**。相对调用入口，
demux 的采样起止为 **10.000–10.040 ms**，写入器为
**10.045–10.105 ms**。将写入器采样延至调用返回后
3.953 µs，复核为 `outside_window`。9.999999 ms 的短调用
无采样。真进程夹具在 **18.080073 ms** 窗口取得两份逐线程
状态。两组夹具均退出 0，`hil-11/stack-7` 的复算与原回包
逐字节一致。见 `eof-prefix-deadline-fixture.log`。

`hil-12` 在同 boot、实际 SDDM PID 65550 完成功能门和交错三对。
沿用第 570 帧触发的 32 块、3 MiB 私有负载，六轮均写满且覆盖
demux EOF。各轮 600 帧、源 PTS、自然 EOF 通过，**3,600/3,600**
条统计写读逐字节匹配。36 对前缀通知完整且零丢失。

| stderr 落点 | EOF 前缀最长括区（µs） | 598→599 读间隔（ms） | 第 300→600 帧最慢尾速（fps） |
| --- | ---: | ---: | ---: |
| ext4 文件 | 88.083 | 0.304–0.492 | **60.093** |
| 私有 memfd | 43.333 | 0.462–0.478 | **60.239** |

六轮实板 EOF 前缀均低于 10 ms，采样命中为 0。同钟复算得到
EOF 前缀返回至第 599 帧写入开始为 **139.169–142.509 ms**，
第 599 帧写完均在第 598 帧读返回前。实板长间隔中的线程等待点
仍待复现。

预检、板测、独立复算退出 0，133 项回包 SHA 匹配，末 IRQ
`43200/0`，两路 VE 休眠，私有 SDK 与暂存已清退。沿用 `hil-11`
的参数和冻结的观察库，监视器 SHA-256 为
`9fe13281d9dbdbde9a49899eba967ad33ae6f095bb5038c0c61c831249ceb76d`。
回包位于 `eof-tail/poll-tail/stack-tail/hil-12/`。

###### 预计 EOF 前的单次私有文件同步

`hil-8` 至 `hil-12` 的 29 个合格轮中，第 588 帧读返回早于
demux EOF 前缀调用 **13.729–18.665 ms**。每轮在第 570 帧读回
后为私有 ext4 文件缓冲写入 **32 块、3 MiB**，按第 588 帧
的原时戳加 **12 ms** 发起一次 `fdatasync`，最多三对交错。
该同步与实际 EOF 前缀的先后和交集按 `CLOCK_MONOTONIC` 复算，
并保留第 599 帧的统计写读及 10 ms 等待点采样。

`hil-13` 沿用 `hil-12` 的原版 FFmpeg、CPU 6–7 和同钟观察器。
在同 boot、实际 SDDM PID 69528 下，VA 功能门逐帧像素与 PTS 通过。
诊断六轮均交付 600 帧、源 PTS 一致并自然 EOF，统计写读逐字节
匹配 **3,600/3,600** 条。六轮各写满 3 MiB 并执行一次
`fdatasync`，两个触发时间均与原始统计行一致。

| 交错顺序 | ext4 同步与 EOF 重叠（µs） | memfd 同步与 EOF 重叠（µs） | ext4 尾速（fps） | memfd 尾速（fps） |
| --- | ---: | ---: | ---: | ---: |
| ext4 → memfd | 56.375 | 36.917 | 60.447 | 60.460 |
| memfd → ext4 | 78.584 | 36.459 | 61.949 | 60.843 |
| ext4 → memfd | 0 | 33.208 | 11.696 | 61.164 |

前两对两臂的同步都在实际 EOF 前缀调用前发起并与之重叠，
第 300→600 帧最慢诊断尾速为 **60.447／60.460 fps**。全批
三轮的最慢值为 **11.696／60.460 fps**。

第三对 `stack-11` 的 ext4 EOF 前缀调用为 **20.924272876 s**。
10 ms 监视器在原调用内取得两份等待点。demux 在入口后
**10.197–12.898 ms** 采样，处于 `D`，执行
`write(2, …, 48)`，等待点 `do_get_write_access`。负载写入器在
**12.914–13.819 ms** 采样，处于 `D`，执行首块
`pwrite64(3, …, 98304, 0)`，等待点同为 `do_get_write_access`。
首块 `pwrite64` 的 **21.225332 s** 括区覆盖整个 EOF 前缀调用。
计划同步提前 **4.596 ms**，实际 `fdatasync` 在前缀返回后
**8.193 ms** 发起，第 600 帧已先交付 **7.597 ms**。

同轮 EOF 前缀返回后 **0.458 ms** 开始写第 599 帧。原始
598→599 读间隔为 **20.781266800 s**，分账为写入前
**20.781207299 s**、写调用括区 **7.209 µs**、写返回到读返回
**52.292 µs**。该轮对照的 memfd 前缀为 **33.208 µs**，其单次
同步与 EOF 重叠。两个分支的实际同步覆盖见上表。

板测及修正后的离线复算均退出 0，133 项回包 SHA 匹配。末 IRQ
`47400/0`，两路 VE 休眠，私有 SDK 与暂存已清退。入口在
`hil-12` 参数上加 `--write-load-eof-sync`，回包位于
`eof-tail/poll-tail/stack-tail/hil-13/`。

###### 写入器独立采样和等暴露对照

写入器为每次 `pwrite64` 和 `fdatasync` 发出同钟起止通知。
独立监视器在调用仍在途时，于入口后 10 ms 和 500 ms 读其
线程状态。复算将每对通知与原写入账本、实际 demux EOF 入口
对齐。这样两臂的存储等待均可独立取证。

以 `hil-13` 的约 21 秒写入为参照。本批成对长等待要求两臂均有
覆盖 EOF 入口的 `pwrite64`，调用跨度至少 10 秒，时长之比不超过
2。两臂在该调用内、EOF 入口前后均须见到写入器
`D / do_get_write_access`。各轮仍保留 600 帧、源 PTS、自然 EOF
及第 300→600 帧尾速的独立结果。

`hil-14` 沿用 `hil-13` 的 3 MiB 和第 588 帧后 12 ms 单次同步。
同 boot、实际 SDDM PID 82006 下，VA 功能门逐帧像素与 PTS 通过。
交错三对均交付 600 帧、源 PTS 一致且自然 EOF，统计写读逐字节
匹配 **3,600/3,600** 条。198 个写入器调用通知与原账本完全匹配，
零丢失。

| stderr 落点 | 最长 `pwrite64`（ms） | 覆盖 EOF 的 `fdatasync` | 第 300→600 帧最慢尾速（fps） |
| --- | ---: | ---: | ---: |
| ext4 文件 | 1.396629 | 3/3 | **60.312** |
| 私有 memfd | 1.036377 | 3/3 | **60.516** |

六轮同步均覆盖 EOF，写入器在 10 ms 和 500 ms 共取得八份
调用内状态，均见 `fdatasync(3)` 的 `D / mmc_blk_rw_wait`。
第一对的同步跨度为 ext4 **1.014384 s**、memfd **1.176166 s**，
两臂各有两个上述等待点样本，尾速 **60.366／60.516 fps**。
三对中符合本文 JBD2 长等待条件的为 **0/3**，仍缺 `hil-13`
秒级 `pwrite64` 的同等级对照。

板测和按 JSON 内容独立复算均退出 0，151 项 SHA 匹配，末 IRQ
`51600/0`，两路 VE 休眠，私有 SDK 与暂存已清退。入口在
`hil-13` 参数上加 `--write-wait-watch`，回包位于
`eof-tail/poll-tail/stack-tail/hil-14/`。

###### 将私有写入移到预计 EOF 前

`hil-10` 至 `hil-14` 的 30 轮中，第 588 帧读返回比 EOF 前缀
调用早 **13.729–18.665 ms**。`hil-14` 的 32 块缓冲写入持续
**7.591–14.510 ms**。将同样的 3 MiB 写入计划到第 588 帧
读回后 **2 ms**，给 10 ms 写入器采样留出 EOF 前的窗口。
单次同步到第 588 帧后 12 ms 且 32 块写完才发起。复算从
实际 `pwrite64` 括区和等待点判定 EOF 覆盖，按三对交错保留
完整交付与最慢尾速。

`hil-15` 同 boot、实际 SDDM PID 84831 完成功能门和三对诊断。
六轮均交付 600 帧、源 PTS 一致并自然 EOF，**3,600/3,600** 条
统计写读逐字节匹配，198 个负载调用与通知账本一致。各轮写满
32 块、3 MiB 并同步一次。两种触发时间都与第 588 帧读回时戳
一致，实测首笔写入提前 EOF **13.951–14.283 ms**。

| stderr 落点 | 实际 `pwrite64` 覆盖 EOF 入口 | 最长 `pwrite64`（ms） | 第 300→600 帧最慢尾速（fps） |
| --- | ---: | ---: | ---: |
| ext4 文件 | 1/3 | 32.609770 | **60.305** |
| 私有 memfd | 0/3 | 0.901786 | **60.461** |

第二对 ext4 的 `stack-10` 第 5 块 `pwrite64` 在 EOF 前缀
前 **12.398 ms** 发起，前缀返回后 **0.195 ms** 才完成。
EOF 前缀 `fputs` 持续 **20.016676 ms**，两线程在该窗口内
均为 `D / do_get_write_access`。demux 执行 `write(2, …, 48)`，
负载写入器执行 `pwrite64(3, …, 98304, 393216)`，独立写入器
采样也在同一调用中见到相同等待点。

同轮 EOF 前缀返回后 **121.341 ms** 开始写第 599 帧，第 599 帧
写完提前第 598 帧读返回 **169.957 µs**。该轮 598→599 读间隔
**0.448373 ms**。本批同等级秒级 JBD2 长等待配对为 **0/3**。

实际预检、板测和复算退出 0，151 项回包 SHA 匹配，末 IRQ
`55800/0`，两路 VE 休眠，私有 SDK 和暂存已清退。入口在
`hil-14` 参数上加 `--write-load-eof-pwrite`，回包位于
`eof-tail/poll-tail/stack-tail/hil-15/`。

###### 按写入器等待点启动 FFmpeg

`hil-16` 在 `hil-15` 参数上加 `--write-wait-gate`。每个候选先
启动同样的 3 MiB 私有写入器。独立探针在 `pwrite64` 入口后
10 ms 或 500 ms 采到 `D / do_get_write_access` 才启动原版
FFmpeg。触发的同笔写入到第 12 秒仍在途时加取一次快照。
按同钟时戳核对该调用是否覆盖实际 EOF 入口，及入口前后是否
采到同一等待点。三对仍按 ext4→memfd、memfd→ext4、
ext4→memfd 交错。跳过的候选保留负载账本和 IRQ 增量。

163 同一启动、SDDM PID 99045 上，独立功能轮的高 8 位像素与
源 PTS 均为 **600/600**，自然 EOF，VE0 IRQ 增量为 600。
六个候选各完成 32 次 96 KiB 写入和一次 `fdatasync`，198 笔
调用与通知时戳逐项匹配。ext4／memfd 候选中最长的 `pwrite64`
分别耗时 **0.813207／0.785624 ms**，均早于 10 ms 采样点返回。
六次 `fdatasync` 持续 **1.035–1.505 s**，12 份同步调用内样本
均为 `D` 状态，其中 11 份 `wchan=mmc_blk_rw_wait`，一份读值为 `0`。

两臂触发数均为 **0/3**。六个候选的 IRQ 增量各为 `0/0`，没有
FFmpeg 播放记录或第 300、600 帧时戳。同等级长等待配对 **0/3**，
两臂本批尾速均缺测。板测和独立复算退出 0，88 项回包 SHA
匹配，末 IRQ `56400/0`，两路 VE 休眠，私有 SDK 和暂存已清退。
逐槽账本见 `eof-tail/poll-tail/stack-tail/hil-16/local-gate-account.log`。

###### 第 570 帧触发的三对复测

`hil-17` 按 `hil-13` 的顺序跑六轮 A1。FFmpeg 每轮从片头启动，
采集端读回第 570 帧后触发 32 块、3 MiB 私有写入，读回第 588 帧
后 12 ms 到达单次同步的计划时刻。命令沿用 `hil-14` 的
`--write-load-eof-sync --write-wait-watch` 组合。第 300 帧和
第 600 帧的读回时戳用于计算尾速，写入器和 demux 的同钟记录
用于核对长等待配对。

163 双锁下，功能轮高 8 位像素、源 PTS 均为 600/600，只读 PRIME2
与自然 EOF 通过。同一启动、同一 SDDM 实例（PID 100597）下，
六轮各交付 600 帧，源 PTS 全部匹配，自然 EOF，各轮 VE0/VE2 IRQ
增量为 600/0。3,600 条统计写读与 198 个负载调用完成对账。

| 配对 | 实际先后 | ext4 第 300→600 帧（fps） | memfd 第 300→600 帧（fps） |
| --- | --- | ---: | ---: |
| 1 | ext4 → memfd | 35.346 | 60.170 |
| 2 | memfd → ext4 | 60.588 | 60.036 |
| 3 | ext4 → memfd | 58.867 | 60.611 |
| 三轮最慢 | | **35.346** | **60.036** |

第一对 ext4 的首块 `pwrite64` 耗时 **3.997161 s**，覆盖整个
**3.684913 s** 的 demux EOF 前缀调用。前缀探针在 demux 的
`write(2, …, 48)` 和写入器的 `pwrite64` 上均采到 `D / __lock_buffer`。
598→599 帧的 **3.544006 s** 中，**3.543649 s** 发生在第 599 帧
写统计管道前。第三对 ext4 的 EOF 前缀耗时 **360.828 ms**，同窗
两线程均采到 `D / do_get_write_access`，此时写入器在 `fdatasync`。

三轮 memfd 均由 `fdatasync` 覆盖 EOF 入口，最长 `pwrite64` 为
**1.106 ms**。按两臂 `pwrite64` 至少 10 秒、覆盖 EOF、前后等待点
和时长比筛选，同等级配对为 **0/3**。本批板测退出 0，155 项回包
SHA 匹配，末 IRQ `60600/0`，两路 VE 休眠，私有 SDK 和暂存已清退。
逐轮时戳在 `eof-tail/poll-tail/stack-tail/hil-17/local-tail-review.log`。
18 份回执复算一致，配对复核退出 1 表示长等待配对不足。

##### Main10 B A1 原装 OMX 输出 EOS 与末帧回调

同片按解码顺序提交的 AU598、599、600 对应显示帧 600、599、598。
163 双锁下的两轮原装配置追迹，各核到 600 次成功提交、600 次
有效 FBM 出队和 600 次非空 `FillBufferDone`。下游均交付 599 帧。

| AU | 显示帧 | 源 PTS（s） | OMX 时间戳（µs） | SDK 提交／FBM 出队／非空 FBD／sink |
| --- | ---: | ---: | ---: | --- |
| 598 | 600 | 9.983333333 | 10016666 | 1／1／1／0 |
| 599 | 599 | 9.966666666 | 10000000 | 1／1／1／1 |
| 600 | 598 | 9.950000000 | 9983333 | 1／1／1／1 |

最后显示帧已在输出端口 `EventBufferFlag(EOS)` 前从 FBM 出队。
它的非空 `FillBufferDone` 分别晚于输出 EOS **1.032／0.267 ms**，
晚于 GStreamer 记录结束排空 **0.833／0.027 ms**。两次末帧回调
均在管线 Flush 前发生，其中一轮回调还早于 sink 收到 EOS。另一次
只开 CedarC 观察器，同样取出全部 600 张图，交付第 599 帧后自然
EOS。

同一批原装配置无追迹交付 **600／599／600 帧**。两轮完整交付的
尾速为 **59.472／57.895 fps**。连同前四次，原装配置完整交付率
为 3/7，三个完整轮的条件中位／最慢值为 **57.895／56.313 fps**。
六次诊断及计时进程均自然 EOS
并进入 NULL，各增量 `VE0 +600 / VE2 +0`。采集与复算退出 0，
61 项回包 SHA 匹配，末 IRQ `89400/0` 并清退。逐帧结果在
`.qa/hevc-main10-b-a1-10s/omx-eos/hil-1/au598-600.json`，
原始回调在同目录 `01-trace.gst.log` 和 `03-trace.gst.log`。

```bash
q=.qa/hevc-main10-b-a1-10s/omx-eos
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B "$q/run.py" \
  --locked --modes trace,audit,trace,raw,raw,raw hil-1
python3 -B "$q/review.py" "$q/hil-1"
```

用同一插件的内建 `signals-premature-eos` 做进程私有配置复验。
配置只在 `[omxhevcvideodec]` 追加该项。它在输出 EOS 已置位且
队列为空时允许一次最长 33 ms 等待，再取缓冲或结束排空。
追迹实见 `gst_omx_port_acquire_buffer` 在 port 1 EOS 后继续等待。
显示帧 600 的 FBD 晚于输出 EOS **6.537 ms**，早于结束排空
**35.845 ms**，sink 收到 600 帧后自然 EOS。

私有配置的功能轮通过 **600/600** 帧 `>>2` 高 8 位可见像素、源 PTS
和自然 EOS。三轮无追迹均交付 600 帧，尾速为 **55.817／60.613／
55.125 fps**，中位／最慢 **55.817／55.125 fps**，1/3 轮达到
60 fps。原装配置诊断和私有配置复验的 boot、SDDM PID `166002`、
CPU 0–7、系统 CedarC 配置和实载插件／厂商库一致。b11 VA 的
**59.548 fps** 最慢尾速来自先前批次。

复验五轮均进入 NULL，VE0／VE2 IRQ 各增量 `+600/+0`。采集及
复算退出 0，53 项回包 SHA 匹配，末 IRQ `92400/0` 并清退。
见 `.qa/hevc-main10-b-a1-10s/omx-eos/hil-grace/` 的
`effective-omx-config.log`、`02-trace.gst.log` 和
`independent-check.log`。

```bash
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B "$q/run.py" \
  --locked --premature-eos --modes function,trace,raw,raw,raw hil-grace
python3 -B "$q/review.py" "$q/hil-grace"
```

###### 原装 OMX 同片 tmpfs 末帧复测

163 双锁下用原装配置追迹三轮。同一 `hwperf2` boot、SDDM
PID 9763、CPU 6–7，片源和日志均在 `/dev/shm` 私有暂存。
三轮都对齐了 600 个源 AU、600 次成功 SDK 提交、600 次 FBM
出队及 600 次非空 `FillBufferDone`，并自然 EOS、进入 NULL。
最终显示图为解码顺序 AU598，源 PTS `9.983333333 s`，
OMX 时间戳 `10016666 µs`。

| 轮次 | sink 交付 | 末帧 FBD − 端口 1 EOS（ms） | 末帧 FBD − Gst 完成排空（ms） |
| --- | ---: | ---: | ---: |
| `01-trace` | 600 | −0.111 | −1.162 |
| `02-trace` | 599 | +2.831 | +2.661 |
| `03-trace` | 600 | −0.105 | −1.525 |

`02-trace` 的 AU598 经 `EmptyThisBuffer` 提交，CedarC 的
`SubmitVideoStreamData` 返回 0，FBM 在输出 EOS 前
1.730–1.793 ms 取出该图。端口 1 先发 `EventBufferFlag(EOS)`，
GStreamer 随后结束排空并向 sink 交付自然 EOS。AU598 的
15,667,200 B 回调晚于 sink EOS 2.333–2.397 ms，sink
交付止于第 599 帧。该轮的缺帧落在 OMX 输出回调与 GStreamer
排空的时序上。

采集与复算退出 0，46 项回包 SHA 匹配，末 IRQ `15366/0`，
VE 和暂存已清退。见 `.qa/hevc-main10-b-a1-10s/omx-eos/tmpfs/hil-1/`
的 `02-trace.gst.log`、`02-trace.observe.jsonl` 和 `frame600-review.json`。

```bash
q=.qa/hevc-main10-b-a1-10s/omx-eos
flock -x /tmp/opencode/remote-192.168.2.163 python3 -B "$q/tmpfs/run.py" --locked hil-1
python3 -B "$q/review.py" "$q/tmpfs/hil-1"
python3 -B "$q/review-frame600.py" "$q/tmpfs/hil-1"
```

GStreamer 的 Main10 B 接收计数包含提交失败的缓冲，以 `vaEndPicture` 的结果判定。
AVC High 10 在板上每帧取 20 点，与软件 `>>2` 匹配 0/3,540，原生线性 NV12 仍待验证。
固化样片保存在本地。当前 `ffprobe` 核对了 60 个视频包、2 秒时长以及关键包索引 0 和 30，
按 DTS 复算的平均／1 秒峰值净荷 **54.592460／59.231904 Mbps** 与原始记录一致。
重新编码后的文件 SHA-256 一致性待验证。

同源 AVC High 10 的历史回包按 AU 和 PTS 对齐后，唯一缺失的是第 60 个 AU（P 图，也是显示第 60 帧）。
原 MP4 的 PTS 为 `59/30 s`，运行管线记录为 `2,033,333,333 ns`，OMX／CedarC 使用
`2,033,333 µs`。包含 Annex B 封装的提交长为 `194,422 B`。

OMX 的 `EmptyThisBuffer` 和 `EmptyBufferDone` 各 60 次。末包的提交、返回 0、归还分别在日志
第 2336、2337、2354 行。同 PTS 的非空 `FillBufferDone` 和下游帧均缺失，另外 59 张逐 PTS
对应。输出 EOS 后的 12 次回调均为空。该诊断客户端自然 EOS、退出 0，批次回查因私有
GStreamer registry SHA 变化报 HOLD（75）。

另一份同源 OMX SDK 审计记录了 59 次 `FRAME_DECODED` 和 59 次非空 `RequestPicture`，
带 EOS 的调用在完成计数 59 时返回 `NO_BITSTREAM`。该轮的 SDK 完成事件无逐图 PTS。
原生 CedarC 四份满池回包的提交、SDK 完成计数、`RequestPicture` 取出和归还均为
**60／59／59／59**。真实 EOF 后传入 EOS，末次返回 `NO_BITSTREAM`，取图集合缺同一 `2,033,333 µs`。
这些历史回包的完成计数来自 SDK 成功返回，逐图身份只在取图时记录。
逐 AU 表和复核入口见 `.qa/avc-high10-au-audit/`。

随后在 163 板双锁下对同一 MP4 做原装 OMX 定向采样。现板 `libOmxVdec` 和 `libfbm` 的 SHA 与
历史回包不同，本轮两者均按实载核验。H.264 实际选择 `GetSbmInterface(4)`。末图 PTS
`2,033,333 µs` 的 `194,422 B` 提交成功，帧式 SBM 发布了同 PTS 的 7 B 和 194,415 B 两个描述符。
后者用同一描述符地址实际取出两次。

第一次取该数据描述符时，引擎返回 `FRAME_DECODED (1)`，同线程图像身份显示实际完成的是
AU 59（`1,966,666 µs`）。带 `eos=1` 的调用再次取到 AU 60 的描述符，SDK 取得 FBM 图
`id=11`，随后以 `valid=0` 归还同一图，调用返回 `NO_BITSTREAM (5)`。AU 60 的首个缺失事件是
**逐图解码完成**。59 张实际交付图均核对到同 PTS 的引擎成功返回、同一图像的 FBM 取出和
OMX 非空回调，AU 60 缺后三项。OMX 自然 EOS/NULL，探针 1,054 条、丢失 0 条。

首轮漏采通用取包调用点，并把系统插件别名误报为缺载。修正采样点和路径归一后，复验与离线核验
均退出 0，VE0／VE2 IRQ `+60/+0`，SDDM 批内同 PID，板端已清退。命令为
`flock -x /tmp/opencode/remote-192.168.2.163 python3 -B .qa/avc-high10-tail-hil/run.py --locked hil-31-r2`。
原始记录与逐图对账见 `.qa/avc-high10-tail-hil/hil-31-r2/`。

同源再采一批原装 OMX，比较 AU 59 和 AU 60 处理 VCL 时的实际返回。宏块门槛按该次
`H264ProcessNaluUnit` 的上下文计算，两帧均为 `240 × 135 = 32,400`。

| VCL 调用 | `eos` | `WAIT_VE_DE` ioctl 返回 | `H264VeIsr` 掩码 | 宏块寄存器读数／门槛 | NAL 返回 |
| --- | ---: | ---: | ---: | ---: | ---: |
| AU 59 | 0 | 1 | `0x3` | 27,005／32,400 | `0` |
| AU 60 首次进入 | 0 | — | — | — | `0xff` |
| AU 60 再次进入 | 1 | 1 | `0x3` | 26,040／32,400 | `0` |

AU 60 首次进入时，`H264DecoderDecodeSbmFrame` 在 `0x108f0` 匹配 `0xff`，本次引擎
随后报告完成的图像是 AU 59。AU 60 在 EOS 时执行了自身的 VE 调用，宏块数低于同函数的
完成门槛。帧式 SBM 取空后，`H264RequestOneFrameStream` 走 `0x12704`–`0x12728` 的 EOS
且剩余字节为 0 的分支，由 `0x12834` 调 `H264FlushDelayedPictures`。同次排空中，AU 59
从待显示队列在 `0xf370` 以 `valid=1` 归还，AU 60 在清理剩余主图槽的 `0xf1f4` 以
`valid=0` 归还，引擎最终返回 `NO_BITSTREAM (5)`。

本轮 OMX 客户端退出 0，自然 EOS／NULL，交付 59 帧，探针 1,411 条、零丢样，板端已清退。
采集脚本曾因一条 EBD 日志的类别前缀与正文拆行而退出 1。校正计数后，同一回包按实际缓冲字段
配对 60 个 ETB/EBD 与 59 个 FBD/sink，离线复核退出 0。
实测入口为 `flock -x /tmp/opencode/remote-192.168.2.163 python3 -B .qa/avc-high10-tail-hil/run.py --locked --nalu hil-31-nalu`。
见 `.qa/avc-high10-tail-hil/hil-31-nalu/` 的 `observe.jsonl`、`nalu-comparison.json` 和 `board.log`。

同源双锁复验比较了 AU 56（`2,000,000 µs`）和 AU 60（`2,033,333 µs`）的单 VCL P 图。
宿主捕获的两段 VCL 与 MP4 对应 sample 的 NAL 字节一致，原片严格软解 60 帧。
板上 `H264ConfigVbvRegisters` 的软件读头分别为 48 和 56 bit，与两段源 VCL 的 CABAC
起点一致。`VLD_LEN` 加上各自的头长恰好等于完整 NAL 长度。

| P 图 | `eos` | 配置起点 IOVA | `VLD_LEN`（bit） | 起解前 → IRQ 后 `VLD_OFFSET`（bit） | 推进（bit） | IRQ 后距配置末端（bit） | 宏块寄存器读数 |
| --- | ---: | --- | ---: | --- | ---: | ---: | ---: |
| AU 56 | 0 | `0xecc14edd` | 1,941,256 | 101,349,376 → 101,350,960 | 1,584 | 1,939,392 | 1,368／32,400 |
| AU 60 | 1 | `0xeccd4b1d` | 1,555,240 | 107,633,152 → 108,521,880 | 888,728 | 666,232 | 26,040／32,400 |

两图共用 32 MiB 环。`VLD_ADDR` 为 `0x6c00000e`，按匹配 ELF 的写入规则还原环基址
`0xec000000`，`VLD_END` 为 `0xedffffff`。起解前读回的偏移均比 SDK 配置起点大
280 bit，表中的推进量为两次寄存器读数之差。距配置末端的距离按配置起点、长度与 IRQ
后的读数计算。采样点为 `H264EnableIntr` 返回后及 `H264VeIsr` 写回状态前。

两图 `WAIT_VE_DE` 均返回 1，状态低三位均从 `0x0` 变为 `0x3`。按同组公开寄存器定义，
bit 0 表示 slice IRQ，bit 1 表示解码错误。`ERROR_CASE` 同时从 `0x40` 变为 `0x42`。
AU 60 的 VE 在完整配置窗口内提前结束，本次宏块寄存器读数低于 SDK 完成门槛。
AU 56 本次同样低于门槛，随后 AU 57 的 VCL 返回 `0xff`，SDK 在同一引擎调用里完成并交付
AU 56。AU 60 到 EOS 排空时仍无逐图完成事件，`0xf1f4` 以 `valid=0` 归还末图。
A733 上 `ERROR_CASE` bit 1 的具体触发条件待厂商确认，标准 VA 的 High 10 实板资格仍待验证。

首轮 `hil-31-ve` 的一条 EBD 被 CedarC 和 fakesink 输出拆断，采集退出 1。
复验将 GStreamer 调试日志独立写入 `omx-gst.log`，进程退出后再合并。
`flock -x /tmp/opencode/remote-192.168.2.163 python3 -B .qa/avc-high10-tail-hil/run.py --locked --ve hil-31-ve-r2`
与 `review-ve.py` 均退出 0。复验取得 60 ETB／60 EBD／59 FBD／59 sink，1,429 条样本、零丢样，
VE0／VE2 IRQ `+60/+0`，自然 EOS／NULL，SDDM 同 PID，板端已清退。
原始位流配置与读数见 `.qa/avc-high10-tail-hil/hil-31-ve-r2/observe.jsonl` 第 1309、1310、1312、
1398、1399、1401 行，对账与退出状态见同目录 `ve-comparison.json` 和 `board.log`。

#### AVC High 10 标准 VA 首次失败

163 板双锁下，原版 `/usr/bin/ffmpeg` `7.1.5-0+deb13u1` 使用从当前源码构建的
`libva-cedarc 0.1.0-16` arm64 主包。主包 SHA-256 前缀 `6d92c09d`，实载 `cedarc_rs`
驱动 SHA-256 前缀 `3c7dc42a`。原片与原装 OMX 回包使用同一 SHA。

FFmpeg 在首个 IDR 选择 `vaapi`，`vaQueryConfigProfiles` 返回 `VA_STATUS_SUCCESS`。
驱动公布的列表缺 `VAProfileH264High10`（36），FFmpeg 在匹配 H.264 profile 110 时
报告 `Codec h264 profile 110 not supported for hardware decode.`。libva trace 中
`vaCreateConfig`、建表面、建上下文和逐图调用均为 0 次。标准 VA 的 60 个 AU 均未提交，
因此该路径没有 CedarC 提交或解码返回值。FFmpeg 随后使用 `yuv420p10le` 软件解码 60 帧，
自然 EOF，进程退出 0。该轮 VE0／VE2 IRQ `+0/+0`，VA 硬解交付 **0 帧**。

| AU | OMX PTS（µs） | 原装 OMX 实际 SDK 调用 | FFmpeg 标准 VA |
| --- | ---: | --- | --- |
| 1 | 66,666 | 提交 402,841 B 返回 0，引擎返回 `FRAME_DECODED (1)`，交付该图 | 首个 IDR 的 profile 匹配失败，逐图提交未达 |
| 60 | 2,033,333 | 提交 194,422 B 返回 0。引擎在 EOS 返回 `NO_BITSTREAM (5)`，以 `valid=0` 归还该图 | 逐图提交未达 |

沿用上一轮 OMX 轨迹对账全部 60 个 AU。原装 OMX 的 60 次 CedarC 提交均返回 0，交付
59 帧。`flock -x /tmp/opencode/remote-192.168.2.163 python3 -B .qa/avc-high10-standard-va/run.py --locked hil-31`
与 `review.py` 均退出 0，SDDM 同 PID，板端已清退。
原始证据见 `.qa/avc-high10-standard-va/hil-31/`，首拒绝与回退在 `va.log` 第 114、117 行，
`va.trace.*` 保留查询结果，`comparison.json` 保留逐 AU 对账。

#### 显式启用 UHD AVC High 10 VLD

同源隔离包 `0.1.0-16~avc-high10-vld1` 以
`LIBVA_CEDARC_H264_HIGH10_EXPERIMENTAL=1` 启用此诊断。原版 FFmpeg 实际创建了
`VAProfileH264High10 (36) / VLD` 的 3840×2160 上下文和 NV12 表面，首个 IDR 的
`vaBeginPicture` 和两次 `vaRenderPicture` 均成功，VA 亮度与色度的 `bit_depth_minus8`
均为 2。首 AU 的重建长度为 402,078 B，离线重放与已核重建的同一 AU 逐字节一致。

CedarC `InitializeVideoDecoder`、`RequestVideoStreamBuffer` 和 `SubmitVideoStreamData`
均返回 0。FBM 申请的单主图报告 NV12、3840×2176、pitch 3840、UV 偏移 8,355,840、
总长 12,533,760 B，绑定到目标 VA DMA-BUF。VE0／VE2 IRQ 增量为 `+1/+0`。
同一个 AU 的 64 次 `DecodeVideoStream(eos=0)` 调用中，第 4 次返回 `OK (0)`，其余
63 次返回 `NO_BITSTREAM (5)`。首个 `vaEndPicture` 返回 `VA_STATUS_ERROR_DECODING_ERROR (23)`，
FFmpeg 退出 251，交付 0 帧、PRIME2 导出 0 次。同对象可见像素核验因此阻断。

同源原装 OMX 在首个 IDR 的 VE 调用后记录宏块读数 217。取到下一 AU 的 VCL 并返回
`0xff` 后，才记录首图完成。本轮 VA 的宏块读数未采集。

`make deb`、双锁采集和离线复核均退出 0。命令为
`flock -x /tmp/opencode/remote-192.168.2.163 python3 -B .qa/avc-high10-vld/run.py --locked hil-31`。
实载驱动、anchor 和 SDK 的 SHA 匹配，SDDM 批内同 PID，板端引用归零、PM 挂起，暂存已清退。
证据见 `.qa/avc-high10-vld/hil-31/`，`va.log` 第 130 行起记录 Init、首图提交、绑定和 SDK
返回，`va.trace.*` 记录 VA 状态，`first-idr.json` 保留关联结果。首张软件 `>>2` 的 NV12
参考 SHA 见同级 `first-nv12-reference.log`。

同包进一步在同一双锁批中补采首个 IDR 的 VLD 配置和 IRQ 后读数。High 10 原片同时经
VA 和当前板端原装 OMX 运行；已验的 UHD High 8-bit 片源经同一 OMX 路径运行。
两份输入独立编码，均为 L5.1、3840×2160、CABAC。首片的源 CABAC 起点均在 NAL 起始后
48 bit，首片 QP 分别为 −7 和 0，SPS 报告的位深分别为 10 和 8。

| 首 IDR | High 10 VA | High 10 OMX | High 8 OMX |
| --- | ---: | ---: | ---: |
| 取到的 IDR 描述符（B） | 402,048 | 402,048 | 419,043 |
| VLD 头长（bit） | 46 | 46 | 44 |
| 配置长度（bit） | 3,216,314 | 3,216,314 | 3,352,276 |
| 起解前偏移 → IRQ 后偏移（bit） | 536 → 6,032 | 6,648 → 12,144 | 6,648 → 3,358,680 |
| 两读间推进（bit） | 5,496 | 5,496 | 3,352,032 |
| IRQ 后距配置末端（bit） | 3,210,592 | 3,210,584 | 0 |
| IRQ 后 `STATUS` | `0x10010001` | `0x30010001` | `0x1` |
| `ERROR_CASE` 起解前 → IRQ 后 | `0x40 → 0x40` | `0x40 → 0x40` | `0x40 → 0x40` |
| 宏块读数／门槛 | 217／32,400 | 217／32,400 | 32,400／32,400 |
| IDR NAL 返回 | `0` | `0` | `3` |
| 引擎返回 | `NO_BITSTREAM (5)` | `FRAME_DECODED (1)` | `KEYFRAME_DECODED (3)` |
| 首图完成 | 无 | 有 | 有 |

High 10 的 VA 和 OMX 在同一 VCL 上配置相同的窗口，IRQ 后也只推进相同的 5,496 bit，
均停在窗口前部。三路 IRQ 后状态低三位都是 `0x1`，只置 slice IRQ。High 8 走完整窗口，
宏块读数达到门槛并完成。High 10 的首个 IDR 宏块停止原因仍待核。

三路板端 runner 均退出 0，High 10 VA 的 FFmpeg 子进程按诊断预期返回 251。High 10 VA
的 VE0／VE2 IRQ 增量为 `+1/+0`，两份 OMX 均为 `+60/+0`。SDDM 批内同 PID，
板端引用归零、PM 挂起，暂存已清退。命令为
`flock -x /tmp/opencode/remote-192.168.2.163 python3 -B .qa/avc-high10-vld/compare-idr-vld.py --locked hil-31-idr-vld`。
原始 VLD 事件见 `.qa/avc-high10-vld/hil-31-idr-vld/{high10-va,high10-omx,high8-omx}.observe.jsonl`，
关联结果见同目录 `idr-vld-comparison.json`。

同包同源双锁补采 `hil-31-idr`。VA 在 H.264 anchor 的私有命名空间实际选择
`GetSbmInterface(4)`，提交的 402,078 B 发布为 22 B SPS、8 B PPS 和 402,048 B IDR
描述符，三者均被取出。VA token 1 的 IDR 与 OMX `66,666 µs` 的 IDR 传入
`H264ProcessNaluUnit` 的 VCL 长度均为 3,216,360 bit。

| 首 IDR 实测 | VA | 原装 OMX |
| --- | --- | --- |
| IDR 取包 | 402,048 B，`observe.jsonl` 第 350 行 | 402,048 B，第 75 行 |
| VE 等待／ISR | `1`／`1` | `1`／`1` |
| 宏块寄存器读数／门槛 | 217／32,400，第 356 行 | 217／32,400，第 105 行 |
| 有 VE 读数的 IDR NAL 返回 | `0`，第 357 行 | `0`，第 106 行 |
| 同一引擎调用中后续事件 | 返回 `NO_BITSTREAM (5)`，第 358 行 | 下一 AU 的 VCL 返回 `0xff`，第 110 行，随后完成首 IDR 并返回 `FRAME_DECODED (1)` |

匹配的 `libawh264.so` 在 `H264ProcessNaluUnit` 的 `0x155c8`–`0x15600` 计算此逐行
图的门槛 `240 × 135`。`0x1560c`–`0x15610` 在宏块读数低于门槛时跳过当前图的完成分支，
本次两路 NAL 均返回 `0`。原装 OMX 后续首片的 `0xff` 进入帧式路径 `0x108f0`，
`0x10ed4` 调用 `H264CongigureDisplayParameters`，第 111 行记录的是此前 IDR。
VA 在首个 `vaEndPicture` 内仅提交 token 1，引擎 64 次调用为 1 次 `OK` 和
63 次 `NO_BITSTREAM`，首图无完成事件。清退时同一 FBM 图以 `valid=0` 归还。

`flock -x /tmp/opencode/remote-192.168.2.163 python3 -B .qa/avc-high10-vld/run.py --locked --idr-audit hil-31-idr`
与 `review-idr.py` 均退出 0。探针记录 420 条、零丢样，FFmpeg 退出 251，交付 0 帧，
VE0／VE2 IRQ `+1/+0`，板端已清退。原始事件、VA trace 和合并对照见
`.qa/avc-high10-vld/hil-31-idr/`，原装 OMX 的对照行号来自
`.qa/avc-high10-tail-hil/hil-31-ve-r2/observe.jsonl`。

#### High 10 首 IDR 的 SDK 返回、FBM 出队和归还

用同批 `hil-31-idr-vld` 的 High 10 VA 和原装 OMX 对齐同源首图。两路实载
`libawh264`、`libvdecoder`、`libvideoengine`、`libsbm`、`libfbm` 的 SHA 逐项相同。
VA 使用显式启用 High 10 VLD 的 `vld1` 包。下表的事件行号分别对应
`high10-va.observe.jsonl` 和 `high10-omx.observe.jsonl`。

| 同源首图 | VA | 原装 OMX |
| --- | --- | --- |
| 第一次处理 IDR VCL | NAL `0xfa`（353），引擎 `OK`（354） | NAL `0xfa`（76），引擎 `OK`（77） |
| 实际申请图槽和触发 VE | `fbm_request`（355），宏块 217／32,400（361） | `fbm_request`（101），宏块 217／32,400（107） |
| 实际触发 VE 所在调用 | 第 5 次调用返回 `NO_BITSTREAM (5)`（363） | 下一 AU 的 P 片返回 `0xff`（112），同次引擎调用返回 `FRAME_DECODED (1)`（115） |
| 首图发布及显示取出 | `picture_finish`、`fbm_share`、`FbmRequestPicture` 调用均为 0 | 同一图槽完成、发布、`FbmRequestPicture` 出队和 `RequestPicture` 返回（113／114／119／121） |
| SDK 归还和图槽后续状态 | 结束重试后，`H264DecoderRest` 内的 `H264FlushDelayedPictures` 以 `valid=0` 归还绑定图槽（423／424） | 同一图槽在 `H264ExecuteRefPicMarking` 以 `valid=0` 归还（251），随后再次被申请（382） |

两路首次 `OK` 均发生在 FBM 申请和 VE 触发之前。匹配 ELF 中首图扫描类型探测
由 `H264DecodePictureScanType` 返回 `0xfa`，调用方在 `0x10d5c` 检查该值，
跳至 `0x10c5c` 写入继续处理状态，再返回 `0`。下一次实际处理的 IDR
仍为同一 `FramePic`。VA 的 64 次 `eos=0` 调用前 3 次返回 `5`，第 4 次返回
`0`，随后 60 次返回 `5`。驱动在取得 `FRAME_DECODED` 或 `KEYFRAME_DECODED`
时验证已绑定的当前图，验证成功后才处理显示队列。预算耗尽后，
`stream_submit_spans()` 依次调用 reset、解除绑定和回收，返回 `-1`。
`stream_submit()` 将该结果映射为 `VA_STATUS_ERROR_DECODING_ERROR (23)`。
恢复的 vld1 Rust 源文件与 `source-build.sha256` 一致。实载驱动的
`0x452e4`–`0x452ec` 将底层非零返回映射为 `0x17`。
首图绑定与 reset 归还的 `VideoPicture`、图槽 ID、数据地址和 SDK fd 一致。

OMX 在 66,666 µs 交付首图的 12,533,760 B。`high10-omx-gst.log` 第 550／560 行
通过同一 OMX 输出缓冲头核对 `FillBufferDone` 和后续 `FillThisBuffer`。
FBM 的显示出队和 SDK 引用归还则由上述同一图槽的指针对齐。两条归还路径的
`valid=0` 都已记录，首图状态由该参数所在的调用和此前出队链共同确定。

离线复算 `python3 -B .qa/avc-high10-vld/review-first-lifecycle.py .qa/avc-high10-vld/hil-31-idr-vld`
退出 0，核对原回包 29 份成员，两路分别 **425／1,416** 条探针记录，丢样均为 0。
输出见 `.qa/avc-high10-vld/first-lifecycle-check.log`。

#### High 10 首 IDR 的下一 AU 边界复测

隔离包 `0.1.0-16~avc-high10-vld4` 和 `0.1.0-16~avc-high10-vld5` 在固定首 AU 输入上
注入同源下一 AU（以及再下一 AU 的 AUD），
验证原装 OMX 的帧收尾是否能在 VA 提交形态中复现。三次变体都在双锁下运行，FFmpeg 均退出 251。

| 变体 | SBM 提交 | 引擎返回 | 首图完成 | 帧读回 |
| --- | --- | --- | --- | --- |
| 同一缓冲追加完整下一 AU | 741,349 B 一次 | `0` ×1、`2` ×1、`5` ×62 | 无 | 0 帧 |
| 两次 SBM 提交下一 AU | 402,078 B + 339,271 B | `0` ×1、`2` ×1、`5` ×62 | 无 | 0 帧 |
| 下一 AU 加再下一 AU 的 AUD | 402,078 B + 339,277 B | `0` ×1、`2` ×1、`5` ×62 | 无 | 0 帧 |

三种提交的首个 `vaEndPicture` 均返回 `VA_STATUS_ERROR_DECODING_ERROR (23)`，PRIME2 导出
0 次。证据见
`.qa/avc-high10-vld/hil-31-boundary-r{5,6,7}/` 的 `va.log`、`va-process.json` 和 `va.trace.*`；
命令为 `flock -x /tmp/opencode/remote-192.168.2.163 python3 -B .qa/avc-high10-vld/run.py --locked --boundary <dir>`。
板端 `/tmp` tmpfs 当时已满，运行改用板端暂存目录作为 `TMPDIR`，未清理系统文件。

交错提交与取包对照进一步收窄了差异。诊断包先提交并解码当前 AU 到 `rc=0`（第 4 次调用），
随后提交 339,277 B 的下一 AU 并继续解码；第二阶段首调仍返回 `2`，`vaEndPicture` 23。
同批启用私有 H.264 探针后，AU1 发布 22/8/402,048 B，AU2 发布 7/339,265/5 B；IDR 返回
250 后 `rc=0`、宏块 217；AU2 的 P 片返回 `255`。随后同一 IDR 图以 `valid=0` 归还，
引擎返回 `2`，无 `picture_finish`。原装 OMX 在同样的 P 片 `255` 之后记录
`picture_finish` 和 `fbm_share`，引擎返回 `1`。

同一双锁批 `hil-31-error-path` 复用交错提交的 `vld6` 和原装 OMX。AU2 的首片在两路均以
`FramePic.bValidFlag=1` 返回 `0xff`。当前 IDR 的图槽 `+0x10d` 从 `0` 变为 `1`，
解码状态 `ctx+0xe460` 从 `1` 变为 `2`，`ctx+0xe4c0` 在 NAL 返回时均为 `7`。
`H264DecoderDecodeSbmFrame` 随后在 `0x10908` 将 `ctx+0xe4c0` 置为 `4`，
在 `0x10a50` 读取 `VConfig.bDispErrorFrame`（配置偏移 `0x44`，decoder 偏移 `0xac`）。

| 首图的 `0xff` 后路径 | 交错提交 VA | 原装 OMX |
| --- | --- | --- |
| `bDispErrorFrame` | `0` | `1` |
| 后续调用 | `0x10eac` 调 `H264ProcessErrorFrame`，从 `0xfe1c` 排空 | `0x10ed4` 配置显示，随后 `fbm_share` |
| 同一 IDR 的结果 | `0xf1f4` 以 `valid=0` 归还，引擎 `2` | `picture_finish`，引擎 `1` |

VA 的错误处理入口还实测 `dec+0x160=0`（`VideoStreamInfo.bIs3DStream`）和 `ctx+0x18=1`。
`H264CheckNewFrame` 从当前图槽恢复 SBM 归一化的参考标志到 `ctx+0x18`，
`H264ProcessErrorFrame` 在 `0xfdc4` 据此进入参考图的排空路径。

`compare-idr-vld.py --error-path --locked hil-31-error-path` 在控制机锁内执行，
采集及 `review-error-path.py` 均退出 0，VA／OMX 分别 439／1,410 条，丢样均为 0。
FFmpeg 退出 251、0 帧，OMX 自然 EOS／NULL、交付 59 帧。原始回包及对账文件位于
`.qa/avc-high10-vld/hil-31-error-path/`。

隔离包 `0.1.0-16~avc-high10-vld8` 用同片和交错提交复验 `bDispErrorFrame=1`。
同一 IDR 出现 `picture_finish` 和 `fbm_share`，引擎返回 `1`，宏块寄存器读数仍为
217／32,400。该图的 `VideoPicture.bFrameErrorFlag=0`、`bTopFieldError=1`、
`bBottomFieldError=1`。驱动返回 `VA_STATUS_ERROR_DECODING_ERROR (23)`，PRIME2 导出及
FFmpeg 出图均为 0。

SDK 返回 `1` 后，在释放绑定前对同一 DMA-BUF 做诊断只读采样。绑定和读回的设备号及 inode
一致，CPU 读同步开始、结束和解除映射均成功。实际布局为 pitch 3840、存储 2176 行、
UV 偏移 8,355,840 B、裁剪 3840×2160。读取 12,441,600 个可见 Y/U/V 样本，分别与软件
`>>2` 匹配 **0／8,294,400、0／2,073,600、0／2,073,600**。
现有回包的离线统计显示，Y 的 41,471 个非零样本限于左上角 `3456×12`，U、V 各有
6,912 个非零样本，限于各自的 `1728×4`。三个范围均落在图像首个宏块行的前 216 列。

`make deb`、双锁采集和 `review-error-path.py --display` 均退出 0，FFmpeg 退出 251。
探针 372 条、零丢样，VE0／VE2 IRQ `+1/+0`。两批使用同一 boot、SDK 和 SDDM PID。
板端临时目录已清退。复验命令为
`flock -x /tmp/opencode/remote-192.168.2.163 python3 -B .qa/avc-high10-vld/run.py --locked --error-display hil-31-error-display`。
原始证据见 `.qa/avc-high10-vld/hil-31-error-display/` 的 `observe.jsonl`、`va.log`、
`va.trace.*` 和 `error-display-comparison.json`。

#### High 10 首 IDR 的 SPS 和片头 QP

同一双锁批复用 `vld1`、两份原片和匹配 SDK。在配置 VLD 后、触发 VE 前，读取活动 SPS 的
`profile_idc`、SDK 算出的 `SliceQPY` 和 AVC 寄存器 `SPS`（`0x200`）、`SHS_QP`（`0x21c`）。

| 首 IDR | High 10 VA | High 10 OMX | High 8 OMX |
| --- | --- | --- | --- |
| 原片 SPS 位深减 8（Y／C） | 2／2 | 2／2 | 0／0 |
| SDK `profile_idc`／`SliceQPY` | 110／−7 | 110／−7 | 100／0 |
| `SPS` | `0x000def86` | `0x000def86` | `0x000def86` |
| `SHS_QP` | `0x01000039` | `0x01000039` | `0x01000000` |
| VLD 位偏移推进 | 5,496 bit | 5,496 bit | 3,352,032 bit |
| IRQ 后宏块读数／门槛 | 217／32,400 | 217／32,400 | 32,400／32,400 |

匹配 `libawh264.so`（SHA-256 `c977fe93…`）读出两个 SPS 位深值后，后续调用覆盖了返回值
（`H264DecodeSps` 的 `0xade4/0xadf0`）。`SPS` 写入只使用宏块尺寸、三个标志和固定的
`chroma_format_idc=1`。SDK 将 `26 + pic_init_qp_minus26 + slice_qp_delta` 保存为 `SliceQPY`，
写入 `SHS_QP` 的是该值的低六位。两份片源的 PPS 初始 QP 偏移为 0，首片 delta 分别是
−33 和 −26。三路采集和离线复核均退出 0，VA 的 FFmpeg 退出 251、交付 0 帧。板端已清退。
原始记录见 `.qa/avc-high10-vld/hil-31-idr-sps-qp/idr-vld-comparison.json` 和同目录 `board.log`。

两份首片 QP 对照片使用等长 PPS，保持 `mdat`、全部 VCL 字节和 60 包 PTS/DTS 相同。
两组都在 AU2 恢复原 PPS。基准组把 `pic_init_qs_minus26` 设为 +7 来补齐 PPS 长度，
该字段用于本流未使用的 SP/SI 片。对照组把 `pic_init_qp_minus26` 设为 +7，首图
`SliceQPY` 从 −7 变为 0。两份码流均严格软解 60 帧，基准组 60 帧像素与原片一致。

| 原装 OMX 首 IDR | `SliceQPY=−7` | `SliceQPY=0` |
| --- | --- | --- |
| VLD 环内起点／长度 | 6,422／3,216,314 bit | 6,422／3,216,314 bit |
| `SHS_QP` | `0x01000039` | `0x01000000` |
| VLD 位偏移推进 | 5,496 bit | 10,904 bit |
| IRQ 后宏块读数／门槛 | 217／32,400 | 505／32,400 |
| IRQ 后 `STATUS` 低三位 | `0x1` | `0x3` |
| `ERROR_CASE` 起解前 → IRQ 后 | `0x40 → 0x40` | `0x40 → 0x42` |

首图停点随 QP 改变。两组均在后继 P 片返回 `0xff` 后才记录首图 `picture_finish`，
各交付 59/60 帧、59 个输出 PTS 均与原装全片基线一致，进程自然 EOS 并退出 0。
首个单 AU 尝试在两组均出现 NAL 返回 250、VE0 无新增 IRQ，采集退出 1。上述连续输入复测
与离线对账均退出 0，VE0／VE2 每组 `+60/+0`，板端已清退。复测命令为
`flock -x /tmp/opencode/remote-192.168.2.163 python3 -B .qa/avc-high10-vld/compare-idr-vld.py --qp0-control --locked hil-31-qp0-aligned`。
见 `.qa/avc-high10-vld/hil-31-qp0-aligned/qp0-comparison.json`、同目录 `board.log` 和
`.qa/avc-high10-vld/qp0-aligned-local.log`。A733 手册 V1.00 §14.2 的 AVC 项列出
Baseline/Main/High L5.1，最高速率行标注 8-bit。High 10 支持的 SDK 及 VE 位深、
负 QP 和错误位合同待厂商确认。

#### High 10 单 IDR 的 CABAC 与 CAVLC

用上述 UHD30 原片首 IDR 严格软解得到同一张 `yuv420p10le` 原图（SHA-256 `bb3725e5…`）。
编码时只切换 x264 的 `cabac`。两份输入均为 3840×2160、4:2:0 10-bit、单片单 IDR、PTS 0，
`SliceQPY=0`。两份 SPS/PPS 的语义仅熵编码位不同，各自的 VCL 均与实际提交字节的 SHA-256
匹配。两份片分别严格软解至自然 EOF，逐分量 `>>2` 后各得到 12,441,600 字节的可见 NV12 参考。

163 板同一双锁批使用原版 `/usr/bin/ffmpeg` 和 `0.1.0-16~avc-high10-vld9` 隔离包。两路
经 `VAProfileH264High10 / VAEntrypointVLD` 各提交一图，SDK 调用均为 `eos=0`。VA 的
`pic_init_qp_minus26=-14` 包含 12 的位深偏置，片头的实际值为 −26。两路 SDK 起解前均读到
`SliceQPY=0`、`SHS_QP=0x01000000`。

| 单 IDR | IRQ 后宏块读数／门槛 | `STATUS & 7`，`ERROR_CASE` 起解前→IRQ 后 | `vaEndPicture`／FFmpeg 退出码 | VA 交付／PRIME2 | 与本片软件参考相同的可见样本 |
| --- | --- | --- | --- | --- | --- |
| CABAC | 32,400／32,400 | `0x1`，`0x40→0x40` | 0／0 | 1 帧／1 次 | 交付帧 4,019,819／12,441,600 |
| CAVLC | 27,033／32,400 | `0x3`，`0x40→0x42` | 23／251 | 0 帧／0 次 | reset 后同一 DMA-BUF 的诊断读回 3,440,434／12,441,600 |

CABAC 的 SDK 返回 `KEYFRAME_DECODED`，顶、底场错误位均为 0。正常 VA 导出的 Y/U/V
分别匹配 4,010,841／2,155／6,823 个样本，三个平面的最大绝对差为 18／10／8。
CAVLC 的 Y/U/V 诊断匹配数为 3,432,012／1,780／6,642，取样点位于原有 reset 返回后、
释放绑定对象前。每路 VE0／VE2 IRQ 均为 `+1/+0`，结束时设备引用为 0，板端暂存已清退。
这两张重编码单图均未通过像素验收。

`.qa/avc-high10-entropy/media.json` 记录源图、VCL 和参考 SHA。`hil-31-entropy/` 保存该批
FFmpeg 日志、VA trace、逐事件宏块读数和原始像素。原采集脚本因 libva 仅在置位时单列
`entropy_coding_mode_flag` 而退出 1。CAVLC 的实际 `pic_fields=0x512`，CABAC 为 `0x513`，
离线按 bit 0 核对。对该回包运行 `python3 -B .qa/avc-high10-entropy/run.py --replay hil-31-entropy`
及 `python3 -B .qa/avc-high10-entropy/review.py hil-31-entropy` 均退出 0，汇总见回包目录中的
`entropy-comparison.json`。

#### High 10 原首 IDR 与 CABAC 单 IDR 的位深和寄存器对照

163 双锁内用同一 `vld9` 主包、同一 SDK 和板上原版 FFmpeg 运行两份 High 10
CABAC 单 AU。原片首包重封装前后逐字节一致，IDR VCL 为 402,045 B。对照是从同一首帧
重编码的 CABAC 单 IDR，VCL 为 629,692 B。两路均只提交 token 1，SDK 调用 `eos=0`。

在匹配 `libawh264.so` 的 `0xade8` 和 `0xadf4` 采 `H264DecodeSps` 两次 UE 读取的
返回值，按同一线程与解码器对象对齐到 `H264EnableIntr` 返回后、VE 触发前的只读快照。
两路实际读取的 Y／C 位深减 8 均为 **2／2**。匹配 ELF 中这两个返回值在准备后续
读取参数时被覆盖。`0x7334` 写入的 `SPS` 由图尺寸、扫描标志和固定的
`chroma_format_idc=1` 组装。

| 实测项 | 原片首 IDR | 重编码 CABAC 单 IDR |
| --- | ---: | ---: |
| `SPS` (`0x200`) | `0x000def86` | `0x000def86` |
| `PPS` (`0x204`) | `0x00008019` | `0x00008011` |
| `SHS` (`0x208`) | `0x00001220` | `0x00001220` |
| `SHS2` (`0x20c`) | `0x00000000` | `0x00000100` |
| `SHS_QP` (`0x21c`) | `0x01000039` | `0x01000000` |
| `CTRL` (`0x220`) | `0x00000407` | `0x00000407` |
| VLD 读数推进 | 5,496 bit | 5,037,264 bit |
| IRQ 后宏块读数 | **217／32,400** | **32,400／32,400** |
| `vaEndPicture`／交付 | `23`／0 帧 | `0`／1 帧 |

`PPS[15]` 的 CABAC 位同为 `1`。`PPS[3:2]` 对应 `weighted_bipred_idc`，原片为
**2**，对照为 **0**。`SHS2[9:8]` 对应 `disable_deblocking_filter_idc`，分别为
**0／1**。两路 `SliceQPY` 为 **−7／0**，对应实测 `SHS_QP` 的低六位。既有同 VCL
的 QP=0 对照在 `SHS_QP=0x01000000` 时为 505 个宏块。`weighted_bipred_idc`
的同 VCL 对照见下节。

首轮因 sudo 预检退出 75，IRQ 保持 `23280/0`，板端暂存已清退。复用既有鉴权入口后
采集和复算均退出 0，核对了 26 个回包成员、四条无丢失位深读取事件和实载库 SHA。
两路 VE0／VE2 IRQ 各 `+1/+0`，尾 IRQ `23282/0`，探针及暂存已清退。
此次 CABAC 出图与上一批 CABAC 的 NV12 字节相同，可见像素参考差异见上一节。
原始快照和 `register-comparison.log` 位于
`.qa/avc-high10-entropy/bit-depth/hil-31-bit-depth-r2/`。

#### High 10 首 IDR 的 weighted_bipred_idc 对照

在原片首 AU 的 `avcC` PPS 只改文件偏移 591 的一位，`68 ef bc b0` 变为
`68 ef 3c b0`。两份 MP4 首包一致，VCL 均为 402,045 B、同一 SHA，
`SliceQPY=−7`，去块 `idc` 和两个偏移均为 0。两份严格软解自然 EOF，各得
一张逐字节相同的 3840×2160 10-bit 图。取 `>>2` 并交错 UV 得到同一份
12,441,600 B 可见 NV12 参考。

163 双锁内用同一 `vld9` 主包和板上原版 `/usr/bin/ffmpeg` 运行两臂。触发前
PPS 只差 `0x8`，其余已采的 `SPS`、`SHS`、`SHS2`、`SHS_QP` 和 `CTRL` 相同。

| 实测项 | 原 PPS | PPS 改一位 |
| --- | ---: | ---: |
| `weighted_bipred_idc`／`PPS` | 2／`0x00008019` | 0／`0x00008011` |
| `SHS2`／`SHS_QP` | `0x00000000`／`0x01000039` | `0x00000000`／`0x01000039` |
| VLD 读数推进 | 5,496 bit | 5,496 bit |
| IRQ 后宏块读数 | 217／32,400 | 217／32,400 |
| IRQ 后 `STATUS & 7`／`ERROR_CASE` | `0x1`／`0x40` | `0x1`／`0x40` |
| `vaEndPicture`／FFmpeg 退出码 | 23／251 | 23／251 |
| 正常交付／PRIME2 导出 | 0 帧／0 次 | 0 帧／0 次 |

两臂正常交付均为 0 帧，可见像素比对无输出样本。采集和独立复算均退出 0，
核对 24 个回包成员、实际提交 VCL 的 SHA 和实载库。两臂 VE0／VE2 IRQ 均为
`+1/+0`，尾 IRQ `23284/0`，设备引用为零，板端暂存已清退。输入对照见
`.qa/avc-high10-entropy/weighted-bipred/media.json`，原始回包和 `pps-comparison.log` 位于
`.qa/avc-high10-entropy/weighted-bipred/hil-31-weighted-bipred/`。

#### High 10 首 IDR 的片头去块对照

原片首 IDR 的 NAL bit 43–45 为 `111`，表示 `disable_deblocking_filter_idc=0`
及两个值为 0 的偏移。派生片改为 `010`，表示 `disable_deblocking_filter_idc=1`。
MP4 仅文件偏移 1619 的字节 `0x7f` 变为 `0x6b`。两臂片头均为 46 bit，CABAC
对齐后从第 48 bit 起的 **402,039 B** 逐字节相同。QP 为 −7，SPS/PPS 和时序
逐项一致。两份输入各严格软解至自然 EOF，得到一帧 3840×2160 `yuv420p10le`。
分别按 `>>2` 生成各自的 12,441,600 B 可见 NV12 参考，参考 SHA 不同。

163 双锁内用同一 `vld9` 主包和板上原版 FFmpeg 在同一批运行。实际提交的 CABAC
负载逐字节相同，触发前 `SHS2` 只差 `0x100`，其余已采的 `SPS`、`PPS`、`SHS`、
`SHS_QP` 和 `CTRL` 相同。

| 实测项 | 去块开启 | 去块关闭 |
| --- | ---: | ---: |
| `disable_deblocking_filter_idc`／`SHS2` | 0／`0x00000000` | 1／`0x00000100` |
| `PPS`／`SHS_QP` | `0x00008019`／`0x01000039` | `0x00008019`／`0x01000039` |
| VLD 读数推进 | 5,496 bit | 5,496 bit |
| IRQ 后宏块读数 | 217／32,400 | 217／32,400 |
| IRQ 后 `STATUS & 7`／`ERROR_CASE` | `0x1`／`0x40` | `0x1`／`0x40` |
| `vaEndPicture`／FFmpeg 退出码 | 23／251 | 23／251 |
| 正常交付／PRIME2 导出 | 0 帧／0 次 | 0 帧／0 次 |

两臂均交付 0 帧，可见像素比对无输出样本。采集和独立复算退出 0，核对了
24 个回包成员、实际提交的 CABAC 负载、寄存器读数及实载库。两臂 VE0／VE2 IRQ
各 `+1/+0`，尾 IRQ `23286/0`，设备引用为零，VE 运行时挂起，暂存已清退。
输入和参考证据见 `.qa/avc-high10-entropy/deblocking/media.json` 和 `commands.log`。
原始回包和 `deblock-comparison.log` 位于 `.qa/avc-high10-entropy/deblocking/hil-31-deblocking/`。

#### High 10 CABAC 单 IDR 的负 QP 对照

以宏块读数跑满的 `cabac.mp4` 为基准，用同一张 `source-first-idr.yuv`
和原 x264 参数复刻 `-qp 12`，得到逐字节相同的 MP4。只把 `-qp 12` 改为
`-qp 5` 后，PPS 的 `pic_init_qp_minus26` 从 −26 变为 −33，切片
`slice_qp_delta` 均为 0，对应 `SliceQPY` **0／−7**。两份均为 3840×2160
High 10 CABAC 单 I IDR，去块关闭。分别严格软解至自然 EOF，各得一帧，再按
`>>2` 得到各自的 12,441,600 B 可见 NV12 参考。

163 双锁内用同一 `vld9` 包和板上原版 FFmpeg 在同批运行。实际提交的 VCL 各自
与输入 SHA 匹配。触发前 `SPS`、`PPS`、`SHS`、`SHS2`、`CTRL` 回读相同，
`SHS_QP` 的低六位分别为 `0x00` 和 `0x39`。

| 实测项 | `SliceQPY=0` | `SliceQPY=−7` |
| --- | ---: | ---: |
| `SHS_QP` | `0x01000000` | `0x01000039` |
| 提交 VCL | 629,692 B | 825,208 B |
| VLD 读数推进 | 5,037,264 bit | 8,704 bit |
| IRQ 后宏块读数 | 32,400／32,400 | 259／32,400 |
| IRQ 后 `STATUS & 7`／`ERROR_CASE` | `0x1`／`0x40` | `0x1`／`0x40` |
| 实际触发的 SDK 返回 | `KEYFRAME_DECODED (3)` | `NO_BITSTREAM (5)` |
| `vaEndPicture`／FFmpeg 退出码 | 0／0 | 23／251 |
| 正常交付／PRIME2 导出 | 1 帧／1 次 | 0 帧／0 次 |

QP 0 的交付帧与本片的软件参考逐平面对照。Y、U、V 精确匹配数分别为
4,010,841／8,294,400、2,155／2,073,600、6,823／2,073,600，最大绝对差为
18／10／8。负 QP 臂的可见像素比对无交付样本。本次只改编码 QP，两份编码后
的 VCL 随之变化。

采集和独立复算均退出 0，核对了 25 个回包成员、实际加载和各自提交的 VCL SHA。
两臂 VE0／VE2 IRQ 各 `+1/+0`，尾 IRQ `23288/0`，设备引用为零，VE 运行时挂起，
暂存已清退。编码和软件参考证据见 `.qa/avc-high10-entropy/qp/media-validation.log`，
原始回包和 `qp-comparison.log` 位于 `.qa/avc-high10-entropy/qp/hil-31-qp/`。

#### High 10 CABAC 单 IDR 的 QP 负一对照

以同一原图和同一 CABAC 编码设置复用 `cabac.mp4`，只把 x264 QP 12 改为 11。
新片的 `pic_init_qp_minus26=−27`、`slice_qp_delta=0`，对应 `SliceQPY=−1`。
严格软解自然 EOF、交付一帧，并按 `>>2` 生成自己的 NV12 参考。QP 0 使用原样片
和已验的严格软解参考。两份 VCL 分别为 629,692／659,092 B，实际提交各自与输入
SHA 一致。

163 双锁内用同一 `vld9` 包和板上原版 FFmpeg 在同批运行。触发前 `SPS`、`PPS`、
`SHS`、`SHS2`、`CTRL` 实测相同，`SHS_QP` 随 QP 改变。

| 实测项 | `SliceQPY=0` | `SliceQPY=−1` |
| --- | ---: | ---: |
| `SHS_QP` | `0x01000000` | `0x0100003f` |
| VLD 读数推进 | 5,037,264 bit | 3,744 bit |
| IRQ 后宏块读数 | 32,400／32,400 | 49／32,400 |
| IRQ 后 `STATUS & 7`／`ERROR_CASE` | `0x1`／`0x40` | `0x1`／`0x40` |
| `vaEndPicture`／FFmpeg 退出码 | 0／0 | 23／251 |
| 正常交付／PRIME2 导出 | 1 帧／1 次 | 0 帧／0 次 |

QP 0 的正常交付帧与本片参考精确匹配 4,019,819／12,441,600 个可见样本，
Y/U/V 最大绝对差为 18／10／8。QP −1 臂的可见像素比对无交付样本。同一编码
设置下，在 `SliceQPY=−1` 即复现首 IDR 提前停止。

实板采集和独立复算均退出 0，核对 25 个回包成员、各自提交的 VCL SHA 和实载
运行库。两臂 VE0／VE2 IRQ 各 `+1/+0`，尾 IRQ `23290/0`，设备引用为零，
两路 VE 运行时挂起，暂存已清退。新样片和严格软解记录见
`.qa/avc-high10-entropy/qp-minus1/media-validation.log`，原始回包及复算位于
`.qa/avc-high10-entropy/qp-minus1/hil-31-qp-minus1/`。

#### High 10 固定 VCL 的 PPS QP 对照

以该 QP −1 单 IDR 为基准，仅把 avcC PPS 的 `pic_init_qp_minus26` 从 −27 改为
−26。整个 MP4 只在文件偏移 660243 处由 `0xbf` 变为 `0xaf`，完整首包及
659,092 B 的 VCL 均逐字节一致。`slice_qp_delta` 为 0，有效 `SliceQPY` 为
−1／0。变体严格软解至自然 EOF 得一帧，并按 `>>2` 生成自己的可见 NV12 参考。

163 双锁内使用同一 `vld9` 包和板上原版 FFmpeg。两臂实际提交的 VCL 完全一致，
VLD 配置长度均为 5,272,708 bit。触发前 `SPS`、`PPS`、`SHS`、`SHS2` 和
`CTRL` 回读相同，`SHS_QP` 按 PPS 指定的片头 QP 变化。

| 实测项 | 原 PPS `SliceQPY=−1` | 改 PPS `SliceQPY=0` |
| --- | ---: | ---: |
| `SHS_QP` | `0x0100003f` | `0x01000000` |
| VLD 读数推进 | 3,744 bit | 5,272,464 bit |
| IRQ 后宏块读数 | 49／32,400 | 32,400／32,400 |
| IRQ 后 `STATUS & 7`／`ERROR_CASE` | `0x1`／`0x40` | `0x1`／`0x40` |
| `vaEndPicture`／FFmpeg 退出码 | 23／251 | 0／0 |
| 正常交付／PRIME2 导出 | 0 帧／0 次 | 1 帧／1 次 |

改 PPS 的正常交付帧与本片软件参考精确匹配 **1,341,192／12,441,600** 个
可见样本。Y/U/V 的匹配数分别为 4,181／651,885／685,126，最大绝对差为
20／8／5。

采集与独立复算均退出 0，核对 25 个回包成员及实载库。两臂 VE0／VE2 IRQ 均为
`+1/+0`，尾 IRQ `23292/0`，设备引用为零，VE 运行时挂起，暂存已清退。样片与
参考见 `.qa/avc-high10-entropy/qp-pps/evidence.txt`，原始回包及
`pps-qp-comparison.log` 位于 `.qa/avc-high10-entropy/qp-pps/hil-31-qp-pps/`。

#### High 10 的 QP 位域和 SDK 位深入口

对两臂实载同 SHA 的 AArch64 `libawh264.so` 运行
`objdump -d --disassemble=H264ConfigureSliceRegister`。`H264DecodeSliceHeader`
在 `0xd8d8` 计算 PPS 初始 QP 加切片增量，`0xd8fc` 保存结果。
`H264ConfigureSliceRegister` 在 `0x7538` 取结果的低六位，`0x75b8` 写
`SHS_QP`（`0x21c`）。该路径的写值为 `SliceQPY & 0x3f`，与同 VCL
实测的 `−1 → 0x3f`、`0 → 0x00` 相符。VE 如何解释这六位仍待确认。

匹配 SDK 头和 `H264DecoderInit` 的拷贝长度均为 `VConfig` 224 B、
`VideoStreamInfo` 72 B，两者没有 AVC 位深或 QP 偏置字段。
`bConvertVp910bitTo8bit` 属于 VP9。`CreateH264Decoder` 留空
`DecoderSetSpecialData` 所需的回调，`SetDecodePerformCmd` 的 AVC 实现
只控制丢帧统计。当前 SDK 未查到可传入 AVC 10-bit QP 偏置的配置。

H.264 的 10-bit `QpBdOffsetY` 为 12，这两臂的 `QP′Y` 初始值为 11 和 12。
两臂的 CABAC 上下文初始化均使用 `Clip3(0, 51, SliceQPY) = 0`。
这些公式规定码流的解码语义。A733 的寄存器编码仍需对应的 VE 资料。
[ITU-T H.264 §7.4.2.1.1、§7.4.4、§9.3.1.1](https://www.itu.int/rec/T-REC-H.264-202408-S/en)

上游 Cedrus 的 H.264 补丁也把 `SliceQPY & 0x3f` 写入 `0x21c`。
Linux 6.6 的 `cedrus_try_ctrl` 对 AVC SPS 只接受 8-bit。
[Cedrus H.264 补丁](https://lore.kernel.org/linux-media/20190524092031.619-5-paul.kocialkowski@bootlin.com/)

Tina 2.0 本地 SDK 的 `aarch64-none-linux-gnu` 构建与实载 AVC 插件同 SHA。
另一 `gcc-v1320` 构建（SHA-256 `25bc4c75…`）在 `0xf720` 和 `0xf730`
读取两项 SPS 位深后覆盖返回值，在 `0x9834` 把 `SliceQPY` 的低六位装入
`SHS_QP`。其 `0xf838` 和 `0xf854` 保存的是 POC 的参考图偏移。

原装 OMX 回包记录的 `libOmxVdec.so` SHA-256（`6a9e17fd…`）与本地 ELF
匹配。`DecoderSupportedAVCProfileLevels` 表列 Baseline、Main、High，
均为 Level 5.1，与 Tina OMX 查询源码和 A733 手册 §14.2 的 profile 相同。

未改 QP −1 样片的复测等待 A733 的寄存器定义或可核验的 arm64 SDK 初始化配置。

#### 原装 OMX 的 CABAC 单 IDR 交付

163 板原装 `omxh264dec` 读取上述 `cabac.mp4`（SHA-256 `06031dc9…`），收到一个 PTS 0、
630,281 B 的 AU。输入端的 `EmptyThisBuffer` 与 `EmptyBufferDone` 配对，SDK 提交返回 0。
初次输出端口配置为 176×144。客户端收到 drain 完成后才观察到输出端口重配置通知。
本轮 998 次 `FbmRequestBuffer` 均返回空，VE0 IRQ 增量为 0，输出端有数据的
`FillBufferDone` 和 sink 帧数均为 0。客户端报告 `No valid frames decoded before end of stream`。

第二轮只将输入端收到的自然 EOS 延后 750 ms。在等待窗口内，SDK 已发布 629,695 B 的
IDR 描述符，345 次 `VideoEngineDecode(eos=0)` 均返回 `NO_BITSTREAM`。放行 EOS 后，
1,000 次 `FbmRequestBuffer` 均返回空，仍交付 0/1 帧。两轮均回到 NULL，客户端退出 75，
VE0／VE2 已挂起，板端暂存已清退。独立单帧工况没有 OMX 可见像素可供逐平面对照。
原始记录在 `.qa/avc-high10-entropy/omx-31/`、`omx-31-eos750/`。

为取得可对照的首图，从同一 MP4 解封装出 630,281 B 的完整 AU，以 30 fps 时间戳连续供给
同一原装 OMX 组件 16 次。解码器入口逐包核实了相同的 AU SHA（`75040c24…`）和唯一
IDR VCL SHA（`dd079e2e…`）。16 个正长度输出均到达 sink，16 个 PTS 与输入配对，自然 EOS，
客户端退出 0，VE0／VE2 IRQ `+16/+0`。像素比较取首张 PTS 0。其线性 YV12 的分配尺寸为
3840×2176，Y/V/U pitch 为 3840/1920/1920，从 `(0,0)` 取 3840×2160 可见区域，
按 Y 与交错 UV 排列后同上一轮 VA 首图逐字节一致。

| 平面 | OMX 与 VA 相同样本数／总数 | OMX 与本片软解 `>>2` 相同样本数 | OMX 减软件的范围 |
| --- | ---: | ---: | ---: |
| Y | 8,294,400／8,294,400 | 4,010,841 | −3 至 +18 |
| U | 2,073,600／2,073,600 | 2,155 | 0 至 +10 |
| V | 2,073,600／2,073,600 | 6,823 | 0 至 +8 |

原装 OMX 与 VA 都复现了该 CABAC 首图相对软件参考的偏差。三方逐平面复核和 `cmp`
均退出 0。逐平面结果见 `.qa/avc-high10-entropy/omx-31-repeat16/comparison.json`。

#### 原装 OMX 的 CAVLC 单 IDR 交付

163 板原装 `omxh264dec` 读取 `cavlc.mp4`（SHA-256 `ee8c4891…`）。独立提交时，SDK 接受
了唯一的 IDR，998 次 FBM 取面均返回空。VE0 IRQ 增量为 0，交付 0/1 帧，客户端报
`No valid frames decoded before end of stream` 并退出 75。这一轮没有硬件宏块读数。

连续供给同一 IDR 16 次时，解码器入口的 16 份 VCL 均与 VA 实际提交的 754,106 B
原片字节匹配（SHA-256 `212fb498…`）。VE0／VE2 IRQ 增量为 `+16/+0`，16 次宏块读数
均为 27,033／32,400。OMX 实际交付前 15 帧，自然 EOS，客户端退出 0。缺少的最后一帧
PTS 为 0.5 s，SDK 在 EOS 阶段将该图以 `valid=0` 归还。

PTS 0 首图在 `SliceQPY=0` 时，OMX 与 VA 的 VLD 位偏移均推进 5,157,024 bit，
IRQ 后 `STATUS & 7` 均为 `0x3`，`ERROR_CASE` 均从 `0x40` 变为 `0x42`。OMX 在后继
IDR 的 NAL 处理返回 `0xff` 后完成首图，SDK 的帧／顶场／底场错误位分别为 0／1／1。
下游 GStreamer buffer 的 `CORRUPTED` 位为 0。VA 的首个 `vaEndPicture` 返回 23，
正常交付 0 帧。

| PTS 0 可见区域 | 样本数 | OMX 与软件 `>>2` 相同 | OMX 与 VA 失败后诊断读回相同 |
| --- | ---: | ---: | ---: |
| Y | 8,294,400 | 3,432,012 | 6,904,832 |
| U | 2,073,600 | 1,780 | 1,722,368 |
| V | 2,073,600 | 6,642 | 1,722,368 |

OMX 输出为线性 YV12，从 3840×2176 对象读取左上角可见 3840×2160，按 Y 和交错 UV
排列后与各参考逐样本比较。VA 诊断数据在 decoder reset 后从首图绑定的 DMA-BUF 只读取得。
两者相异的 2,092,032 个样本均为 OMX 255、VA 诊断 0。实板记录见
`.qa/avc-high10-entropy/omx-31-cavlc/` 与 `omx-31-cavlc-repeat16/`。离线复核命令为
`python3 -B .qa/avc-high10-entropy/review-omx.py --case cavlc omx-31-cavlc omx-31-cavlc-repeat16`。

H.263 普通 VA 参数缺少会改变像素的 UMV 位。

MPEG‑2 Main 1080p30 用同一原片补采首个 I 图的 SBM 事件。原装 `omxmpeg2videodec`
和原版 `/usr/bin/ffmpeg` 的 `VAProfileMPEG2Main / VLD` 都实际选择了 `GetSbmInterface(0)`，
并使用同 SHA 的 MPEG‑2 插件和 SBM。VA 使用 `0.1.0-16~mpeg2-sbm1` 的首 I 隔离诊断。

| 首图事件 | 原装 OMX | FFmpeg VA-API |
| --- | --- | --- |
| SBM | 首两个提交成功，分别为 228,735 B 和 606,529 B | 提交首 I 重建的 228,863 B（68 个 slice），返回 0 |
| `Mpeg2JudgeNextStartCode` | 返回 0，起始码指针指向第 2 包偏移 0 的序列头 `00 00 01 b3` | 返回 5（`NO_BITSTREAM`） |
| `VideoEngineDecode(eos=0)` | 返回 3（`KEYFRAME_DECODED`），随后同一 FBM 图被显示侧取到 | 返回 `OK → NO_BITSTREAM`，首个 `vaEndPicture` 返回 `DECODING_ERROR` |
| 交付 | 180/180 帧 YV12、可见 1920×1080、PTS 一致、自然 EOS，退出 0 | 0 帧，同一 FBM 图在清退时以 `valid=0` 归还，FFmpeg 退出 251 |

本轮 OMX 首图完成时，第 2 包的序列起始码已经在 stream SBM 中。VA 首个 `vaEndPicture`
执行时 SBM 只有当前 AU，插件在 `eos=0` 分支因找不到后继起始码而返回 `NO_BITSTREAM`。两路 VE0／VE2 IRQ
分别为 `+545/+0` 和 `+2/+0`，探针零丢样，批次采集和离线核验退出 0，板端已经清退。
实测入口为 `flock -x /tmp/opencode/remote-192.168.2.163 python3 -B .qa/mpeg2-main-omx-va-sbm/run.py --locked`。
见 `.qa/mpeg2-main-omx-va-sbm/hil-31/` 的 `first-i.json`、`board.log` 和原始回包。

以首个 `SubmitVideoStreamData` 的入口为 0 ms，按原装 OMX 记录的单调时钟对齐输入、
解码和显示线程。第 2 包（606,529 B）在 1.100 ms 开始提交，2.211 ms 成功返回。
首图的 `Mpeg2JudgeNextStartCode` 在 34.697–36.074 ms 扫描成功，返回指针等于第 2 包
在同一 SBM 中的首地址。按原 MP4 的包序和长度关联，该处是文件偏移 228,779 的序列头
`00 00 01 b3`。探针记录了运行时地址和长度，起始码字节取自原片。此时前 6 包均已提交。
`DecodeVideoStream(eos=0)` 在 43.004 ms 返回 `KEYFRAME_DECODED`，显示线程在
43.249 ms 取到同一张 FBM 图。第 2 包提交成功比首图完成早 40.794 ms。

同一条 OMX 记录还捕获了有 FBM 图时的边界变化。第 8 包是 I 图。第 9 包提交前，
解码器已取得 FBM 图，扫描返回 `next=NULL`，`DecodeVideoStream(eos=0)` 返回
`NO_BITSTREAM`。第 9 包的 75,457 B 成功入队后，同一解码器的下一次扫描命中其偏移 0
的 picture 起始码 `00 00 01 00`，随后在第 10 包提交前返回 `KEYFRAME_DECODED`。
两段原始事件见 `hil-31/omx-observe.jsonl` 第 20–49 行和第 115–131 行。

#### MPEG-2 首 I 图的 AU 长度与末分片标志

已按上述实板记录核对 `libvdecoder.so`、`libsbm.so` 和 `libawmpeg2.so` 的 SHA-256。
在这版 SDK 中，`bIsLastPart` 触发聚合后的数据入队，`nLength` 推进 stream SBM 写指针。
首图在 `eos=0` 下完成还要求扫描到后继起始码。

| 调用位置 | 对首图边界的处理 |
| --- | --- |
| `SubmitVideoStreamData` | 驱动将 68 个完整 slice 组成 228,863 B，一次提交 `first=1,last=1`。SDK 在 `0x8fa0` 将内部描述符的 `last` 清零，在 `0x9088` 检查调用方的 `last`，随后调用 `FlushSbmData` 和 `SbmAddStream`。OMX 的同一次提交实测入口为 `1/1`、内部 flush 为 `1/0`。VA 在 flush 处也记录到 `1/0`。 |
| `SbmStreamAddStream` / `Mpeg2RequestBitstreamData` | SBM 复制 64 B 内部描述符，按 `nLength` 推进写指针。插件在 `0x5908` 读取长度，累加可用字节。 |
| `Mpeg2JudgeNextStartCode` | 从当前游标到 SBM 写指针计算可扫描字节数，处理环形回绕。扫描成功要求识别 picture、sequence header 或 GOP 起始码（`00 00 01` 后接 `00`、`b3` 或 `b8`）。 |
| `Mpeg2DecoderDecode` | 首图取得 FBM 后在 `0x37f8` 调用上述扫描。`0x37fc–0x3804` 在 `eos=0` 且扫描返回 5 时直接返回 `NO_BITSTREAM`。流末的 OMX 实测则在 `eos=1` 时继续完成并归还图像。 |

按原 MP4 的包位置和长度逐包检查，180/180 包各有 68 个 slice，每包最后一个起始码都属于
slice。原装 OMX 首 I 的成功扫描定位到第二包偏移 0，VA 首 I 的扫描返回 5。
同一插件另有 `Mpeg2JudgePictureEnd`，它检查剩余数据最后四字节是否为 sequence end
`00 00 01 b7`。首图上述调用路径未引用它，原片 180 包中也没有 `b7` 起始码。
复核命令 `python3 -B .qa/mpeg2-main-omx-va-sbm/check-au-end.py` 退出 0，地址与实测对账见同目录
`au-end-check.log`。全片 VA 的 PTS、可见像素与吞吐仍受首图完成条件阻断。

#### MPEG-2 原始首 AU 的 CedarC 对照回放

为排除原装 OMX 首包 228,735 B 与 VA 重建首包 228,863 B 的差异，在 163 板上用同版
CedarC 从原 MP4 偏移 44 和 228,779 取出前两个完整视频包。写入 stream SBM 时逐字节
核对，沿用原装 OMX 的 SDK PTS 33,333 和 133,333 µs。两次提交均设置 `first=last=1`，
使用同一个解码器、SBM 和 SDK 自有 FBM，全部解码调用使用 `eos=0`。

| 已提交的输入 | `Mpeg2JudgeNextStartCode` | `DecodeVideoStream` 与首图状态 |
| --- | --- | --- |
| 原始第 1 包（228,735 B） | 取得非空 FBM 图后返回 `5`，`next=NULL` | 首次调用 `OK`，再次调用 `NO_BITSTREAM`，可显示图数 0 |
| 保持同一输入重试 | 再次返回 `5`，`next=NULL` | `NO_BITSTREAM`，FBM 共 2 张、空闲 1 张，可显示图数 0 |
| 再提交真实第 2 包（606,529 B） | 返回 `0`，指针等于第 2 包首地址，包内偏移 0 为 `00 00 01 b3` | 下一次调用返回 `KEYFRAME_DECODED`，可显示图数 1 |

显示侧取到第一阶段已取得的同一 FBM 图，PTS 为首包的 33,333 µs，图像错误标志为 0，
可见 1920×1080，`ReturnPicture` 返回 0。原始首包也复现了单 AU 阻断，真实后继序列头
到达后该图完成。原生回放的采集与离线复核入口见 `.qa/mpeg2-native-au-pair/`。

**原始与 VA 重建首 AU 的像素对照。** 同一 boot、同一版 CedarC，各用一个新解码器实例
回放两组输入。第一组使用 228,735 B 的原始首 AU，第二组使用 228,863 B 的 VA 重建首 AU
（SHA-256 `695126ef5a6263c3d9123e34502ebdd2dbd02e592fc7bf4548a62b0ec27a9e08`）。
两组从首个 slice 到包尾的 228,688 B 完全相同，均提交同一个 606,529 B 的真实第二包。
两组均在 `eos=0` 下取得 SDK PTS 为 33,333 µs 的首图。

对原生 YV12 的 DMA-BUF 做只读同步，按实际平面偏移和行距取出 1920×1080 可见区，
以紧密 I420 顺序逐样本比较。Y 平面 2,073,600 个样本、U 和 V 平面各 518,400 个样本
全部相等，三平面最大绝对差均为 0。两份首图也与原装 OMX 的同源首图逐字节相同，
整帧 SHA-256 均为 `c3ab82c88b4ec1de898892dd850609acd717f433ced71c19a80d6823bea1c2e6`。
板测入口及逐平面比较脚本见 `.qa/mpeg2-native-first-pixels/`。

#### MPEG-2 Main 全片原始与重建码流的 CedarC 回放

完整原始 ES 为 54,471,433 B，由原 MP4 的 180 个视频包按解码顺序串接。完整重建 ES 为
54,495,083 B，来自同片的 VA 提交记录。逐 AU 核对图像类型、`temporal_reference` 和
slice 字节，180/180 个 AU 均对应。原片时基为 1/15360，原装 OMX 在提交给 SDK 时使用
`floor((PTS + 512) × 1,000,000 / 15360)` 微秒。两组使用同一组实测 SDK 时间戳，
按原始 PTS 配对原装 OMX 的可见 I420 参考图像。180 张图中有 58 I、3 P 和 119 B。

两份 ES 的序列头有元数据差异。58 个重建序列头的 `frame_rate_code` 从 5 变为 3
（30→25 fps），`aspect_ratio_information` 从 3 变为 1。重建还改写了 57 个 GOP 头，
并增加 122 个量化矩阵扩展。逐包记录见 `.qa/mpeg2-native-full-pixels/fixture/packets.jsonl`。

163 板同一 boot 下，原始与重建两组各交付并归还 **180/180 帧**。两组在 `eos=0` 时
先交付 178 帧。确认第 180 个 AU 提交成功且输入文件到达物理 EOF 后，`eos=1` 的两次
解码返回 `FRAME_DECODED → NO_BITSTREAM`，交付最后两个显示 PTS（91,136、91,648），
随后 SBM 帧数、字节数和待取图数均为 0。

按原始 PTS 逐帧比较 1920×1080 可见像素，两组分别与同源原装 OMX 参考 **180/180 帧
完全相同**。每组比较了 373,248,000 个 Y 样本和各 93,312,000 个 U、V 样本，三个平面
均为 0 个差异。两组输出顺序都与 OMX 相同，从 PTS 0 到 91,648 共 180 个唯一值。
每路 VE0/VE2 IRQ 增量为 `+541/+0`。逐 PTS 结果与汇总见
`.qa/mpeg2-native-full-pixels/hil-31/{frames-by-pts.jsonl,pixel-comparison.json}`。

#### MPEG-2 Main 的可见像素基准

片源 SHA-256 为 `275eae1bbef47ef2b77b9f92d0b8dadf2f13f02502e36d6b17fc1354b2951d81`。
以 FFmpeg 的 `mpeg2video` 软件解码器启用 `-xerror -err_detect explode -copyts`，自然 EOF
交付 180 帧（58 I、3 P、119 B）。同次解码输出紧密 I420 和 `framehash`，在原始
`1/15360` 时基上核对每个包的 PTS、显示帧 PTS 和输出字节。每张参考图含 2,073,600 个 Y
样本、518,400 个 U 样本和 518,400 个 V 样本。逐 PTS 各平面的 SHA-256 与文件偏移保存在
`.qa/mpeg2-omx-visible/reference/reference.json`。用 `python3 -B .qa/mpeg2-omx-visible/reference/make_reference.py`
可从原片重建基准。完整 I420 参考的 SHA-256 为 `af9637adf6407c18b86b2ed668d1bfb227f37cffc023b8e66d5334c966d75f80`。

163 板原装 `omxmpeg2videodec` 交付 180/180 帧，零丢帧，自然 EOS。逐帧读取的
`GstVideoMeta` 均为单个 DMA-BUF 上的线性 YV12，存储 1920×1088，Y/V/U 行距为
1920/960/960 字节，裁剪矩形为 `(0,0,1920,1080)`。按实际偏移取出可见 Y、U、V。
将 OMX buffer PTS 经 GStreamer segment 换算到流时间后，与原片 PTS 逐一配对，
180 个 PTS 均匹配，纳秒取整的最大差为 1/3 ns。

| 平面 | 与严格软解相同的样本／可见样本 | OMX 减软件的范围 | 绝对差为 2 的样本 |
| --- | ---: | ---: | ---: |
| Y | 367,515,592／373,248,000 | −2 至 +2 | 9,482 |
| U | 91,800,569／93,312,000 | −2 至 +2 | 2,867 |
| V | 91,793,073／93,312,000 | −2 至 +2 | 2,845 |

三平面均逐字节相同的帧数为 0/180。OMX 可见 I420 全片 SHA-256 为
`2fffc20282b7c8e5d1cfa6c133c8efbe347b128bf198aacfcfa46208c878bb37`。板测采集与
`python3 -B .qa/mpeg2-omx-visible/compare.py omx-31` 均退出 0，VE0／VE2 IRQ 增量
`+545/+0`，板端已清退。按原始 PTS 的逐帧、逐平面哈希和差值见
`.qa/mpeg2-omx-visible/omx-31/frame-comparison.jsonl`。

旧版 MPEG‑4 的日志记录了 `video/mpeg,mpegversion=4` 被路由到 MPEG‑2 解析器。分派修正后的客户端
仍未正确消费这些样片：Simple L5 在码流数据阶段停止，ASP 在客户端异常后退出；矩阵保留 GStreamer
阻断，不把它记为驱动失败。同源 VA 的可用证据来自原版 FFmpeg。阶段回包见
`.qa/gst-va-repair/{mpeg4-client-probe,mpeg4-dispatch-15,mpeg4-16}/`。

全矩阵回包、实载库 SHA 和清理日志见 `.qa/gst-va-repair/final/matrix/`。

| 工况 | 官方目标 | 片源与净荷均值／1 秒峰值 | 原装 OMX | VA-API |
|---|---|---|---|---|
| HEVC Main10 B | MP/L5.2，4K60，10-bit，100 Mbps | 120 帧 · 2 s<br>98.401／99.159 Mbps | `omxhevcvideodec`<br>120/120 帧 · 3840×2160 · YV12 · EOS<br>写入 1,880,064,000 B · READ 120/120 · PTS 一致<br>高 8 位像素 120/120<br>与 `4/2/4` VA 批次交错，`fakesink` 无读回 34.931／34.673／34.945 fps（中位／最慢 **34.931／34.673**）<br>与 `4/4/0` VA 批次交错，`fakesink` 无读回 34.966／34.839／34.814 fps（中位／最慢 **34.839／34.814**）<br>先前 `fpsdisplaysink` 全程 34.049／34.036／34.049 fps（中位／最慢 **34.049／34.036**）<br>末次 `avgfps @帧数` 64.411 @99／64.023 @98／64.399 @98 | 原版 FFmpeg 7.1.5 + `0.1.0-16~hevc-b1`（A1 隔离实验，`4/4/0`）<br>120/120 帧 · 3840×2160 · 只读 PRIME2 NV12 · PTS 一致 · 自然 EOF<br>与 OMX 高 8 位可见像素 **120/120**<br>`wrapped_avframe -f null` 无读回 36.895／37.092／37.566 fps（中位／最慢 **37.092／36.895**）<br><br>`0.1.0-16~hevc-b2`（同片原排序值 `4/2/4`）<br>可见像素和 PTS 与同 boot 原装 OMX **120/120** 一致 · 自然 EOF<br>SDK 显示取还 118 张 · 115 张运行中双侧归还 · 5 张退出 reset 收回<br>`wrapped_avframe -f null` 无读回 42.557／39.776／39.243 fps（中位／最慢 **39.776／39.243**）<br><br>`0.1.0-16~hevc-b4`（同片 `4/2/4`，逐 AU 日志关闭）<br>两组各 120/120 像素、PTS 一致 · 自然 EOF<br>无读回中位／最慢 fps 为重入关闭 **39.714／39.670**、重入开启 **41.085／40.400**<br><br>`0.1.0-16~hevc-b5`（同片 `4/2/4`，封装 A/B）<br>两组各 120/120 像素、PTS 一致 · 自然 EOF · FBM 账本通过<br>无读回中位／最慢 fps 为 Annex B **39.872／39.644**、四字节长度前缀 **44.495／43.942**<br><br>`0.1.0-16~hevc-b6`（同片、四字节长度前缀，输入线程 A/B）<br>两组各 120/120 像素、PTS 一致 · 自然 EOF · FBM 账本通过<br>无读回中位／最慢 fps 为默认 **44.241／43.519**、单输入线程 **49.365／48.288**<br><br>`0.1.0-16~hevc-b8`（同片、四字节长度前缀，单输入线程提前重试 A/B）<br>两组各 120/120 像素、PTS 一致 · 自然 EOF · FBM 账本通过<br>无读回中位／最慢 fps 为关闭 **49.136／48.857**、开启 **54.222／54.178**<br><br>`0.1.0-16~hevc-b9`（同片、单输入线程、提前重试开启，IOVA 复用 A/B）<br>两组各 120/120 像素、PTS 一致 · 自然 EOF · FBM 账本通过<br>无读回中位／最慢 fps 为复用关闭 **54.188／53.631**、开启 **57.567／57.244**，每轮 GET／FREE **118/118→7/7**<br><br>`vah265dec`<br>sink 计数 120/120 帧 · 3840×2160 · NV12 · EOS<br>`vaEndPicture` 成功 2/120<br>`vaEndPicture` `DECODING_ERROR` ×118<br><br>`vaapih265dec`<br>0/120 帧<br>自然 EOS，无输出 |
| AVC High 10 | BP/MP/HP L5.1，4K30，10-bit，60 Mbps | 60 帧 · 2 s<br>54.592／59.232 Mbps | `omxh264dec`<br>59/60 帧 · 3840×2160 · YV12 · EOS<br>完整帧数校验失败 | `vah264dec`<br>0/60 帧<br>输入管线未连通<br><br>`vaapih264dec`<br>0/60 帧<br>输入管线未连通 |
| VP9 P2（OMX 全尺寸 AFBC） | P2，4K60，10-bit，50 Mbps | 120 帧 · 2 s<br>45.136／47.950 Mbps | `omxvp9videodec`<br>120/120 帧 · 3840×2160 · 10-bit AFBC · EOS<br>写入 2,459,443,200 B · READ 120/120 · PTS 一致<br>可见像素未核验<br>表面吞吐诊断 60.966／60.959／60.924 fps（中位／最慢 **60.959／60.924**）<br>末次 `avgfps @帧数` 84.377 @85／84.054 @85／85.230 @87 | `vavp9dec`<br>120/120 帧 · 3840×2160 · NV12 · EOS<br>写入 1,504,051,200 B · READ 120/120 · PTS 一致<br>高 8 位像素 120/120<br>全程 60.975／60.946／62.451 fps（中位／最慢 **60.975／60.946**）<br>末次 `avgfps @帧数` 78.500 @118／78.665 @119／78.603 @119<br><br>`vaapivp9dec`（补测）<br>120/120 帧 · 3840×2160 · NV12 · EOS<br>写入 1,504,051,200 B · READ 120/120 · PTS 一致<br>高 8 位像素 120/120<br>全程 53.958／55.189／57.919 fps（中位／最慢 **55.189／53.958**）<br>末次 `avgfps @帧数` 69.832 @106／70.836 @107／78.062 @119 |
| VP8 v0 | 1080p60，40 Mbps | 600 帧 · 10 s<br>38.426／39.873 Mbps | `omxvp8videodec`<br>600/600 帧 · 1920×1080 · YV12 · EOS<br>写入 1,880,064,000 B · READ 600/600 · PTS 一致<br>可见像素 600/600<br>全程 135.485／134.044／133.997 fps（中位／最慢 **134.044／133.997**）<br>末次 `avgfps @帧数` 149.777 @527／148.762 @599／148.637 @599 | `vavp8dec`<br>600/600 帧 · 1920×1080 · NV12 · EOS<br>写入 1,880,064,000 B · READ 600/600 · PTS 一致<br>可见像素 600/600<br>全程 115.852／118.025／115.815 fps（中位／最慢 **115.852／115.815**）<br>末次 `avgfps @帧数` 124.694 @566／127.084 @577／123.939 @563<br><br>`vaapivp8dec`<br>600/600 帧 · 1920×1080 · NV12 · EOS<br>写入 1,880,064,000 B · READ 600/600 · PTS 一致<br>可见像素 600/600<br>全程 113.634／124.319／112.633 fps（中位／最慢 **113.634／112.633**）<br>末次 `avgfps @帧数` 123.778 @561／137.103 @552／122.859 @556 |
| AVS/AVS+ | JiZhun，1080p60，30 Mbps | — | `omxavsvideodec`<br>缺合规 AVS+ 目标片源 | libva 无 AVS profile |
| MPEG‑1 压力流 | MP/HL（照图），1080p60，100 Mbps | 300 帧 · 5 s<br>92.716／100.225 Mbps | `omxmpeg1videodec`<br>300/300 帧 · 1920×1080 · YV12 · EOS<br>写入 940,032,000 B · READ 300/300 · 源 PTS 不全<br>可见像素未核验<br>全程 88.977／89.015／90.286 fps（中位／最慢 **89.015／88.977**）<br>末次 `avgfps @帧数` 102.087 @257／102.390 @258／102.738 @260 | 无独立 MPEG‑1 VA profile |
| MPEG‑2 Main 压力流 | MP/HL，1080p60，100 Mbps | 300 帧 · 5 s<br>95.705／101.525 Mbps | `omxmpeg2videodec`<br>300/300 帧 · 1920×1080 · YV12 · EOS<br>写入 940,032,000 B · READ 300/300 · PTS 一致<br>可见像素未核验<br>全程 89.013／89.017／89.010 fps（中位／最慢 **89.013／89.010**）<br>末次 `avgfps @帧数` 101.408 @255／100.699 @255／101.388 @256 | `vampeg2dec`<br>未注册 |
| MPEG‑4 Simple 压力流 | SP/ASP L5，1080p60，100 Mbps | 300 帧 · 5 s<br>96.104／99.953 Mbps | `omxmpeg4videodec`<br>300/300 帧 · 1920×1080 · YV12 · EOS<br>写入 940,032,000 B · READ 300/300 · PTS 一致<br>可见像素 300/300<br>`fakesink` 无读回 111.021／114.125／114.319 fps（中位／最慢 **114.125／111.021**）<br>先前 `fpsdisplaysink` 全程 118.941／116.658／118.948 fps（中位／最慢 **118.941／116.658**）<br>末次 `avgfps @帧数` 145.510 @293／145.744 @294／146.583 @296 | 原版 FFmpeg 7.1.5 + `0.1.0-16`<br>300/300 帧 · 1920×1080 · NV12 只读直映 · PTS 一致 · 自然 EOF<br>与 OMX 可见像素 **300/300**<br>`wrapped_avframe -f null` 无读回 109.534／107.647／108.448 fps（中位／最慢 **108.448／107.647**）<br><br>`vaapimpeg4dec`<br>0/300 帧<br>自然 EOS，无输出 |
| XVID 专用元素（压力流） | 1080p60，100 Mbps | 300 帧 · 5 s<br>95.799／97.825 Mbps | `omxxvidvideodec`<br>未注册 | `vaapimpeg4dec`<br>同片通用 ASP 见对照行 |
| H.263 Baseline | BP，1080p60，100 Mbps | — | `omxh263videodec`<br>Baseline 短头的标准尺寸表无 1920×1080 | `vaapih263dec`<br>Baseline 短头的标准尺寸表无 1920×1080 |
| MJPEG Baseline | 1080p60，60 Mbps | 300 帧 · 5 s<br>58.429／59.586 Mbps | `omxmjpegvideodec`<br>300/300 帧 · 1920×1080 · YV12 · EOS<br>写入 940,032,000 B · READ 300/300 · 源 PTS 不全<br>可见像素 300/300<br>全程 99.222／99.220／99.205 fps（中位／最慢 **99.220／99.205**）<br>末次 `avgfps @帧数` 116.050 @292／116.496 @294／116.233 @292 | `vajpegdec`<br>300/300 帧 · 1920×1080 · NV12 · EOS<br>写入 940,032,000 B · READ 300/300 · 源 PTS 不全<br>可见像素 300/300<br>全程 87.533／90.237／88.862 fps（中位／最慢 **88.862／87.533**）<br>末次 `avgfps @帧数` 98.982 @250／103.329 @261／99.133 @251<br><br>`vaapijpegdec`<br>300/300 帧 · 1920×1080 · NV12 · EOS<br>写入 940,032,000 B · READ 300/300 · 源 PTS 不全<br>可见像素 300/300<br>全程 85.168／93.000／91.559 fps（中位／最慢 **91.559／85.168**）<br>末次 `avgfps @帧数` 96.729 @293／107.686 @271／107.687 @271 |
| WMV9/VC‑1 | 截图标为不支持 | — | `omxwmv3videodec`<br>未注册<br>无目标片源，保留注册检查 | `vaapivc1dec`<br>未注册<br>无目标片源，保留注册检查 |
| VP6 | 截图标为不支持 | — | `omxvp6videodec`<br>未注册<br>无目标片源，保留注册检查 | 无目标片源，保留注册检查 |
| Sorenson Spark | 截图标为不支持 | — | `omxflv1videodec`<br>未注册<br>无目标片源，保留注册检查 | 无目标片源，保留注册检查 |
| AVS2 | 截图标为不支持 | — | `omxavs2videodec`<br>未注册<br>无目标片源，保留注册检查 | 无目标片源，保留注册检查 |
| HEVC Main10 I/P，UHD60 | 对照 | 120 帧 · 2 s<br>95.448／98.815 Mbps | `omxhevcvideodec`<br>120/120 帧 · 3840×2160 · YV12 · EOS<br>写入 1,880,064,000 B · READ 120/120 · PTS 一致<br>高 8 位像素 120/120<br>`fakesink` 无读回 35.767／35.808／36.029 fps（中位／最慢 **35.808／35.767**）<br>先前 `fpsdisplaysink` 全程 35.070／35.075／35.074 fps（中位／最慢 **35.074／35.070**）<br>末次 `avgfps @帧数` 68.451 @104／68.809 @105／68.620 @104 | 原版 FFmpeg 7.1.5 + `0.1.0-14`<br>120/120 帧 · 3840×2160 · 只读 PRIME2 NV12 · PTS 一致 · 自然 EOF<br>与 OMX 高 8 位可见像素 **120/120**<br>`wrapped_avframe -f null` 无读回 45.160／47.772／47.379 fps（中位／最慢 **47.379／45.160**）<br><br>`0.1.0-14~early-reentry2`（单输入线程隔离实验）<br>两组各 120/120 可见像素、PTS 一致 · 自然 EOF<br>关闭逐帧日志时，无读回中位／最慢 fps 为重入关闭 **54.779／54.510**、重入开启 **60.832／60.334**<br><br>`vah265dec`<br>120/120 帧 · 3840×2160 · NV12 · EOS<br>写入 1,504,051,200 B · READ 120/120 · PTS 一致<br>高 8 位像素 120/120<br>全程 49.567／48.598／46.662 fps（中位／最慢 **48.598／46.662**）<br>末次 `avgfps @帧数` 60.833 @93／60.653 @93／56.375 @116<br><br>`vaapih265dec`（补测）<br>120/120 帧 · 3840×2160 · NV12 · EOS<br>写入 1,504,051,200 B · READ 120/120 · PTS 一致<br>高 8 位像素 120/120<br>全程 47.533／44.851／47.533 fps（中位／最慢 **47.533／44.851**）<br>末次 `avgfps @帧数` 59.412 @90／55.778 @114／59.110 @90<br><br>`vah265dec` + 当前主包 `0.1.0-16`（`7eeccbd9…`，2026-12-06，boot `5dfa51f9…`，私有 GstVA）<br>120/120 帧 · 3840×2160 · NV12 · EOS · 高 8 位像素 120/120<br>逐轮交错对照：改前 `87f966dc…` 全程 33.91／33.72／33.71 fps（中位／最慢 **33.72／33.71**）、改后 `7eeccbd9…` 全程 35.91／36.00／36.23 fps（中位／最慢 **36.00／35.91**） |
| VP9 P2（OMX 默认缩放） | 对照 | 120 帧 · 2 s<br>45.136／47.950 Mbps | `omxvp9videodec`<br>120/120 帧 · 1920×1080 · YV12 · EOS<br>写入 376,012,800 B · READ 120/120 · PTS 一致<br>可见像素未核验<br>全程 51.743／52.894／52.884 fps（中位／最慢 **52.884／51.743**）<br>末次 `avgfps @帧数` 66.847 @101／66.729 @102／66.681 @101 | `vavp9dec`<br>120/120 帧 · 3840×2160 · NV12 · EOS<br>写入 1,504,051,200 B · READ 120/120 · PTS 一致<br>高 8 位像素 120/120<br>全程 60.958／60.909／60.942 fps（中位／最慢 **60.942／60.909**）<br>末次 `avgfps @帧数` 78.692 @119／78.642 @119／78.693 @119 |
| AVC High，1080p60 | 对照 | 150 帧 · 2.5 s<br>7.221／7.519 Mbps | `omxh264dec`<br>150/150 帧 · 1920×1080 · YV12 · EOS<br>写入 470,016,000 B · READ 150/150 · PTS 一致<br>可见像素 150/150<br>全程 98.846／98.846／98.880 fps（中位／最慢 **98.846／98.846**）<br>末次 `avgfps @帧数` 150.735 @76／149.242 @150／151.009 @76 | `vah264dec`<br>150/150 帧 · 1920×1080 · NV12 · EOS<br>写入 470,016,000 B · READ 150/150 · PTS 一致<br>可见像素 150/150<br>全程 80.325／80.286／80.302 fps（中位／最慢 **80.302／80.286**）<br>末次 `avgfps @帧数` 100.347 @103／99.955 @103／108.191 @109<br><br>`vaapih264dec`<br>150/150 帧 · 1920×1080 · NV12 · EOS<br>写入 470,016,000 B · READ 150/150 · PTS 一致<br>可见像素 150/150<br>全程 76.233／78.055／76.132 fps（中位／最慢 **76.233／76.132**）<br>末次 `avgfps @帧数` 99.290 @100／99.218 @100／100.037 @102<br><br>`vah264dec` + 当前主包 `0.1.0-16`（`7eeccbd9…`，2026-12-06，boot `5dfa51f9…`）<br>150/150 帧 · 1920×1080 · NV12 · EOS · 可见像素 150/150<br>逐轮交错对照：改前 `87f966dc…` 全程 56.45／56.03／56.12 fps（中位／最慢 **56.12／56.03**）、改后 `7eeccbd9…` 全程 71.42／64.30／63.40 fps（中位／最慢 **64.30／63.40**） |
| MPEG‑2 Main，1080p30 | 对照 | 180 帧 · 6 s<br>72.629／77.170 Mbps | `omxmpeg2videodec`<br>180/180 帧 · 1920×1080 · YV12 · EOS<br>写入 564,019,200 B · READ 180/180 · PTS 一致<br>独立像素核对 180/180 帧，Y/U/V 对软解最大绝对差 2/2/2，整帧全同 0/180<br>全程 72.797／72.824／72.820 fps（中位／最慢 **72.820／72.797**）<br>末次 `avgfps @帧数` 87.402 @177／87.570 @177／86.871 @175 | `vampeg2dec`<br>未注册<br><br>原版 FFmpeg + `0.1.0-16~mpeg2-sbm1`（首 I 诊断）<br>首 End `DECODING_ERROR`，0/180 帧<br>首图完成依赖 stream SBM 中的后继起始码 |
| MPEG‑4 Simple，576p25 | 对照 | 150 帧 · 6 s<br>4.610／5.890 Mbps | `omxmpeg4videodec`<br>150/150 帧 · 720×576 · YV12 · EOS<br>写入 95,385,600 B · READ 150/150 · PTS 一致<br>独立功能轮可见像素与 VA 一致<br>`fakesink` 无读回 217.014／255.835／258.046 fps（中位／最慢 **255.835／217.014**）<br>先前 `fpsdisplaysink` 全程 243.458／243.430／243.397 fps（中位／最慢 **243.430／243.397**）<br>末次 `avgfps @帧数` — | 原版 FFmpeg 7.1.5 + `0.1.0-16`<br>150/150 帧 · 720×576 · NV12 只读直映 · PTS 一致 · 自然 EOF<br>与 OMX 可见像素 **150/150**<br>`wrapped_avframe -f null` 无读回 296.517／336.333／329.192 fps（中位／最慢 **329.192／296.517**）<br><br>`vaapimpeg4dec`<br>0/150 帧<br>自然 EOS，无输出 |
| XVID 576p25 专用元素 | 对照 | 149 帧 · 6 s<br>4.292／4.711 Mbps | `omxxvidvideodec`<br>未注册 | `vaapimpeg4dec`<br>同片通用 ASP 见对照行 |
| 通用 ASP，576p25 B 帧 | 对照 | 149 帧 · 6 s<br>4.292／4.711 Mbps | `omxmpeg4videodec`<br>150/149 帧 · 720×576 · YV12 · EOS<br>完整帧数校验失败 | `vaapimpeg4dec`<br>0/149 帧<br>自然 EOS，无输出 |
| 通用 ASP，1080p60 压力流 | 对照 | 300 帧 · 5 s<br>95.799／97.825 Mbps<br>原 AVI 包 PTS 全缺 | `omxmpeg4videodec`<br>300/300 帧 · 1920×1080 · YV12 · EOS<br>写入 940,032,000 B · READ 300/300<br>可见像素 300/300<br>`fakesink` 无读回 113.000／112.552／113.254 fps（中位／最慢 **113.000／112.552**）<br>先前 `fpsdisplaysink` 全程 112.315／112.299／112.263 fps（中位／最慢 **112.299／112.263**）<br>末次 `avgfps @帧数` 134.312 @271／134.330 @271／135.445 @273 | 原版 FFmpeg 7.1.5 + `0.1.0-16`<br>300/300 帧 · 1920×1080 · NV12 只读直映 · 自然 EOF<br>与 OMX 可见像素 **300/300**<br>`wrapped_avframe -f null` 无读回 100.388／100.632／101.779 fps（中位／最慢 **100.632／100.388**）<br><br>`vaapimpeg4dec`<br>0/300 帧<br>自然 EOS，无输出 |
| H.263 Baseline，CIF | 对照 | 180 帧 · 6.006 s<br>1.333／1.913 Mbps | `omxh263videodec`<br>180/180 帧 · 352×288 · YV12 · EOS<br>写入 27,463,680 B · READ 180/180 · 源 PTS 不全<br>可见像素未核验<br>全程 348.980／348.869／349.184 fps（中位／最慢 **348.980／348.869**）<br>末次 `avgfps @帧数` — | `vaapih263dec`<br>0/180 帧<br>caps 协商失败 |
| H.263 Baseline，4CIF60 | 对照 | 120 帧 · 2 s<br>4.391／5.113 Mbps | `omxh263videodec`<br>120/120 帧 · 704×576 · YV12 · EOS<br>写入 72,990,720 B · READ 120/120 · 源 PTS 不全<br>可见像素未核验<br>全程 211.873／194.630／212.087 fps（中位／最慢 **211.873／194.630**）<br>末次 `avgfps @帧数` — | `vaapih263dec`<br>0/120 帧<br>caps 协商失败 |
| H.263 Baseline，16CIF30 | 对照 | 30 帧 · 1 s<br>8.795／8.795 Mbps | `omxh263videodec`<br>30/30 帧 · 1408×1152 · YV12 · EOS<br>写入 72,990,720 B · READ 30/30 · 源 PTS 不全<br>可见像素未核验<br>全程 52.991／52.977／52.987 fps（中位／最慢 **52.987／52.977**）<br>末次 `avgfps @帧数` — | `vaapih263dec`<br>0/30 帧<br>caps 协商失败 |
| AVS1 JiZhun，1080p30 | 对照 | 180 帧 · 6 s<br>7.443／8.392 Mbps | `omxavsvideodec`<br>179/180 帧 · 1920×1080 · YV12 · EOS<br>完整帧数校验失败 | libva 无 AVS profile |

#### AVC High 1080p60 当前默认包复测

2026-12-06，163 板同一 boot `da73b3b1…`、内核 `6.6.98-21+gpudf3-aw2511`，用当前主工作区
构建的 `0.1.0-16` 主包（SHA-256 `8be1d937…`）与发行版 GStreamer 插件（未加载私有 GstVA
或 gstreamer-vaapi 构建）跑矩阵工况 `avc-high-1080p60`。两路各交付 150/150 帧、0 丢帧、
自然 EOS／NULL、VE0／VE2 `+150/+0`；VA 可见 1920×1080 NV12 逐帧 SHA 与参考 150/150 一致，
PTS 一致，两路 `filesink` 各写入 470,016,000 B。板端 `aftermath refs=0 pm0=suspended
pm2=suspended fuser=1`、`stage_cleaned=1`，退出码 0。

| 全程 fps（交付帧数／进程墙钟） | 第 1 轮 | 第 2 轮 | 第 3 轮 | 中位 | 最慢 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 原装 `omxh264dec` | 79.706 | 75.876 | 79.957 | **79.706** | 75.876 |
| `vah264dec` | 21.270 | 56.932 | 56.303 | **56.303** | 21.270 |

末次 `avgfps` 为 OMX 123.142／123.544／123.692、VA 72.387／72.144／71.491。按中位 VA 落后
23.403 fps，稳态 `avgfps` 落后约 41%，缺口在当前默认包上仍然存在。与 2026-12-01 的
`0.1.0-15` 行（VA 80.302／80.286、OMX 98.846／98.846）相比，两路同批各下降约 20%，
说明板端整体工况已变，绝对值不能跨批直接比较。

**首轮 VA 的 4.4 s 停顿。** VA 第 1 轮进程墙钟 7,052.318 ms，第 2、3 轮为 2,634.739 与
2,664.145 ms；三轮的 `avgfps` 信号与 150/150 交付一致，停顿落在流式区间之外（启动或收尾）。
实际执行顺序为 OMX 功能轮、VA 功能轮、legacy 功能轮（失败）、OMX1、VA1、VA2、OMX2、OMX3、
VA3，VA1 是首个 VA 计时进程，后续 VA 轮未复现。该停顿尚未定位，需要带阶段时戳的定向补采。
legacy `vaapih264dec` 在未加载私有插件时 `vaCreateImage` 返回 `UNIMPLEMENTED`、交付 0/150，
属该元素需要只读派生补丁的预期表现，不是本次回归。

证据见 `.qa/avc-high-1080p60-remeasure/matrix-1/` 的 `comparison.md`、`matrix-results.jsonl`、
`board.log` 和 `report.tar.gz`。

#### AVC High 1080p60：标准导出标志与空 SBM 轮询节奏

两项都在标准 VA-API 内完成，已合入主工作区并由 `make deb` 构建（SHA-256
`7eeccbd9d18058dbb56f9810e788d27d32119b183a1e2a53fc25bb80bf5d69f3`），宿主
`rust-check-submit` 20/20、`rust-check-encode` 与 `rust-check-vp9-p2`（7/7、5/5）通过。

**导出访问标志。** `vaExportSurfaceHandle` 原先只接受 `VA_EXPORT_SURFACE_READ_ONLY`
位，其余位一律 `VA_STATUS_ERROR_FLAG_NOT_SUPPORTED`。GstVA 判定能否提供
`memory:DMABuf` caps 时（gstvacaps.c:257 → gstvaallocator.c:662）以
`VA_EXPORT_SURFACE_SEPARATE_LAYERS | VA_EXPORT_SURFACE_READ_WRITE` 导出，
因此拿不到 DMABuf caps。改为接受标准访问位（`READ_ONLY`／`WRITE_ONLY`／`READ_WRITE`）
加至多一个层标志，split-10（HEVC Main10、VP9 P2）仍强制只读。板端最小探针：
`READ_WRITE|SEPARATE` 与 `READ_WRITE|COMPOSED` 由 17 变为 0，描述符为 NV12、
1 对象、2 层 R8/GR88、`drm_format_modifier=0`。显式
`capsfilter caps=video/x-raw(memory:DMABuf)` 现在可协商（下游须在 ALLOCATION 查询中
声明 `GstVideoMeta`，否则 `gstvabasedec.c:500` 拒绝），输出
`format=DMA_DRM, drm-format=NV12`。同客户端三臂各三轮（150 帧、EOS）：
`omxh264dec` 113.43 fps、`vah264dec` SystemMemory 68.35 fps、`vah264dec` DMABuf
69.09 fps——**读回内存类型不是与 OMX 差距的来源**。

**空 SBM 轮询节奏。** 分账（`LD_AUDIT` 探针，单轮 `fakesink`）显示
`vaEndPicture` 占 93.2%，其中 `NO_BITSTREAM` 后的固定 `sleep_ms(2)` 每帧约 1 次、
共占 16.3%。改为前 8 次空轮询用 250 µs（合计 2 ms）再回落原 2 ms 节奏，仍受
`DECODE_STEPS=64` 约束。审计轮由 span 2,006.2 ms／13.375 ms 每帧／休眠 155 次
326.6 ms 变为 1,789.3 ms／11.929 ms 每帧／休眠 355 次 127.6 ms（7.1%）。

同 boot（`5dfa51f9…`、内核 `6.6.98-23+implicit1-aw2511`）四臂 A/B 各三轮，
对照臂 OMX 不变：

| 臂 | 改前 | 改后 | 变化 |
| --- | ---: | ---: | ---: |
| `omxh264dec` + filesink | 112.50 | 112.63 | ≈0 |
| `vah264dec` + filesink | 69.15 | **77.02** | **+11.4%** |
| `omxh264dec` + queue+fakesink | 111.98 | 112.63 | ≈0 |
| `vah264dec` + queue+fakesink | 73.89 | **82.53** | **+11.7%** |

矩阵回归（同 boot，退出 0，`aftermath refs=0 pm0=suspended pm2=suspended fuser=1`、
`stage_cleaned=1`）：VP8 v0 600/600（VA 78.240／OMX 109.128）、MJPEG 300/300
（VA 56.590／OMX 81.309）、AVC High 1080p60 150/150（VA 61.557／OMX 79.922），
可见像素与 PTS 全部一致；HEVC Main10 I/P 用私有 GstVA 插件 120/120、高 8 位像素
120/120（VA 33.499／OMX 30.382）。证据见
`.qa/avc-1080p60-dmabuf-export/` 的 `phases-1/`、`phases-2/`、`matrix-3/`、
`matrix-4/` 与 `workspace-deb/`。

#### 两条已验证为负的继续优化（避免重复）

**通用流路径的 IOVA 复用：旧审计不可用，已回退；VP9 P0 UHD 后续单独重建。**
把 JPEG 的租约复用证据链（`picture_returned`
证 SDK 侧、输出队列 `get`/`put` 唯一且身份匹配证显示侧）推广到 H.264／MPEG‑2／MPEG‑4／VP8／
VP9 P0 后，审计轮只交付 **1 帧**（`engine` 68 次、`get`/`free` 各 15 次），随后回退。原因是
通用流路径的显示侧归还证据与 JPEG 的队列排空判据不一致，`hevc_display_returned` 无法置位，
于是每帧走 `reset_bindings`。要再推进需先在板上插桩确认该路径的显示侧归还来源，再按
「SDK 与显示两侧均归还」重建判据，不能直接套用。后续精确 P0 UHD 路径补齐了
FBM 池/generation、bind 验证、完成集合、SDK 返回和显示队列返回证据，600 帧 A/B
把尾速由 `51.502／50.551 fps` 提高到 `77.290／77.042 fps`；其它通用 codec 仍维持
原负结果，不据此次 P0 结果外推。

**空轮询由 250 µs 细化到 100 µs：无收益，已回退。** 同 boot 四臂各三轮：VA + filesink
76.86 对 77.02 fps、VA + queue+fakesink 83.52 对 82.53 fps，均在噪声内，而 `engine` 调用由
482 增至 670 次。当前 250 µs×8 已收敛。

**当前每帧预算**（`vah264dec` + fakesink，150 帧，span 1,811.3 ms，11.99 ms/帧）：
VE 等待 6.51 ms（53.9%，中位 7.393 ms，p90 7.563、max 7.697，硬件时间不可压缩）；
IOVA `get`+`free` 1.53 ms（12.7%，163/163 次）；空轮询休眠 0.84 ms（6.9%）；
`vaEndPicture` 内其余驱动工作约 1.9 ms；相邻 End 间隙 0.90 ms。下一杠杆是 IOVA 复用
（需先补齐显示侧归还证据）与解码期间释放全局 `LOCK`（当前整个 SDK 提交＋VE 等待都持锁，
多线程客户端无法重叠；编码侧已有 `encoder_in_flight` 先例）。

#### 空轮询收益的同批复核与锁释放杠杆评估

同 boot（`5dfa51f9…`、内核 `6.6.98-23+implicit1-aw2511`）两包先后各三轮，`vah264dec`
+ `fpsdisplaysink(video-sink=filesink /dev/null)`：`87f966dc…`（无轮询改动）VA
68.65／69.65／68.59 fps，`7eeccbd9…`（250 µs×8）VA 82.23／82.41／80.73 fps，
即 **+19.8%**；加 `queue` 分线程时 70.40 → 80.71 fps（**+14.6%**）。同批对照
`omxh264dec` 为 112.72 → 109.00 fps（−3.3%）与 112.01 → 107.22 fps（−4.3%），属板端
批间漂移。上一批同口径为 +11.4%／+11.7%，故本次收益区间为 +11%～+20%。

**锁释放杠杆评估（未实施）。** 解码 `vaEndPicture` 在整个 SDK 提交＋VE 等待期间持有全局
`LOCK`，理论上可让 sink 侧映射与解码重叠，上限约 0.9 ms/帧（≈7%）。但实测在解码器与
sink 之间加 `queue` 分线程并无收益（改前 68.65→70.40、改后 82.23→80.71，方向不一致），
且该上限与本板批间漂移（≈7%）同量级，无法验证为净收益；而改动需在约 12 处入口加
`decoder_in_flight` 守卫（比照编码的 `encoder_in_flight`）并按在飞目标表面区分读回，
属核心并发改造。按「一次改动做一次相称的验证即收口」，当前不实施。

#### 空轮询收益的跨编解码同批 A/B

同 boot（`5dfa51f9…`）两包逐轮交错各三轮，`fpsdisplaysink(video-sink=filesink /dev/null)`，
A=`87f966dc…`（无轮询改动）、B=`7eeccbd9…`（250 µs×8）：

| 工况 | A 中位 fps | B 中位 fps | 变化 |
| --- | ---: | ---: | ---: |
| AVC High 1080p60（150 帧） | 68.65 | **82.23** | **+19.8%**（另一批 +11.4%） |
| HEVC Main10 I/P UHD60（120 帧，私有 GstVA） | 33.72 | **36.00** | **+6.8%**（三轮无重叠） |
| MJPEG 1080p60（300 帧） | 62.98 | 62.57 | −0.7%（无效果） |
| VP8 v0 1080p60（600 帧） | 81.17 | 80.90 | −0.3%（无效果） |

即该改动只对出现「提交后先 `NO_BITSTREAM`、随后短期内完成」模式的码流有效：AVC（含 B 帧）
与 HEVC Main10 I/P 受益，MJPEG／VP8 的每 AU 完成时间更长或重试次数不同，2 ms 的量化过冲
占比可忽略。矩阵功能回归（同 boot，退出 0 且清退）已覆盖 VP8 600/600、MJPEG 300/300、
AVC 150/150、HEVC Main10 120/120，可见像素与 PTS 全部一致。

#### `vaEndPicture` 内部的完整分账（含 mmap／munmap）

扩展审计探针（`.qa/avc-1080p60-dmabuf-export/observer/observe-sys.so`，新增 `mmap`、
`munmap`、`lseek`、`close`、`fstat` 钩子）后，`vah264dec` + `fakesink` 单轮 150 帧
（span 1,776.0 ms，11.840 ms/帧，83.78 fps）的 `vaEndPicture` 内部构成：

| 事件 | End 内次数 | End 内耗时 | 占 span | 中位 |
| --- | ---: | ---: | ---: | ---: |
| VE 等待（`ioctl`，硬件） | 150 | 976.4 ms | 55.0% | 7.447 ms |
| `VideoEngineDecode` 非等待部分 | 493 | 52.3 ms | 2.9% | 0.085 ms |
| IOVA `get`／`free` | 162／148 | 219.6 ms | 12.3% | 0.703／0.861 ms |
| 空轮询休眠 | 342 | 121.5 ms | 6.8% | 0.347 ms |
| `mmap`／`munmap`（每 AU 各一次） | 150／148 | 99.5 ms | 5.6% | 0.526／0.189 ms |
| `lseek`／`close`／`fstat` | — | 2.5 ms | 0.1% | ≤0.008 ms |
| 剩余（驱动工作＋未钩 SDK 调用） | — | 178.0 ms | 10.0% | — |
| End 之外（相邻 End 间隙） | — | 126.1 ms | 7.1% | — |

新识别的驱动侧开销：**每 AU 一次 `mmap`（0.526 ms）＋ `munmap`（0.189 ms）＝ 0.72 ms/帧
（5.6%）**，源于槽位每 AU 释放。IOVA 复用被 SDK 阻断（见上），但 CPU 映射与 IOVA 是
两件事：可按 backing 身份缓存 CPU 映射，并在缓存项中**保留 dup 的 fd**（持有引用即阻止
inode 被复用，从而身份比较安全），只保留 IOVA 的每 AU GET／FREE。预期再降约 0.7 ms/帧。
该改动尚未实施。

#### 目标表面 CPU 映射缓存（已实施）

`map_target` 原本每 AU 都 `fcntl` dup + `mmap` 目标 backing，并在 `dispose_slot` 里
`munmap` + `close`。改为在 `Stream` 内维护 8 项 CPU 映射缓存（按 backing 的 `st_dev`/
`st_ino` 与 `size` 匹配）：命中则复用映射、只给槽位一个新的 dup fd；未命中才 `mmap`，
并把映射连同**自己保留的 dup fd** 存入缓存——持有引用即阻止 backing 被释放、inode 不会被
复用，身份比较因此安全。`dispose_slot` 对缓存来源的槽位不再 `munmap`，只释放缓存项的
占用标记；流关闭时清空缓存。IOVA 的每 AU `GET`／`FREE` 保持不变（SDK 要求）。

同批两次审计轮（`vah264dec` + `fakesink`，各 150 帧）：

| 包 | span | 每帧 | `mmap` 次数／耗时 | `munmap` 次数／耗时 | VE 等待 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `7eeccbd9…`（无缓存） | 1,702.3 ms | 11.348 ms | 201／63.5 ms | 201／25.1 ms | 973.5 ms |
| `75b19f07…`（映射缓存） | **1,386.7 ms** | **9.245 ms** | **57／1.5 ms** | **57／2.2 ms** | 997.9 ms |

每帧 −2.10 ms（−18.5%），明显大于 mmap／munmap 的 0.59 ms syscall 计时——差额来自每 AU
新建映射的缺页与 TLB 代价（不计入 syscall 时间）。矩阵功能与像素回归（同 boot，退出 0，
`aftermath refs=0 pm0=suspended pm2=suspended fuser=1`、`stage_cleaned=1`）：VP8 600/600、
MJPEG 300/300、HEVC Main10 I/P 120/120（高 8 位像素）、AVC 150/150，READ 全量、可见像素
全部一致。注意同批 `filesink` 交错 A/B 的 fps 噪声（三轮 62.97–72.51）大于该收益量级，
端到端 fps 增益需在板端负载稳定时复测。

#### 目标表面 CPU 映射缓存：无可测收益，已回退（含方法学结论）

按 backing 身份缓存 CPU 映射（8 项、保留 dup fd）确实把 `mmap` 从每 150 帧 201 次降到 57 次
（63.5→1.4 ms）、`munmap` 351→207 次，矩阵像素回归也全过；但端到端**没有可测收益**：

| 口径 | 先跑 | 后跑 | 结论 |
| --- | ---: | ---: | --- |
| H.264 顺序（A→B） | 11.348 ms/帧 | 9.245 ms/帧 | B 快 18.5% |
| H.264 倒序（B→A） | 14.978 ms/帧 | 14.301 ms/帧 | B 慢 4.7% |
| VP8 顺序（A→B） | 12.380 ms/帧 | 14.211 ms/帧 | B 慢 14.8% |
| VP8 倒序（B→A） | 12.905 ms/帧 | 13.678 ms/帧 | B 快 5.5% |
| HEVC Main10 I/P 顺序（A→B） | 27.492 ms/帧 | 27.088 ms/帧 | B 快 1.5% |

即**同一批内先跑的一侧系统性更慢**（首跑惩罚：新包暂存后的注册表扫描、页缓存与 CMA 预热），
顺序 A/B 的方向由顺序决定而非改动本身。按「无可测收益即收口」回退。

**方法学结论：本板比较必须逐轮交错。** 用该方法复核空轮询改动（AVC 1080p60，同批三轮）：
A=`87f966dc…` 56.45／56.03／56.12 fps，B=`7eeccbd9…` 71.42／64.30／63.40 fps，
**+14.6%** 且三轮无重叠；HEVC Main10 I/P 交错口径为 33.72 → 36.00 fps（+6.8%）。

#### `vaEndPicture` 的驱动侧三段计时与剩余归因

`cc_stream_submit_spans` 内加环境门控计时（`LIBVA_CEDARC_DECODE_PHASES=1`，默认关闭，
补丁保留在 `.qa/avc-1080p60-dmabuf-export/backup/cedar_decoder_stream.rs.with-phases`），
与 `LD_AUDIT` 探针同轮对照（AVC 1080p60，`vah264dec` + `fakesink`，150 帧）：

| 项 | 每帧 |
| --- | ---: |
| 驱动提交合计（`cc_stream_submit`） | 9.940 ms |
| ├ 装配（入口→首次 `VideoEngineDecode`） | 1.407 ms |
| ├ 解码循环（SDK 调用＋轮询＋VE 等待） | 7.571 ms |
| └ 尾部（`revoke`＋显示排空＋`reap_slots`） | 0.962 ms |
| `vaEndPicture` 内、提交之外 | 0.680 ms |
| 相邻 End 间隙（客户端） | 4.533 ms |

即驱动自身在 `vaEndPicture` 内的未归因开销已降到约 0.7 ms/帧（占 span 4.5%）；提交内部
几乎全部是 VE 等待（6.47 ms）、IOVA `get`/`free`（1.41 ms，SDK 要求每 AU 一次）、空轮询
（0.71 ms）与 `mmap`/`munmap`（0.82 ms）。AVC 1080p60 解码路径在现有 SDK 约束下已接近
下限，与原装 OMX 的剩余差距主要来自串行化（VE 等待无法与客户端工作重叠）。

#### 空轮询收益在剩余工况的交错复核

同 boot（`5dfa51f9…`）逐轮交错各三轮，A=`87f966dc…`（无轮询改动）、B=`7eeccbd9…`
（250 µs×8），`fpsdisplaysink(video-sink=filesink /dev/null)`：

| 工况 | A 中位 fps | B 中位 fps | 变化 |
| --- | ---: | ---: | ---: |
| AVC High 1080p60 | 56.12 | **64.30** | **+14.6%** |
| HEVC Main10 I/P UHD60 | 33.72 | **36.00** | **+6.8%** |
| HEVC Main10（A1／含 B 帧）UHD60 | 34.43 | 34.30 | −0.4%（无效果） |
| MJPEG 1080p60 | 62.98 | 62.57 | −0.7%（无效果） |
| VP8 v0 1080p60 | 81.17 | 80.90 | −0.3%（无效果） |
| VP9 P2 UHD60 | — | — | 最小客户端协商失败（0 帧），未取数 |

即收益只出现在「提交后先 `NO_BITSTREAM`、随后短期内完成」的路径：AVC 与 HEVC Main10 I/P。
HEVC A1／B 帧路径已有首调 125 µs 等待与切片借用，2 ms 过冲占比可忽略。VP9 P2 在本最小
客户端下协商失败（文档记录该工况需 `-nofind_stream_info -threads:v 1` 一类的输入约束），
未取得数据，不代表驱动回归。

#### VP9 P2 在最小客户端下的协商失败（非驱动回归）

`.qa/avc-1080p60-dmabuf-export/` 的最小客户端对 `vp9-p2-default.ivf` 使用
`filesrc ! ivfparse ! capsfilter caps=video/x-vp9 ! vavp9dec`（与清单同一 caps）时，
`ivfparse` 报 `streaming stopped, reason not-negotiated`；`LD_AUDIT` 显示 `va_init` 与
`va_context` 已发生但没有 `va_begin`，即失败在解析器到解码器的协商阶段，两个包一致。
矩阵管线对同一工况可完成 120/120，因此这是最小客户端的协商差异，不是驱动回归；
VP9 P2 的空轮询收益需改用矩阵管线（逐轮交错）取得，尚未取数。

#### VP9 P2 的矩阵管线 A/B/B/A

最小客户端协商失败后改用矩阵管线（私有 GstVA 插件），为抵消首跑惩罚采用 A/B/B/A
平衡设计，`vavp9dec` 各三轮 `wall_fps`：

| 批 | 臂 | 三轮 fps | 中位 |
| --- | --- | --- | ---: |
| 1 | A=`87f966dc…` | 38.13／38.32／38.19 | 38.19 |
| 2 | B=`7eeccbd9…` | 38.11／37.69／37.70 | 37.70 |
| 3 | B=`7eeccbd9…` | 37.57／38.91／38.84 | 38.84 |
| 4 | A=`87f966dc…` | 38.00／37.68／37.70 | 37.70 |

A 均值 37.95、B 均值 38.27（+0.8%），全部落在 37.57–38.91，**无可测收益**。至此空轮询
收益图景完整：AVC High 1080p60 +14.6%、HEVC Main10 I/P +6.8%，HEVC Main10 A1／B 帧
−0.4%、MJPEG −0.7%、VP8 −0.3%、VP9 P2 +0.8%，即只有「提交后先 `NO_BITSTREAM` 且随后
短期内完成」的路径受益。证据见 `.qa/avc-1080p60-dmabuf-export/matrix-vp9-{1,2,3,4}/`。

#### 当前 boot 的 VA vs OMX 复测与 HEVC Main10 的原版 GstVA 缺口（2026-12-07）

采用包 `de4494bc…`（本轮仅含 JPEG 编码侧三项改动）、boot `5dfa51f9…`、kernel
`6.6.98-23+implicit1-aw2511`，`tests/a733_gst_matrix.py --run --case avc-high-1080p60
--case hevc-main10-ip`（`--deb` 暂存整包，脚本自持 `/tmp/opencode/remote-192.168.2.163` 锁；
证据 `.qa/avc-high-1080p60-remeasure/matrix-4/`）：

| 工况 | 原装 OMX | GStreamer VA-API |
| --- | --- | --- |
| AVC High 1080p60（150 帧） | `omxh264dec` 150/150、可见像素 150/150，中位／最慢 **79.708／77.957 fps** | `vah264dec` 150/150、可见像素 150/150、pixel_ok，中位／最慢 **60.413／60.324 fps**；`vaapih264dec` 0/150（`vaCreateImage` UNIMPLEMENTED，未装私有插件） |
| HEVC Main10 I/P UHD60（120 帧） | `omxhevcvideodec` 120/120、3840×2160、高 8 位像素 120/120，中位／最慢 **30.087／29.758 fps**（像素哈希与参考 0/120 匹配，标记 DIAG，`pixel_followup_ok`） | `vah265dec` **0/120 帧**，`vaCreateConfig` → **`UNSUPPORTED_RT_FORMAT`**；`vaapih265dec` 0/120、自然 EOS |

**AVC 差距**：VA 比 OMX 低 24.2%（60.413 对 79.708 fps，差 19.3 fps）。

**HEVC Main10 的原版 GstVA 缺口（功能，非吞吐）**：`src/va_caps.rs` 的
`cc_rs_caps_config_attrs` 对所有 profile 只上报 `RT_FORMAT = YUV420`，而
`cc_rs_caps_config_rate_control` 对任何 `RT_FORMAT != YUV420` 直接返回 `14`
（`VA_STATUS_ERROR_UNSUPPORTED_RT_FORMAT`）。原版 FFmpeg 会协商到 NV12（8-bit）因此可用，
原版 GstVA 的 `vah265dec` 对 Main10 请求 10-bit RT format 即被拒。此前 Main10 的验收
用的是**私有 GstVA 兼容构建**，不能代表标准客户端。

**处置边界**：项目合同是「真 10-bit 是输入要求；可导出同一对象的全尺寸高 8 位 NV12，
不要求 P010」。因此要么实现真正的 10-bit 表面（P010/10-bit 输出，属新能力，需完整验证），
要么维持拒绝并把「原版 GstVA 不能用 Main10」记为已知限制——**不能**在接受 10-bit RT format
后仍交 8-bit NV12 表面，那会与客户端对格式的预期不符（AGENTS：无法确认能力时拒绝，不扩报）。

#### 解码侧配对：采用包未影响解码（同 boot）

同一 boot `5dfa51f9…`、同一用例 `avc-high-1080p60`、同一脚本，两次批次只换 `--deb`：

| 包 | OMX 中位／最慢 | VA `vah264dec` 中位／最慢 |
| --- | ---: | ---: |
| 基线 `7eeccbd9…`（`matrix-5-baseline`） | 79.749／77.603 | 61.740／60.568 |
| 采用 `de4494bc…`（`matrix-4`） | 79.708／77.957 | 60.413／60.324 |
| 差 | −0.05% | −2.1%（三轮区间重叠） |

OMX 对照仅差 0.05%，说明两次批次环境等价；VA 的三轮区间互相重叠（基线 60.568–61.799，
采用 60.324–61.769），且本轮源码改动全部位于编码路径（`submit_held` 的 JPEG key 门控、
JPEG 熵扫描、`cc_encode_submit_owned`），**解码无回归**。当前 boot 上 VA 解码约
60–62 fps，OMX 约 79.7 fps，差约 23–24%。注：文档里同 boot 早先记录的 `7eeccbd9…`
VA 64.30／63.40 fps 高于本次基线实测约 4%，属批次间波动，不作为回归依据。

#### 归因边界：官方 FFmpeg 客户端下的解码吞吐（同 boot、同片源）

采用包 `de4494bc…`、boot `5dfa51f9…`、`samples/a733/avc-high-1080p60.mp4`（150 帧，SHA
`e0df96e1…`），按 AGENTS 口径用板上未修改的 `/usr/bin/ffmpeg`
`-hwaccel vaapi -hwaccel_device /dev/dri/renderD128 -hwaccel_output_format vaapi -i … -c:v
wrapped_avframe -f null -`，无 trace／显示／帧限，进程启动到退出计时，片源先整读预热
（`.qa/avc-1080p60-dmabuf-export/run-decode-throughput.sh`）：

| 轮 | 耗时 | fps |
| --- | ---: | ---: |
| 1 | 2,107 ms | 71.191 |
| 2 | 2,069 ms | 72.499 |
| 3 | 2,113 ms | 70.989 |

中位／最慢 **71.191／70.989 fps**。同 boot 的矩阵口径为 GstVA `vah264dec` 60.413／60.324 fps、
GstVA `omxh264dec` 79.708／77.957 fps。

**读法（不折算倍速）**：三者的客户端、sink 与计时边界不同，不能相除成倍速。可确认的是
驱动在该片源上用官方客户端能维持约 71 fps，因此 GstVA 路径里 VA 相对 OMX 的差距
（60.4 对 79.7）有相当部分来自 GStreamer 管线侧而非驱动；驱动侧剩余可归因项按既有分账
（VE 等待 55%、IOVA 12.3% 已被 SDK 阻断、轮询 6.8% 已优化、mmap 5.6% 已试并回退、
未归因约 4.5%）已基本用尽。

#### 决定：HEVC Main10 对原版 GstVA 维持拒绝（记为已知限制）

2026-12-07 用户决定：驱动继续只上报 `RT_FORMAT = YUV420`，不实现 10-bit 表面，把
「原版 GstVA 的 `vah265dec` 对 HEVC Main10 在 `vaCreateConfig` 被拒（`UNSUPPORTED_RT_FORMAT`，
0/120 帧）」记为已知限制。理由：项目合同不要求 P010；接受 10-bit RT format 却交付 8-bit
NV12 表面会与客户端格式预期不符；实现真 10-bit 表面属新能力，需完整验证后再议。
原版 FFmpeg 协商到 NV12 的 Main10 路径与私有 GstVA 构建（含输出格式选择补丁）的既有验收
不受影响。证据见 `.qa/avc-high-1080p60-remeasure/matrix-4/`。

#### 内存路径对照：VAMemory 约束不是 VA↔OMX 差距的原因（2026-12-07）

矩阵对 `native_layout` 用例的 VA 行强制 `require_va_memory=True`（`a733_gst_matrix.py` 约
107–110 行；`a733_gst_board.py` 校验 sink 上必须是单个 VAMemory），因此既有 60.4 fps 是
VAMemory 路径。为量化该约束的影响，给 harness 加了两个**默认行为不变**的 opt-in 开关
（`--va-memory {required,allowed}`、`--va-sink-caps <caps>`；`a733_gst_pipeline.py` 在
`row["sink_caps"]` 存在时于解码输出插入 capsfilter；默认 plan 与默认管线字符串已验证不变），
在同 boot `5dfa51f9…`、采用包 `de4494bc…`、`--case avc-high-1080p60` 下实测：

| 变体 | VA 协商到的 caps | VA 中位／最慢 fps | OMX 中位／最慢 fps |
| --- | --- | ---: | ---: |
| 默认（`require_va_memory=True`），`matrix-4` | NV12 | 60.413／60.324 | 79.708／77.957 |
| A：`--va-memory allowed`（不加 caps），`matrix-6` | NV12（仍协商到 VAMemory） | 61.768／61.665 | 79.959／77.958 |
| B：`--va-memory allowed --va-sink-caps video/x-raw(memory:DMABuf),format=DMA_DRM,drm-format=NV12`，`matrix-7` | **DMA_DRM** | 61.548／60.416 | 79.820／77.428 |

三行全部 150/150 帧、可见像素 150/150。**B 证明原版 GstVA 的 DMABuf 路径在本 boot 上端到端
可用，含像素探针读回**（本会话早先的 `vaExportSurfaceHandle` 标准访问位改动的延续验证）。

**结论**：VAMemory 约束**不是** VA↔OMX 差距的原因——强制 DMABuf 后 VA 吞吐与 VAMemory 路径
在噪声内相同（60.4–61.8 fps），而 OMX 仍约 79.8 fps（差约 23%）。该差距应归因于**解码器
路径**（本驱动 + GstVA 的 VA 接入）相对 OMX 解码器，而非 sink 内存类型；同一 harness 下
OMX 与 VA 的客户端、sink、计时边界一致，这一对可比。

另：官方客户端（原版 FFmpeg `wrapped_avframe -f null`）在同片源同 boot 为
**71.191／70.989 fps**，高于 GstVA 路径约 10 fps，说明驱动核心能更快；但 FFmpeg 与 GstVA
的客户端与计时边界不同，不折算倍速，GstVA 侧额外开销（VA 接入、VideoMeta 分配探针等）在
进一步仪器化前不能归因给驱动。

#### 功能覆盖缺口审计与 MPEG‑2 Main 上报的负结果（2026-12-07）

审计结论（标准 VA-API 内、本仓库可控）：

| 缺口 | 状态 | 可实现性 |
| --- | --- | --- |
| H.264 High 10 解码 | `src/` 内没有此 profile 的解码路径。split‑10 支持仅限 VP9 P2 和 HEVC Main10 | 原生 CedarC 与 OMX 均未获得正确输出，详见[能力缺口](CAPABILITY-GAPS.md) |
| MPEG‑2 Main 上报 | 转译与 `codec()` 已支持 Main，缺 caps 上报 | **已实测不可用并回退**（见下） |
| H.263 Baseline | 文档已定因：标准接口内取不到所需原始头前 6–7 字节 | 标准 VA-API 内**不可实现** |
| MPEG‑1／AVS／AVS2／VC‑1／VP6／Sorenson | 无 VA profile、无目标片源或元素未注册 | 超出范围 |

**MPEG‑2 Main 负结果**：在 `LIBVA_CEDARC_MPEG2=1` 门控内加报 `VAProfileMPEG2Main`（尺寸沿用
704×576）后，用板上未修改的 FFmpeg 7.1.5 测 704×576 样片：Main 与 Simple **同样失败**——
多帧流 `vaEndPicture` → `18 (invalid parameter)`；单 I 帧在转系统内存时
`vaCreateImage` → `20 (not implemented)`。即失败与 profile 无关，是 MPEG‑2 解码路径对标准
客户端的通用限制。上报改动已回退（`PROFILES` 仍只含 `MPEG2_SIMPLE`、`CC_CAP_MAX_PROFILES=13`），
宿主检查复核通过（`rust-check-submit`+`rust-check-encode` rc=0，完整 `cargo test --lib` 45 passed）。
诊断包 `.qa/avc-1080p60-dmabuf-export/mpeg2-main.deb` 仅用于该实验。

#### MPEG‑2 解码失败的确切门控（2026-12-07 诊断）

板测（`LIBVA_CEDARC_MPEG2=1`，原版 FFmpeg 7.1.5，704×576 软件编码样片）Main 与 Simple 表现
一致，两处失败都定位到**本驱动的策略门控**，不是 SDK 限制：

1. **多帧流 → `vaEndPicture` 失败**：`src/cedar_decoder_stream.rs:1545-1548`
   ```rust
   let mpeg_intra = (*s).codec == CC_CODEC_MPEG2;
   if mpeg_intra && !self_contained_mpeg2_i(data_bytes) { return -1; }
   ```
   `self_contained_mpeg2_i`（同文件 1197 行起）只接受「序列头 0xb3 → I 图像头
   （`picture_coding_type == 1`）→ slice 0x01..0xaf」的**自包含 I 图像**，遇到第二个序列头或
   任何 P/B 立即返回 false，`-1` 映射为 `VA_STATUS_ERROR_INVALID_PARAMETER (18)`。
   另有一条尺寸门控：`codec == CC_CODEC_MPEG2 && ((w | h) & 31 != 0 || w > 704 || h > 576)`
   （同文件 726 行），即 32 对齐且 ≤704×576。
2. **单 I 帧转系统内存 → 20**：`src/va_driver/upload.rs:330-356` 的只读回读资格列表只含
   `VAProfileH264High | VAProfileJPEGBaseline | VAProfileVP8Version0_3 | VAProfileHEVCMain |
   VAProfileHEVCMain10 | VAProfileVP9Profile2`（外加 MPEG‑4 特例），**MPEG‑2 不在其中**，
   于是落到 `else { return UNIMPLEMENTED; }`——即解码本身成功，但 `vaDeriveImage`/
   `vaCreateImage` 不可用，标准客户端无法把表面取回系统内存。

**可行性判断**：让标准客户端真正可用需要**帧间参考支持**（当前后端按「每图像 reset/drain」
的 independent‑I 模式工作，因为 `vaEndPicture` 不表示真实 EOS），属较大改动＋完整验证；
单独补回读资格只对「独立 I 图像」流有意义（真实 MPEG‑2 视频是 I/P/B），价值有限。因此
MPEG‑2 维持显式 opt-in，不作为通用 VLD 路径承诺。

#### H.264 High 10：只读布局调查（2026-12-07）

`src/` 内**没有**任何 High10 解码路径；已验证的 split‑10 模板
（`cedar_decoder_stream.rs:146-195` 的 `split10_layout`／`split10_bound_layout`）只覆盖
`vp9_p2 || hevc_main10`，且要求 `ePixelFormat == PIXEL_FORMAT_NV12`、
`b10BitPicFlag == 1`、`nLower2BitBuf{Size,Offset,Stride}` 与 `nBufSize == CC_VP9_P2_SPLIT_END`
等 VP9 P2 常量。

历史证据（`docs/OMX-DECODE-HISTORY.md:13`、`:48`、`:187`；`docs/CAPABILITIES.md:10`）：

- 原生/OMX 侧 AVC 10-bit 4K@30 产出 **3840×2176 YV12 + CropMeta 3840×2160**，自然 EOS 时
  **59/60**（缺最后一帧）；旧 VA 元素两路（YV12／NV12）也各实回裁剪 3840×2160、**59/60**；
- **两路像素抽样均失败**——与软件 `>>2` 不符，亮度样点与 YV12 失配一致；
- 私有离线转译已达成 60/60 VCL 与严格软解 10-bit 显示序 SHA 一致，但「尚无 VA 出图」；
- 近期 `vah264dec` 对该 UHD High 10 流是「输入 caps 不匹配，0/60」。

**结论**：High10 的阻塞点是**输出布局／高位提取规则**，且该问题在**厂商 OMX 路径上同样存在**
（不是我们驱动的实现问题）。要评估工作量需先做一次**原生 SDK 布局探针**（不经 VA 驱动：
喂 High10 流给原生解码器，导出 `VideoPicture` 描述符与样点数据，确定 10-bit 的实际打包与
低位平面位置），再决定能否复用 VP9 P2／HEVC Main10 的「同对象高 8 位只读视图」方案。

#### H.264 High 10 原生布局探针：第四种配置仍为 0 图（2026-12-07）

`avc-high10-packetized`（单变量：`VConfig.commonConfigFlag = IS_MIRACAST_STREAM`，即生产 H.264
的分包模式）在本 boot `5dfa51f9…` 上板一次：13 项 SHA 全 OK、插件来自私有 namespace
（`no_system_fallback=1`）、60 个 AU 全部提交，但

```
ERROR : cedarc <H264CheckNewFrame:2047>: here1: the first slice of the frame is not 0
summary input_profile=avc_high10 au=60 completed_statuses=0 shown=0 returned=0
        fbm_requests=2 fbm_returns=2 observed_pools=1 destroys=1
        split_same_fd=0 nv12_no_lower=0 result=fail
sbm_request_retries=69  terminal_status=5 (NO_BITSTREAM)
```

至此**四种配置全部 0 完成／0 显示**：2 MiB VBV（`avc-high10-native-hil`）、SDK 默认 VBV
（`avc-high10-native-default-vbv-hil`，SBM 重试 0）、dispatch‑diag 基线、以及本次 packetized。
输入侧已独立核验：60 个 AU、字节总和 13,648,191 与文件一致、每 AU 恰好一个 slice 且
`first_mb_in_slice == 0`；提交语义与本仓库 Rust 驱动已验的 `queue_au`（环回也单次
`pData`+`nLength` 提交）一致。

**结论**：布局探针被阻塞在**原生 H.264 主路对该 High10 流的解码能力**（SDK 在
`H264CheckNewFrame` 拒绝），不是探针的背压／分包问题，也不是我们驱动的几何或 caps。因此
`VideoPicture` 描述符（NV12 vs split‑10、步幅／偏移、crop、单对象 DMA‑BUF）**仍未知**；
厂商侧已知能解 High10 的只有 OMX（59/60，输出 YV12 3840×2176 + CropMeta，历史像素抽样与
软件 `>>2` 不符）。要继续只能换一条能真正出图的路（例如读 OMX 输出缓冲来确定 10-bit 实际
打包），不再盲切 `VConfig`。证据见 `.qa/avc-high10-packetized-hil.20261207/`。

#### H.264 High 10：OMX 输出样点证实解码内容无效（2026-12-07，VLD 维持不开放）

在上一条「原生布局探针四种配置全部 0 图」之后，改用**唯一能出图的 OMX 路径**取真实输出样点
（完整 60 帧片源，矩阵同款 OMX 环境：私有 `gstomx.conf`＋私有 registry）：

| 项 | 结果 |
| --- | --- |
| OMX 输出缓冲 | 59 × 12,533,760 B（3840×2176 YV12），rc=0，与历史 59/60 一致 |
| `H264CheckNewFrame: first slice of the frame is not 0` | **38 次** |
| 参考帧（软件 `yuv420p10le`） | 正常（第 0 帧 min 163／max 843／mean 509.4／distinct 211） |
| 输出 Y 前 64 行 255 饱和占比 | 第 0 帧 **94.7%**、第 30 帧 **90.8%** |
| 与 `hi8`／`hi8_round`／`low8`／`full255` 的匹配率 | 全部 **0.000**，平均绝对差约 124–133 |
| 16-bit 解释、V/U（YV12 与 NV12 顺序） | 同样 0 匹配 |

**结论**：OMX 虽交付 59 个缓冲，但内容与软件参考无关联且大面积饱和，并伴随 38 次与原生主路
相同的 `H264CheckNewFrame` 拒绝——**本 SDK 在本板上对 High10 的解码输出本身无效**。历史记录
「两路像素抽样均失败」由此得到解释。因此 High10 的 split‑10／高 8 位布局问题不再是可推进项：
不存在可据以实现「同对象高 8 位只读视图」的有效输出，**VLD 维持不开放**，也不再投入布局工作。
证据见 `.qa/avc-high10-omx-layout-20261207/verified.txt`。

#### 内核更新期间的解码数值与「快 boot」现象（2026-12-07）

同用例 `avc-high-1080p60`（150 帧）在三个 boot 上的矩阵结果（均 150/150、可见像素 150/150、pixel_ok）：

| boot | kernel | OMX 中位／最慢 | VA `vah264dec` 中位／最慢 | VA 相对 OMX |
| --- | --- | ---: | ---: | ---: |
| `5dfa51f9…`（长跑 6.75 h） | `6.6.98-23+implicit1-aw2511` | 79.708／77.957 | 60.413／60.324 | −24.2% |
| `36e52123…`（重启后，旧内核） | `6.6.98-23+implicit1-aw2511` | **87.157／87.109** | **76.047／74.081** | −12.7% |
| `c94da7a6…`（**新内核**） | `6.6.98-23+implicit1+syncdedup1-aw2511` | 79.820／77.542 | 61.778／61.747 | −22.6% |

**读法**：`36e52123…` 那一轮的「快值」并非内核效果（其内核字符串与长跑 boot 相同），而是**该 boot
的环境状态**；新内核 boot 回到长期基线（OMX ≈79.8、VA ≈61.8）。因此目前**没有证据表明新内核引入
解码回归**，但也没有证据表明它带来提升；跨 boot 的数值不可直接相减成倍速。

**GstVA 分配探针归因（部分完成）**：用 `gst-launch` 直跑 `vah264dec`＋`fakesink`（**不含**矩阵的
VideoMeta 分配探针），在 boot `b8eb47fc…`（旧内核）上 default 变体三轮 36.657／66.519／63.105 fps
（首轮冷启动）。与同口径矩阵 VA 行（61.8 fps）相比**没有显著差异**，说明 VideoMeta 分配探针**不是**
此前「GstVA 60 vs 官方 FFmpeg 71」差距的来源——该差距是在**不同 boot** 上测得的，不能作为结构性
开销结论。`dmabuf` 变体因板端再次重启未执行；官方 FFmpeg 客户端也需在同一 boot 重测才能对比。

#### GstVA 归因收口（同 boot，2026-12-07）

链-4（`.qa/avc-1080p60-dmabuf-export/post-reboot-20261207-035609/`）与随后的单独补跑
（`.qa/avc-1080p60-dmabuf-export/gstva-tp-3/`）都在**同一 boot** `b8eb47fc…`／kernel
`6.6.98-23+implicit1-aw2511` 上，因此可横向比较：

| 口径 | 中位／最慢或三轮 fps |
| --- | ---: |
| 矩阵 VA 行（`fpsdisplaysink` ＋ VideoMeta 分配探针 ＋ `require_va_memory`） | **61.804／61.776** |
| 矩阵 VA 行（显式 `memory:DMABuf`，`matrix-7`） | 61.548／60.416 |
| `gst-launch` `vah264dec`＋**`fakesink`**、**无分配探针**、default caps | 27.017（冷）／**59.690**／**64.350** |
| `gst-launch` 同上但显式 `memory:DMABuf` | **3 轮全部 rc=1**：`reason not-negotiated (-4)`／`pipeline doesn't want to preroll`／`no valid frames found` |
| 官方客户端（原版 FFmpeg `wrapped_avframe -f null`，同 boot） | 69.897／**71.874**／74.479 |
| 矩阵 OMX 行（同 boot） | 79.810／77.739 |

**结论**

1. **VideoMeta 分配探针不是开销来源**：去掉探针（`fakesink` default）约 59.7–64.4 fps，与带探针的
   61.8 fps 无显著差异。
2. **内存路径不是开销来源**：VAMemory（61.8）与 DMABuf（61.5）在矩阵里同口径无差异。
3. **`fakesink` + 显式 DMABuf 不可用**：`fakesink` 不接受 DMABuf caps（协商失败），属 sink 能力
   问题，不是驱动问题；DMABuf 的有效测量仍以矩阵（`fpsdisplaysink`）为准。
4. **GstVA 仍比官方 FFmpeg 慢约 10–15%（同 boot）**：差距既不来自分配探针也不来自内存路径，
   应归因于 GStreamer 管线／GstVA 的 VA 接入本身（缓冲与线程模型），而非本驱动的可调项。
5. 与 OMX 的差距（61.8 对 79.8，−22.6%）是同 harness 同 boot 的可比对；其中 GstVA 接入开销约占
   10–15 个百分点，其余归解码器路径。

#### 解码吞吐的口径修正与逐帧归因（2026-12-07，同 boot `b8eb47fc…`／旧内核）

此前「官方 FFmpeg 约 71–72 fps 对 OMX 79.8 fps 低约 10%」以及文档里
「驱动侧剩余可归因项按既有分账（VE 等待 55%、IOVA 12.3%、轮询 6.8%、mmap 5.6%、
未归因 4.5%）已基本用尽」都有问题：**那组分账是编码侧的**，解码路径此前没有做过逐帧归因。
本轮用同 boot 的三组测量把口径拆开：

**1) 官方 FFmpeg（`wrapped_avframe -f null`，口径=进程启动计至退出）**

| 帧数 | 中位耗时 | 整段 fps |
| ---: | ---: | ---: |
| 1 | 426 ms | — |
| 15 | 577 ms | 26.00 |
| 30 | 749 ms | 40.05 |
| 60 | 1,097 ms | 54.69 |
| 150 | 2,103 ms | **71.33** |

最小二乘拟合：**启动 ≈ 412.8 ms，稳态 ≈ 11.281 ms/帧 → 稳态 88.64 fps**；150 帧窗口里
**启动占 19.6%**。所以「约 71 fps」里近两成是进程启动，稳态实际是 88.6 fps。
（`.qa/avc-1080p60-dmabuf-export/run-decode-startup.sh`、`decode-startup-1/`）

**2) 矩阵同 harness 的稳态（`fpsdisplaysink` 每 500 ms 信号的末个区间 `fps`）**

矩阵报告的 `wall_fps`（OMX 79.810／77.739、VA 61.804／61.776）是**整段墙钟**（含管线建立、
VideoMeta 探针与 470 MB `filesink` 落盘）。链-4 矩阵日志里已有信号序列，直接取稳态：

| 口径 | OMX | VA |
| --- | ---: | ---: |
| 报告 `wall_fps` | 79.810／77.739 | 61.804／61.776 |
| **稳态区间 `fps`** | **121.973／118.947／119.221** | **77.540／77.605／76.463** |

去掉固定开销后 **VA 稳态比 OMX 慢约 36%（约 12.9 对 8.3 ms/帧）**，比墙钟口径的 −22.6% **更大**——
固定成本只是稀释了差距。两者仍是同 harness 同 sink 的可比对。

**3) GstVA 最小管线（`fakesink`，无分配探针、无 filesink）**：`-frames` 等价的
`num-buffers` 扫描给出 **启动 ≈ 181 ms、稳态 ≈ 14.604 ms/帧（68.47 fps）**。
与官方 FFmpeg 稳态 11.281 ms/帧相比，**GstVA 接入在稳态下就慢约 29%（约 3.3 ms/帧）**，
远大于此前按整段墙钟估的「10–15%」。

**4) 稳态 CPU 归因（`perf record -D 900`，跳过启动；adopted 包 `de4494bc…`）**

整段 `perf stat` 三轮：wall 2,211／2,165／2,126 ms，**task-clock 仅 1,258／1,257／1,230 ms
（0.59–0.60 CPU）** → 进程**不是 CPU-bound**，约 42% 墙钟在等待（VE／FBM）。

稳态按 DSO：驱动 `cedarc_rs_drv_video.so` **33.24%**、`libsbm.so` 22.41%（`searchStartCode`
单符号 21.08%）、`libc` 21.18%、`ld-linux` 6.47%、`libavcodec` 6.33%、`libvdecoder` 3.03%
（`RequestVideoStreamBuffer`）、`libva` 1.77%、`libVE` 1.05%、`libawh264` 0.81%。
用该包 build-id 对应的 dbgsym 解析驱动热点：
**`cedarc_va_rs::h264::Reader::byte`（多个偏移合计约 15%）** 与
**`cedarc_va_rs::h264::va::dispatch`（约 9%）**。

**结论**：解码侧最大的一块驱动可控 CPU 是**我们自己的 H.264 AU 解析**——
`make_au` 对每个 slice 在解析完 slice 头后，用 `Reader::byte()` 把该 NAL 的**全部剩余负载**
逐字节走一遍（防竞争码校验 + 计数）。1080p60 High 每帧负载上百 KB，且位于解码提交关键路径。

#### 改动：H.264 AU 尾部遍历的字级跳过（已实现，2026-12-07）

`src/h264.rs` 新增 `Reader::skip_plain()`：尾部遍历中，**不含 0 字节的 8 字节字**整体跳过
（防竞争码序列需要两个 0 字节，这样的字必然逐字节原样返回且 `zeros` 保持 0），每跳过一个字
等效替换 8 次 `byte()` 调用。入口 `zeros == 2` 时必须先走一次字节路径（下一个字节即使非零
也会被检查），已在实现中作为前置条件。

**等价性证据**：`h264::tests::plain_word_skip_matches_the_byte_walk`——1500 组随机缓冲
（含不同 0 密度、显式 `00 00 0x` 三元组、末尾 0／`00` 边界）× 起始位置 × `zeros`{0,1,2} ×
`terminal` × `left`，逐项断言 `err`／`pos`／`zeros`／末字节／比特计数与逐字节路径完全相同。
**首版实现被该用例抓到 `zeros == 2` 入口的语义差异并已修正**（否则会漏检非法防竞争码）。

**离线门禁**（容器）：`make rust-check-submit rust-check-encode` rc=0；完整 `cargo test --lib`
**47 passed / 0 failed**。**宿主 H.264 码流通道**（容器构建 `libcodecs.so` + 宿主 ffmpeg）：
6 组 POC／档次各 **27 个 VCL 逐字节一致**、9 帧显示序哈希匹配。

候选包：`libva-cedarc_0.1.0-16~avcskip1_arm64.deb`
（`.qa/avc-1080p60-dmabuf-export/avc-parse-skip.deb`，419,212 B，SHA `08c8ac46e6974279`）。
板测结果见下节。

#### 候选包板测结果（同 boot `b8eb47fc…`／旧内核，包 `08c8ac46…`）

| 口径 | 基线（adopted `de4494bc…`） | 候选（`~avcskip1`） | 变化 |
| --- | ---: | ---: | ---: |
| 官方 FFmpeg `wrapped_avframe -f null` 三轮 | 69.897／**71.874**／74.479 | 75.339／**76.220**／77.042 | 中位 **+6.0%** |
| 帧数扫描拟合：稳态每帧 | 11.281 ms（88.64 fps） | **10.580 ms（94.52 fps）** | **+6.6%** |
| 帧数扫描拟合：启动 | 412.8 ms | 422.5 ms | 噪声内 |
| 矩阵 VA 行墙钟 fps | 61.804／61.776 | 63.053／**63.856**／64.365 | 中位 **+3.3%** |
| 矩阵 VA 行末次 `avgfps` | 81.50／81.01／79.60 | 83.363／83.090／83.402 | +2～5% |
| 矩阵 OMX 行（对照，不经本驱动） | 79.810／77.739 | 79.838／77.867／79.842 | 无变化（符合预期） |
| 稳态 CPU：驱动 `cedarc_rs_drv_video.so` 份额 | **33.24%** | **7.13%** | −26 个百分点 |
| 稳态 CPU：`h264::Reader::byte` | ≈15% | 1.23% | — |

**正确性（矩阵 VA 行）**：150/150 帧 · 1920×1080 · NV12 · 自然 EOS · 写入 470,016,000 B ·
READ 150/150 · PTS 一致 · **可见像素 150/150**；`vaapih264dec` 0/150 为既有预期
（`vaCreateImage UNIMPLEMENTED`）。板端批后 `media_procs=0`、`CmaFree` 54,144 kB，无残留。

**判定：保留该改动**（已合入工作区，未提交）。改动只减少驱动自身的解析 CPU，不改变任何输出
（码流通道逐字节一致），稳态吞吐 +6.6%。

**新的最大 CPU 项**（候选包稳态 profile）：`libsbm.so` 30.44%（`searchStartCode` **25.64%**、
`readByteIdx` 1.94%、`detectWithStartCode` 1.34%）、`libavcodec` 20.91%、`libc` 17.84%、
`libavutil` 12.07%、驱动 7.13%、`libawh264` 6.83%、`libVE` 3.12%。
即解码侧驱动已不再是主要 CPU 消费者；下一步目标是 SDK 的 **start-code 扫描**（取决于我们如何喂数据）。

#### 码流格式决定 SDK 是否扫起始码（HEVC 同 codec A/B）

同一样片 `samples/a733/hevc-main10.mp4`、同一客户端（官方 FFmpeg，`-frames:v 150`）、同一候选包，
只改提交的码流格式：

| 模式 | 稳态 DSO 分布 | `libsbm` / `searchStartCode` |
| --- | --- | --- |
| 默认（length4，长度前缀） | libc 30.97%、libavcodec 30.11%、驱动 14.26%、libavutil 7.29%、libcdc_base 4.47%、libawh265 4.18%、libVE 1.41% | **完全没有出现** |
| `LIBVA_CEDARC_HEVC_IP_LENGTH4=0`（Annex-B） | 该运行未产出可解析样本（rc=1），**未取得对照数据** | — |

对照 Annex-B 的 H.264 稳态：`libsbm.searchStartCode` 占 **25.64%**。
机制：驱动侧**没有任何 SDK 标志**——HEVC 的 length4 只是把每个 NAL 的头从起始码换成 4 字节长度
（`src/hevc.rs: put_header(..., length4)` + `au_output::publish_inner(..., length4)`），
SDK 接受后就不再扫起始码。

#### H.264 长度前缀实验（受开关控制，默认关闭）

`src/h264.rs` 的 `Writer::nal`／`parameters`／`make_au`／`va::dispatch` 增加 `length4` 开关，
`au_output::publish_length4` 对 h264 开放；仅当 `LIBVA_CEDARC_H264_IP_LENGTH4=1` 时启用
（进程内 `OnceLock` 读一次）。**默认 Annex-B 契约不变**。

**离线证据**：
- `h264::framing_tests::length4_framing_keeps_the_nal_bytes`：两种 framing 的 NAL 字节完全相同，
  只有 4 字节前缀被替换为长度。
- 完整 `cargo test --lib` **48 passed / 0 failed**。
- 宿主 h264 码流通道（默认路径）仍 6 组 POC／档次各 **27 VCL 逐字节一致** + 9 帧显示序哈希匹配。

**板端 A/B 判定标准**（`.qa/avc-1080p60-dmabuf-export/avc-len4x-ab-1/`，候选包 `b9b07d68…`）：
默认 vs `LIBVA_CEDARC_H264_IP_LENGTH4=1`，各取吞吐 3 轮、逐帧 MD5（`hwdownload,format=nv12` →
`framemd5`）与稳态 profile。**只有逐帧 MD5 与默认模式完全一致、且 `searchStartCode` 消失才算成立**；
任何解码错误或哈希差异即记为负结果并回退该实验开关。

#### H.264 长度前缀 A/B 实测（同包、同 boot、同一客户端）

包 `b9b07d68…`（`~avclen4x1`），官方 FFmpeg `wrapped_avframe -f null`，3 轮：

| 模式 | 三轮 fps（中位） | 稳态 `libsbm` | 稳态 `searchStartCode` |
| --- | ---: | ---: | ---: |
| Annex-B（默认） | 73.602／75.491／**75.263** | 6.49% | 3.57% |
| `LIBVA_CEDARC_H264_IP_LENGTH4=1` | 79.576／77.399／**77.720**（**+3.3%**） | **1.20%** | 未进 top |

两种模式**都正常解码**（rc=0、150 帧），说明 SDK 接受长度前缀的 H.264 AU。

**等价性校验仍待完成**：本轮尝试用 FFmpeg `hwdownload,format=nv12 → framemd5` 做逐帧比对，
**两种模式同样失败**（`Could not open encoder before EOF`、0 帧），属该下载管线与本驱动不兼容
（`vaCreateImage` 路径为 `UNIMPLEMENTED`），**不是解码失败**。因此改用受认可的矩阵 harness：
临时构建「默认 length4」的验证包 `9c2e1191…`（`~avclen4xd1`，源码已还原为 opt-in），
以矩阵的可见像素与参考 SHA 比对作为等价性门槛（进行中）。

**若门槛通过**：该优化对已验证组合可作为默认（需再覆盖其它 H.264 档次/尺寸）；
**若不通过**：记为负结果并回退该实验开关。两种情况下**默认路径保持 Annex-B**，直到等价性被证明。

#### H.264 长度前缀：等价性门槛通过，保留为 opt-in（2026-12-07）

用「默认 length4」的验证包 `9c2e1191…`（`~avclen4xd1`，源码已还原为 opt-in）跑受认可的矩阵：

| 口径 | Annex-B（同 boot） | 默认 length4 |
| --- | ---: | ---: |
| VA 行帧数／尺寸／格式 | 150/150 · 1920×1080 · NV12 · EOS | **150/150 · 1920×1080 · NV12 · EOS** |
| 写入／READ／PTS | 470,016,000 B · 150/150 · 一致 | **470,016,000 B · 150/150 · 一致** |
| **可见像素（对参考 SHA）** | 150/150 | **150/150** |
| VA 行墙钟 fps（中位／最慢） | 63.856／63.053 | **65.733／65.723**（+2.9%） |
| VA 行末次 `avgfps` | 83.363／83.090／83.402 | **87.463／87.295／87.411**（约 +5%） |

加上官方 FFmpeg 同包 A/B（中位 75.263 → **77.720**，+3.3%；稳态 `libsbm` 6.49% → 1.20%、
`searchStartCode` 不再进 top），**长度前缀在该工况上等价且更快**。

**决定：保留为 opt-in（`LIBVA_CEDARC_H264_IP_LENGTH4=1`），默认仍为 Annex-B。**
理由：清单 `tests/omx-manifests/a733-gst.json` 里可用的 H.264 板端工况只有 `avc-high-1080p60`
一个（`avc-high10` 为 VLD 关闭的既有预期），**覆盖不足以把未验证的档次/尺寸设为默认**；
且默认改为 length4 会使宿主 h264 码流通道（校验 Annex-B AU 逐字节）失效，需另建 length4 通道。
按项目规则「未验证组合一律不上报、试验性路径保持显式 opt-in」处理。

**门禁偶发挂死说明**：一次 `make rust-check-submit` 超时，卡在并发用例
`owned_uhd_encode_releases_lock_for_concurrent_upload_and_guards_inflight_state`（>60 s）；
该用例只对已有 backing 的面做 derive，**不进入上传重试路径**，且成功路径的锁语义与改动前一致。
随后整套 `cargo test --lib` **10/10 次 48 passed**、`make rust-check-submit rust-check-encode` rc=0。

#### 为长度前缀补板端覆盖（2026-12-07）

**新增三个 H.264 工况**（libx264 单线程确定性生成，各 60 帧；参考由软件解码按 harness 的
可见像素哈希约定生成——`SHA256(Y 可见行 ++ UV 可见行按 U,V 交错)`，OMX/VA 两行共用）：

| 工况 | 样片 | 尺寸／档次 |
| --- | --- | --- |
| `avc-main-1080p30` | `avc-main-1080p30.mp4` | 1920×1080 · Main L4.0 |
| `avc-baseline-720p30` | `avc-baseline-720p30.mp4` | 1280×720 · Constrained Baseline L3.1 |
| `avc-high-1080p30-slices4` | `avc-high-1080p30-slices4.mp4` | 1920×1080 · High L4.0 · **4 slice** |

已登记进 `tests/omx-manifests/a733-gst.json`（21 fixtures／30 cases），
`python3 tests/a733_gst_matrix.py --check-fixtures` **rc=0**；生成脚本 `tests/make_visible_reference.py`。

**首轮覆盖结果（默认 length4 包 `9c2e1191…`，回读资格仍只含 High）**

| 工况 | VA 行 | 判定 |
| --- | --- | --- |
| High 1080p30 四片 | 60/60 帧 · EOS · READ 60/60 · PTS 一致 · **可见像素 60/60** | ✅ 多 NAL 的 length4 分帧正确 |
| Main 1080p30 | 60/60 帧 · EOS · PTS 一致，但**写入 0 B／READ 0/60** | ⚠️ 无像素级验证 |
| Constrained Baseline 720p30 | 同上 | ⚠️ 无像素级验证 |

后两项**不是 length4 的问题**：驱动的只读回读资格表（`src/va_driver/upload.rs` 的 `read_only`）
原本只含 `VAProfileH264High`，Main/Baseline 被拒，harness 读不到像素。

**回读资格扩展**：把 `VAProfileH264Main`／`VAProfileH264Baseline`／
`VAProfileH264ConstrainedBaseline` 加入只读回读（`decoded_image_size` 对这些档次是通用路径，
只校验 surface 状态并返回 `b.size`）。容器 `cargo test --lib` **48 passed / 0 failed**。
验证包 `~avclen4xd2`（length4 默认 + 回读扩展）正在跑全部 4 个 AVC 工况
（含既有 `avc-high-1080p60`）以取得像素级等价性。

**宿主 length4 码流通道**：`tests/test_h264.py` 增加 `CC_TEST_H264_LENGTH4=1` 模式
（按 4 字节长度切 AU → 重新包成 Annex-B 后做同样的逐字节与软解像素校验）。
两条通道均 **rc=0**：各 6 组 POC／档次 **27 VCL 逐字节一致** + 9 帧显示序哈希匹配。
至此「默认改 length4 会使宿主通道失效」这一顾虑已消除。

#### 覆盖验证结果：4 个 AVC 工况全部像素级通过（2026-12-07）

验证包 `e8dbdfc8…`（`~avclen4xd2`：length4 默认 + 回读扩展），同 boot `b8eb47fc…`：

| 工况 | VA 行 | 可见像素 | VA 墙钟 fps（中位） | OMX 墙钟 fps（中位） |
| --- | --- | ---: | ---: | ---: |
| AVC High 1080p60 | 150/150 · 1920×1080 · NV12 · EOS · 470,016,000 B · READ 150/150 · PTS 一致 | **150/150** | **65.797** | 79.740 |
| AVC Main 1080p30（含 B 帧） | 60/60 · READ 60/60 · PTS 一致 | **60/60** | **48.746** | 51.116 |
| AVC Constrained Baseline 720p30 | 60/60 · 1280×720 · READ 60/60 · PTS 一致 | **60/60** | **77.540** | 73.096 |
| AVC High 1080p30 四片 | 60/60 · READ 60/60 · PTS 一致 | **60/60** | **47.088** | 50.936 |

- **回读扩展得到验证**：Main／Constrained Baseline 此前 `READ 0/60`，现在 READ 60/60 且可见像素与
  软件参考一致。
- **length4 分帧得到验证**：3 个档次（High／Main／Constrained Baseline）、两种尺寸（1280×720、
  1920×1080）、单片与四片、含 B 帧，共 330 帧像素级一致。
- 仍未验证：**UHD（3840×2160）H.264 解码**——清单里没有该工况。

**下一步**：把默认改为「按已验证尺寸门控」——`LIBVA_CEDARC_H264_IP_LENGTH4` 未设置时，
面积 ≤ 1920×1080 用 length4，更大尺寸保持 Annex-B；`=1`／`=0` 强制。宿主通道同步支持
强制/自动两种模式。改完需再跑一次 4 工况矩阵与两条宿主通道确认。

#### 长度前缀改为「按已验证尺寸门控」的默认（2026-12-07）

`src/h264.rs` 的 `length4_enabled(width, height)`：

- `LIBVA_CEDARC_H264_IP_LENGTH4=1` → 强制 length4；`=0` → 强制 Annex-B；
- **未设置 → 面积 ≤ 1920×1080 用 length4，更大尺寸保持 Annex-B**（UHD H.264 解码尚无板端工况）。

依据：≤1080p 已有 4 个工况、330 帧的像素级等价性（High 单片／High 四片／Main 含 B 帧／
Constrained Baseline 720p），而 UHD 未验证——按「未验证组合不上报、试验性路径显式 opt-in」处理。

**宿主码流通道**（`tests/test_h264.py`）：`CC_TEST_H264_LENGTH4=1`／`=0` 强制对应分帧并同步设置
库的开关；未设置时按 AU 自动判定。三种模式在门控后的树上均 **rc=0**：
各 6 组 POC／档次 **27 VCL 逐字节一致** + 9 帧显示序哈希匹配。

**最终树包**：`~avclen4xg1`（`.qa/avc-1080p60-dmabuf-export/avc-len4x-gated.deb`，
419,344 B，SHA `43e6f67074f29227`）——含解析字级跳过、上传重试、length4 门控默认、
H.264 Main/Baseline/CB 只读回读。板端 4 工况复验进行中（`.qa/.../avc-cov-gated-1/`）。

#### 最终树复验：门控默认成立（2026-12-07）

最终树包 `avc-len4x-gated.deb`（`~avclen4xg1`，SHA `43e6f67074f29227`；含解析字级跳过、
上传重试、length4 门控默认、H.264 Main/Baseline/CB 只读回读）在同 boot `b8eb47fc…` 上复验
4 个 AVC 工况，**全部通过**：

| 工况 | VA 行 | 可见像素 | VA 墙钟 fps（中位／最慢） | OMX 墙钟 fps（中位／最慢） |
| --- | --- | ---: | ---: | ---: |
| AVC High 1080p60 | 150/150 · 1920×1080 · NV12 · EOS · 470,016,000 B · READ 150/150 · PTS 一致 | **150/150** | **65.767／65.268** | 79.940／79.679 |
| AVC Main 1080p30 | 60/60 · READ 60/60 · PTS 一致 | **60/60** | **49.068／47.213** | 51.252／51.207 |
| AVC Constrained Baseline 720p30 | 60/60 · 1280×720 · READ 60/60 · PTS 一致 | **60/60** | **77.117／73.239** | 73.077／72.930 |
| AVC High 1080p30 四片 | 60/60 · READ 60/60 · PTS 一致 | **60/60** | **46.994／46.801** | 51.173／50.958 |

**结论**：≤1920×1080 的 H.264 提交默认使用四字节 NAL 长度（已验证），更大尺寸保持 Annex-B
（UHD 未验证），`LIBVA_CEDARC_H264_IP_LENGTH4=1/0` 可强制。H.264 Main／Baseline／Constrained
Baseline 的只读回读已验证并写入 [CAPABILITIES](../docs/CAPABILITIES.md)。

**同 harness 墙钟对比（本次）**：1080p60 High 仍为 −17.7%（65.767 对 79.940），而 720p30 CB
VA 反而快 5.5%（77.117 对 73.077）、1080p30 Main −4.3%、1080p30 四片 −8.2%。差距集中在
1080p60 高帧率工况；驱动自身稳态 CPU 已降到 7–11%，剩余主要在 SDK 与客户端。

#### 解码侧逐帧分账（2026-12-07，临时 trace，源码已还原）

方法：临时 instrumentation（`LIBVA_CEDARC_DECODE_TRACE=1`），在 `stream_submit_spans` 内分阶段计时并统计
每 AU 的映射操作；测量包 `~dectrace3`（SHA `66fb6b9e…`）仅用于取证，**源码已还原为无 instrumentation**
（`git diff` 中不含 `tr_on`/`TEMPORARY decode accounting`）。

**阶段（1080p60 High，官方 FFmpeg，150 AU）**

| 阶段 | 耗时/AU |
| --- | ---: |
| pre（校验） | 0.003 ms |
| map（`map_target` + 槽位获取） | 1.002 ms |
| queue（SBM 取缓冲＋拷贝＋提交） | 0.328 ms |
| decode（`DecodeVideoStream` 循环，1.95 步、0.95 次空轮询） | 9.380 ms |
| revoke / getput | 0.000 / 0.016 ms |
| tail（`reap_slots` + scope 收尾） | 0.909 ms |

（未加 ops 计时的另一次运行为总 9.732 ms、decode 7.116 ms——trace 自身有开销，量级以阶段为准。）

**每 AU 映射操作**

| 操作 | 次数/AU | 耗时/AU |
| --- | ---: | ---: |
| `fcntl` dup | 1.00 | 0.011 ms |
| `mmap`（约 3.1 MB） | 1.00 | **0.425 ms** |
| IOVA **GET** | 1.00 | **0.531 ms** |
| IOVA **FREE** | 0.99 | **0.717 ms** |
| `munmap` | 0.99 | 0.173 ms |
| `close` | 0.99 | 0.007 ms |
| **合计** | | **1.864 ms/帧** |

阶段与操作互相印证：`map` ≈ dup+mmap+GET，`tail` ≈ FREE+munmap+close。

**结论**：H.264 每个 AU 都做完整的「建立映射 → 拆除映射」。`reap_slots` 只对
HEVC Main8／HEVC `IOVA_ON`／JPEG 保留空闲映射（`hevc_idle_mapping`／`jpeg_idle_mapping`，
都建立在 `returned_idle_mapping` 的「FBM 一致＋`hevc_complete`＋decoder/display 两侧归还＋detached」之上），
H.264 全部落到 `dispose_slot`。**1.86 ms/帧**已超过对 OMX 稳态差（约 3.4 ms/帧）的一半，
是解码侧目前最大的驱动可控项。

**候选改动**：为 H.264 启用空闲映射复用。风险点在 AGENTS 的硬约束——只有证实实际绑定、
SDK 与显示两侧均归还、且同一 backing 才能重用或缓存映射；H.264 路径目前不维护
`hevc_decoder_returned`／`hevc_display_returned`／`slot.fbm`。设计评估进行中，未实施。

#### H.264 空闲映射复用：Phase 0 证据审计与决定（2026-12-07）

**背景**：分账显示 H.264 每帧完整建立/拆除映射（1.864 ms/帧）。`reap_slots` 只对
HEVC Main8／HEVC `IOVA_ON`／JPEG 保留空闲映射。设计评审（oracle）结论：**按当前形态开启属
规则违反**——H.264 路径证明不了 AGENTS 要求的「SDK 侧归还／显示侧归还／池身份固定」：
`hevc_complete` 对 H.264 永远为 false（置位点仅 1710/1780/1808）、`hevc_decoder_returned` 只在
HEVC/JPEG 分支置位、显示侧只做排空（`p == selected` 仅 JPEG 比较）、`hevc_fbm`/`jpeg_fbm` 不为
H.264 pin；`detached` 正是 AGENTS 点名「不算证据」的字段。

**Phase 0 审计**（`LIBVA_CEDARC_H264_IOVA_AUDIT=1`，只记录、不改任何所有权决定；测量包
`b2ea17a8…`，**源码已还原**）。1080p60 High + 官方 FFmpeg，150 AU：

| 指标 | 结果 |
| --- | ---: |
| `binds/au` | 1.00 |
| `fbm_changes` / `fbm_destroying` | **0 / 0**（池身份稳定） |
| SDK 侧归还（本 AU 内命中目标） | **0.64 / AU**；`dec_later=0`（其余在本次运行内从未归还） |
| 显示侧 `get` 非空 / `== selected` / `put` 成功 | 0.99 / 0.65 / 0.99（`put_fail=0`） |
| **两侧证据同 AU 齐备** | **0.64**（`only_dec=0.00`、`only_disp=0.01`、`none=0.35`） |

即**严格谓词在本工况下可满足约 64%**，Phase 1 技术上可行。

**决定：暂不实施 Phase 1（未改动任何映射所有权）。** 依据：

1. **收益有限**：上限约 2.1 ms/帧，但同一驱动、同一套谓词的先例——MPEG‑4 ASP 四槽缓存
   A/B（GET/FREE 300→194、命中率 35%）端到端只 **+2.29%**（101.096→103.639 fps），说明
   「可回收比例 × 单帧映射成本」的估算系统性偏乐观约 2 倍。现实预期 **+3–6% fps**；
   即使把池内约 11 个对象全留住也只有 +10–15% 的可能，**都不足以抹平 1080p60 的 65.8 对 79.7 fps**。
2. **风险与工作量**：Phase 1 需要 pin 池身份＋generation、H.264 的 decoder/display 归还标志、
   完成时的 bound-layout 复核、`check_offset` 纳入、FREE 错误致命化、reset 路径改走
   `reset_bindings`/`drop_idle`、`cc_stream_close` 与 `fbm_destroying` 的 H.264 分支、
   谓词改名等；并需板端矩阵＋强制 reset/GOP 边界＋B 帧＋≥3×300 帧长跑（账本配平、
   `free_errors=0`、VE0/VE2 IRQ、aftermath `refs=0`）全套验证。
3. **主项不在这里**：差距主项仍是 decode 段内的 VE 等待（本会话分账 decode 7.1–9.4 ms／总 9.7–11.6 ms）
   与约 1 次/AU 的空轮询（250 µs）。

**上限说明**：标准 VA-API 合同要求 `vaEndPicture` 同步到当前 AU 的真实 SDK/FBM 完成
（AGENTS「不等下一 AU、不伪造 EOS」），因此每个 AU 只能串行「入队→等 VE→收图」，
无法像 OMX 那样跨帧流水；这为 1080p60 与 OMX 的差距设了结构性上限。

Phase 1 的完整清单与验证要求已记录在案，留待后续按「审计→opt-in→板端矩阵→默认」的顺序推进。

#### 空 SBM 轮询粒度：250 µs → 25 µs（已采纳，2026-12-07）

**背景**：分账显示每个 AU 约 1 次 `NO_BITSTREAM` 轮询；原实现为 8×250 µs（之后回退 2 ms 节奏）。

**就绪分布**（临时 trace，改用 25 µs 轮询，1080p60 High + 官方 FFmpeg，150 AU）：
`empty_hist16 = [4, 143, 2, 0,0,0,0,0,0,0, 1, 0,0,0,0,0]` —— **143/150 个 AU 在第一个 25 µs 内就绪**，
即原 250 µs 步长绝大部分时间在空等。decode 段 7.116 → **6.941 ms**，整轮 1,913 → 1,820 ms。

**交错 A/B**（同 boot `b8eb47fc…`、同片源、官方 FFmpeg `wrapped_avframe -f null`、6 轮逐轮交替）：

| 轮 | a：250 µs（`43e6f670…`） | b：25 µs×80（`74f5421f…`） |
| --- | ---: | ---: |
| 1 | 1,920 ms / 78.125 fps | 1,863 ms / 80.515 fps |
| 2 | 2,337 ms / 64.185 fps | 1,833 ms / 81.833 fps |
| 3 | 1,883 / 79.660 | 1,872 / 80.128 |
| 4 | 1,941 / 77.280 | 1,900 / 78.947 |
| 5 | 1,919 / 78.166 | 1,902 / 78.864 |
| 6 | 1,883 / 79.660 | 1,843 / 81.389 |

**b 在 6/6 轮全部更快**：中位 1,901 → **1,867.5 ms（+1.8% fps，78.9 → 80.3）**，最慢轮 2,337 → 1,902 ms。

**改动**：`FAST_EMPTY_POLLS 8 → 80`、`FAST_EMPTY_NS 250_000 → 25_000`——总预算仍 2 ms，
之后仍回退 2 ms 节奏。只改等待粒度，不改所有权、数据或顺序。容器门禁 rc=0。
矩阵验证（4 个 AVC + VP8 + MJPEG + MPEG‑4 576p，共 7 工况）进行中。

**验证状态（2026-12-07 06:15）**：7 工况矩阵首次运行在**准入通过后被外部连接重置打断**
（`board.log`：`BOARD_LOCK=held … admission refs=0 pm0=suspended pm2=suspended …` 之后
`Read from remote host 192.168.2.163: Connection reset by peer`；`matrix rc=1`）。板端未重启
（boot 仍 `b8eb47fc…`，uptime 8,355 → 8,850 s），事后 `media=0`、`refs=0`、pm0/pm2 suspended。
当时另一会话正在板端做 `sudo` 相关操作，属外部干扰，**不是驱动问题**。已用同一包
`05a639568db8b9de` 重跑（`.qa/.../poll25u-matrix-2/`）。**在矩阵确认前，25 µs 轮询仍属
「已采纳但待验证」**——若任一工况的帧数／可见像素／PTS／自然 EOS 不匹配即回退。

**第二次尝试与拆分（2026-12-07 06:26）**：7 工况重跑同样在准入通过后被
`Connection reset by peer` 打断（板端未重启、事后 `media=0`／`refs=0`／pm0+pm2 suspended；
当时另一会话正在板端跑多段实验并持有主机锁）。两次都发生在**载荷上传阶段**——该批次新增的
`mjpeg.avi`（36.5 MB）等大样片使载荷显著变大，而此前只含 AVC 的批次一直正常。
因此改为**拆批验证**：先跑 4 个 AVC 工况（小载荷、此前已验证可行的载荷画像），
再单独跑 VP8／MJPEG／MPEG‑4 576p。

**拆批验证结果（2026-12-07 06:3x，4 个 AVC 工况，包 `05a639568db8b9de`，同 boot `b8eb47fc…`）——全部通过**：

| 工况 | VA 行 | 可见像素 | VA 墙钟 fps（中位／最慢） | OMX 墙钟 fps |
| --- | --- | ---: | ---: | ---: |
| AVC High 1080p60 | 150/150 · 1920×1080 · NV12 · EOS · 470,016,000 B · READ 150/150 · PTS 一致 | **150/150** | **67.226／66.844**（改前 65.767／65.268） | 79.950／77.937 |
| AVC Main 1080p30 | 60/60 · READ 60/60 · PTS 一致 | **60/60** | 48.832／47.065 | 49.108／45.122 |
| AVC CB 720p30 | 60/60 · 1280×720 · READ 60/60 · PTS 一致 | **60/60** | 77.714／73.014 | 68.602／68.030 |
| AVC High 1080p30 四片 | 60/60 · READ 60/60 · PTS 一致 | **60/60** | 47.116／47.105 | 53.131／51.300 |

1080p60 的 VA 墙钟由 65.767 提到 **67.226 fps**，末次 `avgfps` 由 86.9–87.1 提到 88.4–91.0。
VP8／MJPEG／MPEG‑4 576p 因大载荷（`vp8.ivf` 45.8 MB、`mjpeg.avi` 34.8 MB）在上传阶段两次被外部
连接重置，改为**逐个工况单独验证**。

**MPEG‑4 576p 工况（2026-12-07，包 `05a639568db8b9de`）**：OMX 行 150/150 帧 · 720×576 · YV12 · EOS ·
READ 150/150 · PTS 一致；**VA 行 `vaapimpeg4dec` 0/150 帧、自然 EOS、无输出**。该工况在清单里用的是
**旧版 GStreamer VA-API 元素**，与 AVC 行的 `vaapih264dec`（`0/150 · vaCreateImage UNIMPLEMENTED`）
同属既有的「私有旧版插件未加载 → 0 帧」预期，**不是本次轮询改动的回归**；MPEG‑4 解码的既有验收走
原版 FFmpeg（见 [CAPABILITIES](../docs/CAPABILITIES.md)）。因此该工况不构成对轮询改动的有效验证，
有效覆盖为 4 个 AVC（现代 `vah264dec`）+ MJPEG（`vajpegdec`）+ VP8（`vavp8dec`）。

**MJPEG 工况（2026-12-07，包 `05a639568db8b9de`，同 boot `b8eb47fc…`）——通过**：
`vajpegdec` **300/300 帧 · 1920×1080 · NV12 · 自然 EOS · 写入 940,032,000 B · READ 300/300 ·
可见像素 300/300**（源 PTS 不全为该片既有属性，OMX 行相同）；墙钟 56.645／56.645 fps，
同批 OMX `omxmjpegvideodec` 80.287／80.222 fps、可见像素 300/300。旧版 `vaapijpegdec` 0/300 为既有预期。

**VP8 工况（2026-12-07，包 `05a639568db8b9de`，同 boot `b8eb47fc…`）——通过**：
`vavp8dec` **600/600 帧 · 1920×1080 · NV12 · 自然 EOS · 写入 1,880,064,000 B · READ 600/600 ·
PTS 一致 · 可见像素 600/600**；墙钟 77.793／77.717 fps，同批 OMX `omxvp8videodec` 109.203／108.105 fps、
可见像素 600/600。旧版 `vaapivp8dec` 0/600 为既有预期。

#### 25 µs 空轮询：最终判定（2026-12-07，同 boot `b8eb47fc…`／旧内核）

**保留**。验证覆盖 6 个现代 GstVA 解码工况、共 **1,290 帧**，帧数／可见像素／PTS／自然 EOS 全部匹配：

| 工况 | VA 行 | 可见像素 |
| --- | --- | ---: |
| AVC High 1080p60 | 150/150 · NV12 · EOS · READ 150/150 · PTS 一致 | 150/150 |
| AVC Main 1080p30 | 60/60 · READ 60/60 · PTS 一致 | 60/60 |
| AVC Constrained Baseline 720p30 | 60/60 · READ 60/60 · PTS 一致 | 60/60 |
| AVC High 1080p30 四片 | 60/60 · READ 60/60 · PTS 一致 | 60/60 |
| MJPEG Baseline 1080p60 | 300/300 · NV12 · EOS · READ 300/300 | 300/300 |
| VP8 v0 1080p60 | 600/600 · NV12 · EOS · READ 600/600 · PTS 一致 | 600/600 |

MPEG‑4 576p 的 VA 行用旧版 `vaapimpeg4dec`（0/150，既有预期），不构成验证。
性能证据：交错 A/B 6/6 轮更快、中位 +1.8% fps（78.9→80.3）、最慢轮 2,337→1,902 ms；
矩阵 1080p60 VA 墙钟 65.767 → **67.226 fps**。容器门禁 rc=0。

#### Phase 1：H.264 空闲映射复用（opt-in，已实现并实测，2026-12-07）

**实现**（`src/cedar_decoder_stream.rs`，按设计评审清单）：

- opt-in `LIBVA_CEDARC_H264_IOVA_REUSE=1`（**默认关闭**）且仅 `CC_CODEC_H264`；`H264_IDLE_MAX = 4`
- **池 pin + generation**：bind 时 pin；池变化、`fbm_destroying`、`reset_bindings`、busy-IDR reset 都
  `generation+1` 并清 pin —— 旧租约自动失效，**不在 SDK 回调里额外 reap**
- **证据链**：绑定时 `h264_bound_layout` 验证描述符已安装到我们的映射（`bind_verified`）；
  完成时验证租约完好（mapping／iova／fd／generation）；SDK 归还按 `(picture, fbm)` 身份匹配＋pin；
  显示侧要求恰好一张 `== selected` 且 `put` 成功
- `map_target` 纳入 `check_offset`、命中路径要求 `b.fd` 相等、idle 候选与 GET 计数纳入 H.264；
  `dispose_slot` 对 H.264 的 FREE 错误致命化并计数；`cc_stream_close` 在复用开启时走
  `reset_bindings`（FREE 先于 destroy）
- 统计（`LIBVA_CEDARC_H264_IOVA_STATS=1`）：get/free/hits/free_errors/idr_resets/bind_verified/
  complete_sets/dec_ret_sets/disp_ret_sets/reap_kept 与 reap 拒绝原因直方图

**宿主**：`cargo test --lib` **52 passed**（新增 4 个 mock 用例：谓词逐项、bound-layout、
池销毁/重置失效、opt-in＋codec 门控），门禁 rc=0。

**首版诊断与修正**：首版 `hits=0`（get=150/free=150）；reap 拒绝直方图显示 **96 个缺 `complete`**
（完成时「图像仍指向我们的映射」被 SDK 还原描述符打败）、**52 个缺 `dec_ret`**（回调时机不满足
`pending==slot`）。据此把证据链改为「绑定时验证安装＋完成时验证租约完好＋归还按身份匹配」：

```
H264_IOVA get=89 free=89 hits=61 free_errors=0 idr_resets=0
bind_verified=150 complete_sets=150 dec_ret_sets=148 disp_ret_sets=97 reap_kept=577
reject[failed_dropidle=6, pending_selected=0, fbm=0, mapping_iova=0, complete=0, dec_ret=0,
       disp_ret=51, generation=0, other=0]
```

**性能（交错 A/B，同包，6 轮，官方 FFmpeg `wrapped_avframe -f null`）**：

| 轮 | a：复用关 | b：复用开 |
| --- | ---: | ---: |
| 1 | 1,854 ms / 80.906 fps | 1,776 ms / 84.459 fps |
| 2 | 1,872 / 80.128 | 1,753 / 85.568 |
| 3 | 1,855 / 80.863 | 1,749 / 85.763 |
| 4 | 1,852 / 80.994 | 1,751 / 85.665 |
| 5 | 1,875 / 80.000 | 1,710 / 87.719 |
| 6 | 1,860 / 80.645 | 1,752 / 85.616 |

**b 在 6/6 轮更快**，中位 1,857.5 → **1,751.5 ms（+6.1% fps，80.75 → 85.64）**；
每轮统计一致（`get=89 free=89 hits=61 free_errors=0 idr_resets=0`）。剩余限制是显示侧归还
（51 个槽位缺该证据）与 6 个 `failed/drop_idle`。

**板端正确性验证进行中**：矩阵 4 个 AVC 工况（harness 临时把 env 注入板端 `gst_env`，跑完已还原）。
在矩阵确认前**保持 opt-in、默认关闭**。

#### Phase 1 默认门控与 10 轮 A/B（2026-12-07）

**默认**：`LIBVA_CEDARC_H264_IOVA_REUSE` 未设置时，H.264 且**编码尺寸 ≤ 1920×1088** 默认开启
（1080p 的编码尺寸是 1920×1088；首版把门控写成 `w*h <= 1920*1080` 导致默认未生效，已修正）；
UHD H.264 保持关闭（无板端工况）；`=1`／`=0` 强制。

**10 轮交错 A/B（a＝强制关，b＝默认，同包同 boot）**

| 臂 | 中位 | 最小 | 最大 | p90 |
| --- | ---: | ---: | ---: | ---: |
| a（关） | 1,881 ms | 1,860 | 1,917 | 1,906 |
| b（默认开） | **1,758 ms** | 1,736 | 1,819 | 1,771 |

**b 在 10/10 轮更快，中位 +7.0%**；两臂均无 >2,000 ms 的离群值（此前一次 2,181 ms 属一次性波动）。

**600 帧长跑账本**（复用开）：`get=475 free=475`（**配平**）、`free_errors=0`、`hits=125`、
`bind_verified=600`、`idr_resets=0`；收尾 `refs=0`、pm0/pm2 suspended、VE2 IRQ +0。
该运行以 `rc=218` 结束（`Impossible to convert between the formats supported by
'Parsed_null_0' and 'auto_scale_0'`），但**复用关闭的对照以完全相同方式失败**——属既有行为，
与 Phase 1 无关（该 600 帧样片为本次新生成，150 帧样片无此问题）。

**未覆盖**：busy-IDR reset 路径在板端从未触发（`idr_resets=0`，由 generation 失效逻辑与宿主用例
覆盖）；UHD H.264 无板端工况（默认关闭）。

**默认路径（无 env）矩阵确认进行中**；在此之前 Phase 1 仍按「已实现、默认门控已改」记录，
矩阵确认后再作为已验证默认。

#### Phase 1 默认门控：矩阵确认通过（2026-12-07，包 `7e3bb6c2…`，无 env）

| 工况 | VA 行 | 可见像素 | VA 墙钟 fps（中位／最慢） |
| --- | --- | ---: | ---: |
| AVC High 1080p60 | 150/150 · 1920×1080 · NV12 · EOS · 470,016,000 B · READ 150/150 · PTS 一致 | **150/150** | **70.037／68.868**（末次 `avgfps` 94.4–95.6） |
| AVC Main 1080p30 | 60/60 · READ 60/60 · PTS 一致 | **60/60** | 48.961／48.940 |
| AVC Constrained Baseline 720p30 | 60/60 · 1280×720 · READ 60/60 · PTS 一致 | **60/60** | 78.016／77.737 |
| AVC High 1080p30 四片 | 60/60 · READ 60/60 · PTS 一致 | **60/60** | 47.239／47.107 |

**最终判定：Phase 1 默认开启（限 H.264 且编码尺寸 ≤1920×1088），UHD 保持关闭，`=1`／`=0` 可强制。**
依据：4 个 AVC 工况在默认路径下像素级等价；10 轮交错 A/B **10/10 轮更快、中位 +7.0%**；
600 帧长跑账本配平（`get=475 free=475`、`free_errors=0`）；宿主 52 passed、门禁 rc=0。
未覆盖项（不因此上报）：busy-IDR reset 路径板端未触发、UHD H.264 无板端工况。

#### 更正：600 帧样片的 `rc=218` 是运行器 `-stream_loop` 的产物，不是驱动缺陷

上一节把 600 帧 1080p60 样片的 `rc=218` 记为「既有缺陷」——**该结论已撤回**。

**根因**：账本运行器传了 `-stream_loop 1`，而 `-stream_loop n` 表示**额外循环 n 次**（即播两遍）。
第二遍会让 FFmpeg 重建解码器并触发 filter 图重初始化失败
（`Impossible to convert between the formats supported by 'Parsed_null_0' and
'auto_scale_0'`），因此三个包以完全相同方式失败——与驱动、样片、本会话改动都无关。

**验证**：

- `-loglevel verbose` 且**不循环**：`rc=0`、600 帧、0 解码错误、**只有一个解码器实例**；
- 账本运行器 `loops=0`（不加 `-stream_loop`）：`rc=0`、6,717 ms，
  `H264_IOVA get=475 free=475 hits=125 free_errors=0 idr_resets=0 bind_verified=600
  complete_sets=600 dec_ret_sets=596 disp_ret_sets=127 reap_kept=1141`，
  `cedar_dev` IRQ **+600**（每帧一次）、VE2 **+0**，收尾 `refs=0`／pm0+pm2 suspended／`media=0`。

即 600 帧长跑同时给出了 Phase 1 的干净账本证据。
上报了可见/编码尺寸或格式变化；也需确认是否为 FFmpeg 在长时间运行后重建 hw frames context 所致。

#### 实验：按租约标记显示归还——已回退（2026-12-07）

Phase 1 的复用命中率受显示侧归还证据限制（600 帧里 `disp_ret_sets=127`、命中 125/600）。尝试把证据
从「本 AU 内恰好一张 `== selected`」放宽为「输出队列每返回一张图，就为当前仍绑定且图片指针相同的槽位
标记显示归还」（身份条件不放宽，仍要求槽位绑定中、池为 pin、`put` 成功）：

| 指标（600 帧） | 原规则 | 按租约标记 |
| --- | ---: | ---: |
| `disp_ret_sets` | 127 | **306** |
| `hits` | 125 | **174** |
| `get`/`free` | 475 | **426** |
| 单次整轮 | 6,717 ms | 6,626 ms |

但**两包交错 A/B（10 轮）显示端到端更慢**：a（原规则）中位 **1,744 ms**，b（按租约）中位 1,778 ms，
**b 仅 3/10 轮更快（−1.9%）**——每张返回图都要扫 32 个槽位的开销超过了多出来的命中收益。
**已回退**到已验证的规则；回退后与 `h264-reuse7` 平价（10 轮中位 1,752 → 1,750 ms，4/10 轮更快）。

结论：显示侧证据仍是命中率的上限（`disp_ret` 约 21% 的租约），但**放宽它并不划算**；
要提高命中需要的是更便宜的证据采集，而不是更宽的规则。

#### 评估：补齐 `vaCreateImage`／`vaGetImage`／`vaPutImage`（2026-12-07，未实施）

这三个入口目前都在 `unsupported!` 宏里返回 UNIMPLEMENTED（`put_surface`、subpicture 系列同样）。
legacy GstVA 元素在矩阵里因此 0 帧（`vaCreateImage UNIMPLEMENTED ×2`），MPEG‑2 的单 I 帧路径也撞在这里。

**实现代价（已核实）**

- `find_image()` 只按 `(*s).upload.image_id` 查**派生租约**；`destroy_image`／`release_image`／
  `map_buffer`／`vaMapBuffer2`／`vaBufferInfo` 全部以它为键，`destroy_image` 还带编码器在飞限速逻辑。
  因此创建型 image 需要**独立注册表**＋上述每个入口的分支，外加图像内存分配、
  `vaGetImage`／`vaPutImage`（surface↔image 拷贝，可复用既有 derive＋map 路径）。
- 属**新能力**：按 AGENTS 需完整验证后才能默认上报。

**收益（对四项功能缺口）**

| 缺口 | 是否有帮助 |
|---|---|
| HEVC Main10 | 无（阻塞在 `RT_FORMAT` 只上报 YUV420，属已决定的已知限制） |
| HEVC Main 编码 | 无（阻塞在 SDK：ctx 1920×1088 对 1080 输入、`pic_init_qp=30` 对钉值 26、`hevc_pps` 拒绝 SDK PPS、SDK 忽略客户端 QP） |
| MPEG‑2 | 仅「独立 I 图像」路径；真实 MPEG‑2 是 I/P/B，文档已判定价值有限 |
| H.264 High10 | 无（原生输出与软件 `>>2` 匹配率 0.000，属像素阻断） |

legacy GstVA 元素属矩阵的**信息性行**（受认可的口径是现代 `vah264dec`），不属于四项缺口。

**结论：不实施。** 四项缺口的阻塞点是 SDK 行为、已决定的 RT format 限制或像素阻断，
补标准图像入口无法关闭其中任何一项，只会增加需要验证的新能力面。

#### 实验：廉价版按租约显示归还（只扫最近 4 个绑定槽位）——已回退（2026-12-07）

上一实验的假设是「成本来自扫 32 个槽位」。因此改为只扫**最近 4 个绑定槽位**（`h264_recent` 环，
身份条件不变：槽位仍绑定、图片指针相同、池为 pin、put 成功），宿主 52 passed。

**10 轮两包交错 A/B（0 次失败）**：

| 包 | 中位 | 范围 | 更快轮数 |
| --- | ---: | ---: | ---: |
| a：已验证的 `current-tree.deb` | **1,738 ms** | 1,685–1,761 | — |
| b：廉价版按租约显示归还 | 1,784 ms | 1,703–1,858 | **2/10** |

**b 慢 2.5%**，比全扫描版（−1.9%）更差 → **成本不在扫描，而在「保留更多租约」本身**。
**已回退**；重建后驱动 `.so` sha `039723c357203b5b`／build-id `4fef5db69eb185d3` 与
`current-tree.deb`、`h264-reuse9.deb` 完全一致（树回到已验证状态），52 passed。

**这一组三次实验的共同结论**：提高复用命中率（`hits` 125→174、`disp_ret` 127→306）在端到端上
**不产生收益甚至更慢**——映射建立/拆除与 VE 解码重叠，省掉它不改变整轮耗时。
Phase 1 的默认门控维持现状（`hits=61/150`、10/10 轮 +7.0%）。

#### 外部瞬时干扰的判读（2026-12-07 09:25–09:30）

该时段**所有**解码运行（含会话开始时的采用包 `de4494bc…`）均以 `rc=139` 段错误退出；
`/dev/dri/renderD128`、`/dev/cedar_dev*` 均存在、模块 `sunxi_ve` 在位、refcnt=0；
约 09:40 手动复跑同一包同一命令为 `rc=0`／150 帧／84 fps。dmesg 显示 09:20 左右有
HDMI/显示重配（另一会话）。**结论：外部瞬时干扰，非驱动问题**。
操作要求：任何批量运行都必须记录并检查 `rc`；出现非零 rc 时先复跑并核对设备节点与 dmesg，
不要直接归因于被测改动。

#### 验证链 v2 首次完整执行（2026-12-07，同 boot 基线）

武装给新内核的 `post-reboot-verify-v2.sh` 此前从未真正跑过（旧定时任务 18 次全部在内核检查处提前退出）。
本次在**当前 boot** 上按自动化完全相同的参数执行一次，用于验证链本身并取得同 boot 基线：
boot `b8eb47fc-a247-454a-ad0c-5015259a0abc`／kernel `6.6.98-23+implicit1-aw2511`，
adopted＝`current-tree.deb`（SHA `850f19d204790abe`，驱动 `.so` `039723c357203b5b`）
对 baseline＝`jpeg-owned-gate.deb`（`de4494bc…`）。**wrapper rc=0，六步全部 rc=0**，
产物 `.qa/avc-1080p60-dmabuf-export/post-reboot-20261207-095804/`。

| 步骤 | 结果 |
| --- | --- |
| gate | `ve2_dev`／`render` 在位、`media_procs=0`、`CmaFree 11,160 kB`、IRQ `cedar_dev 73162`／`cedar_dev_ve2 16656` |
| 解码矩阵 `avc-high-1080p60` | 原装 OMX 中位／最慢 **79.452／77.638** fps；`vah264dec` **70.088／68.963** fps；两路 150/150 帧、READ 150/150、可见像素 150/150；`vaapih264dec` 0/150（`vaCreateImage` UNIMPLEMENTED ×2，已记录的信息性行） |
| 官方 FFmpeg `wrapped_avframe -f null` 三轮 | 86.157／**85.034**／84.270 fps（与既有 85.2 中位一致） |
| GstVA 归因 | `default` 39.195（冷首轮）／69.963／68.587 fps；`dmabuf` 三轮 `rc=1`（见下） |

**`variant=dmabuf rc=1` 是 harness 限制、不是驱动回归**：该臂用 `fakesink`，无法在 ALLOCATION 查询里声明
`GstVideoMeta`，而 `vah264dec` 对 `memory:DMABuf` caps 强制要求它（gstvabasedec.c:500），因此必然
`not-negotiated`／`no valid frames found`——与本文件前文记录的同症状一致。矩阵 harness（带 VideoMeta 探针）
对同一请求可协商到 **DMA_DRM** 并 150/150、可见像素一致（`--va-sink-caps` B 臂）。已在
`run-gstva-decode-tp.sh` 里为该臂加上期望值说明，并单独复跑该步确认（step rc=0、说明行输出、结果不变）。

#### 新内核验证与复测（2026-12-07，boot `08f1b4af-a9a5-4e71-943c-0d8817da788b`／kernel `6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511`）

新内核＝implicit1 树 ＋ 上游批量 DMA 同步 1/5–4/5（`CONFIG_ARCH_HAS_BATCHED_DMA_SYNC=y`）＋另一会话的
pvr_sync 去重；**无** `CONFIG_UCLAMP_TASK`（uclamp 关闭）。

**链 `post-reboot-20261207-142328`（14:23–14:35）**：gate OK（`ve2_dev`／`render` 在位、`media_procs=0`、
`CmaFree 54,400 kB`）；编码回归 rc=0；**解码三步全部失败**——矩阵 rc=75
（`HOLD: device access unavailable: /dev/cedar_dev`，`fuser=1:`，未实际运行）、GstVA `default` 三轮 rc=124
（90 s 超时，gst-launch 进入崩溃自旋）、官方 FFmpeg 三轮 rc=139 段错误。

**判定为瞬时环境干扰、不是内核回归**：同时段板端 dmesg 有另一会话的 HDMI/显示重配；复测时设备空闲
（`fuser` 无持有者、`refs=0`、`media=0`、`open(/dev/cedar_dev)`／`open(/dev/cedar_dev_ve2)` 均成功），
同一内核、同一包全部通过——与今天 09:25 的同特征事件（所有解码 rc=139、稍后复跑 rc=0）一致。

**复测（同 boot／同内核）**

| 项 | 结果 |
| --- | --- |
| 官方 FFmpeg `wrapped_avframe -f null` 两包交错 A/B 三轮 | 全 rc=0／150 帧：`current-tree.deb`（`850f19d2…`）84.222／85.861／88.968（中位 **85.861**）；会话起点基线 `jpeg-owned-gate.deb`（`de4494bc…`）71.565／72.745／75.113（中位 72.745）。**a 在 3/3 轮更快，中位 +18.0%**（旧内核同口径 71.874→85.2，+18.5%） |
| 矩阵 `avc-high-1080p60`（`matrix-newkernel-20261207-145731`，rc=0） | 原装 OMX 150/150 · 可见像素 150/150 · 中位／最慢 **79.870／79.774** fps（`avgfps` 123.793@125／123.715@125／124.420@125）；`vah264dec` 150/150 · 可见像素 150/150 · 中位／最慢 **70.539／70.471** fps（`avgfps` 95.175@148／96.254@148／94.888@145）；`vaapih264dec` 0/150（`vaCreateImage` UNIMPLEMENTED ×2，信息性行）。**VA 对 OMX −11.7%**（旧内核同 harness −12.0%） |

**结论**：新内核上解码吞吐与旧内核等价（矩阵 70.539 对 70.037；FFmpeg 中位 85.861 对 85.2），
本会话已验证的收益完整保留；剩余 −11.7% 仍是结构性差距（decode 段为 VE 等待，合同要求每 AU 同步到真实完成）。
链里的 GstVA 独立归因步未单独复跑（矩阵已覆盖 `vah264dec` 路径）。

##### 完整链通过记录（`post-reboot-20261207-151327`，15:13–15:22，同 boot `08f1b4af…`／同内核 `…+syncdedup1+dmabatch2-aw2511`）

修正后的链（步骤失败会 `exit 1`，不再写 marker）**首次全步通过**：gate OK（`media_procs=0`、`CmaFree 50,352 kB`、
IRQ `cedar_dev` 2103／`cedar_dev_ve2` 600）、编码回归 rc=0、矩阵 rc=0、T2 rc=0、GstVA rc=0、官方 FFmpeg rc=0。

| 项 | 结果 |
| --- | --- |
| 矩阵 `avc-high-1080p60` | 原装 OMX 中位／最慢 **79.592／77.591**（`avgfps` 121.722@122／121.166@122／124.732@126）；`vah264dec` **72.144／70.576**（`avgfps` 98.747@150／96.740@148／97.087@148）；两路 150/150＋可见像素 150/150 → **差距 −9.4%** |
| 官方 FFmpeg 三轮 | 88.496／**89.074**／89.659 fps（中位 89.074） |
| GstVA 归因 | `default` 41.482（冷首轮）／69.348／70.159 fps；`dmabuf` 三轮 rc=1（fakesink 无法声明 GstVideoMeta，脚本内已注明） |
| T2 | avcuhd 两包 rc=0、SHA `593744fb73cf9a69` 一致、严格软解 ok |

**重复测量波动**：同一 boot 内两次矩阵（14:57 与 15:1x）VA 中位 70.539 与 72.144、OMX 79.870 与 79.592；
FFmpeg 中位 85.861（14:4x 交错 A/B）与 89.074（15:1x 链内三轮）。⇒ **同 boot 重复测量本身约 ±2% 波动**，
VA↔OMX 差距应按 **−9%～−12% 区间**解读，不得用单次运行宣称提升。

#### 四项功能缺口在当前 boot 的复测（2026-12-07，boot `08f1b4af…`／kernel `…+syncdedup1+dmabatch2-aw2511`）

用当前树包 `current-tree.deb`（`850f19d2…`）在双锁内跑三个缺口工况（均 rc=0）：

| 工况 | 原装 OMX | GStreamer VA-API | 归因 |
| --- | --- | --- | --- |
| HEVC Main10 I/P，UHD60 | 120/120 · 3840×2160 · YV12 · 高 8 位像素 120/120 · 中位／最慢 **30.429／30.395** fps | `vah265dec` **0/120**，`vaCreateConfig` **`UNSUPPORTED_RT_FORMAT`** ×1；`vaapih265dec` 0/120 | 本驱动只上报 YUV420 RT format（**已决定的已知限制**），非 SDK 问题 |
| AVC High 10 | **59/60**（完整帧数校验失败） | `vah264dec` **0/60**「输入管线未连通」；`vaapih265dec` 同 | 未上报 High10 → 协商即失败；历史另有「与软件 `>>2` 匹配率 0.000」的像素阻断 |
| MPEG‑2 Main，1080p30 | 180/180 · 1920×1080 · YV12 · 中位／最慢 **56.240／55.680** fps（可见像素未核验） | `vampeg2dec` **未注册** | 客户端侧无该 GstVA 元素；本驱动另有 `vaCreateImage` UNIMPLEMENTED 与「仅独立 I 图像」opt-in |
| HEVC Main 编码 | — | 链内 `hevc1080` 两包同 **rc=218**（0 字节） | SDK（ctx 1920×1088／`pic_init_qp=30`／`hevc_pps`／忽略客户端 QP） |

**结论**：四项缺口在当前 boot 上依旧全部为负结果，且**没有一项能由本驱动在标准 VA-API 接口内关闭**——
分别是已决定的 RT format 限制、未上报 profile＋像素阻断、客户端元素缺失＋图像入口缺口、SDK 行为。

#### 四项缺口的「可关闭性」分类（2026-12-07，只读探查，boot `08f1b4af…`／kernel `…+syncdedup1+dmabatch2-aw2511`）

**H.264 High10 —— SDK/硬件阻断，不可由本驱动关闭。** libva 确实定义了 `VAProfileH264High10 = 36`
（见 `build/rust-check-container/va-abi.rs`），但我们的 caps 表（`src/va_caps.rs` 的 13 个 profile）不含它，
板端 `vah264dec` 的 profile caps 也只有 `{constrained-baseline, baseline, high, progressive-high,
constrained-high, main, extended}`（无 `high-10`）——这就是矩阵里「输入管线未连通」的直接原因。
关键证据是**原生 CedarC 探查**（`.qa/avc-high10-native-hil.SawkGP3K/verified.txt`）：对该 High10 流
**0 次解码完成**、0 显示/归还图片，SDK 报 `H264CheckNewFrame:2047 first slice not 0`，终态 `NO_BITSTREAM`。
⇒ 上报 High10 属「扩报能力」（AGENTS 禁止），**保持不上报**。

**MPEG‑2 Main 1080p —— 驱动侧可关闭（唯一一项），但矩阵 VA 行被客户端阻断。**
- 原生 CedarC **能**完整解码：`.qa/mpeg2-native-full-pixels/hil-31/board.log` 记录
  `original: client_rc=0 frames=180` 与 `rebuilt: client_rc=0 frames=180`，两次 `runner_rc=0`、`irq_delta_ve0=541`；
  `.qa/mpeg2-native-first-pixels/hil-confirm` 的首图像素比对与 `.qa/mpeg2-native-au-pair/hil-confirm`
  的双 AU 回放均 rc=0。（注意：早期 `.qa/mpeg2-main-first-i-abi-hil.AGWUu0dS` 只喂真实流首个 I AU 时
  SDK 走 0→5 `NO_BITSTREAM` 无完成——说明**必须按已验证的配置**（`frame_package=1`、SDK 自有 FBM
  `nDisplayHoldingFrameBufferNum=4`／`nDecodeSmoothFrameBufferNum=3`、9 表面）提交，不能只喂单 I。）
- 驱动侧缺口（我方）：caps 只上报 `VAProfileMPEG2Simple`(0) 且上限 **704×576**（`MPEG2_MAX`），
  `VAProfileMPEG2Main`(1) 未上报；解码路径仍是「独立 I 图像」opt-in；`vaCreateImage`／`vaGetImage`／
  `vaPutImage` 全部 UNIMPLEMENTED。
- 客户端侧缺口：板端 GstVA 插件**没有** `vampeg2dec` 与 `vaapimpeg2dec`（矩阵同款 env＋驱动下实测
  MISSING，而 `vah264dec`／`vah265dec`／`vajpegdec`／`vaapih264dec` EXISTS）⇒ 矩阵的 MPEG‑2 VA 行
  无法运行；功能验证须改用板上未修改的 `/usr/bin/ffmpeg`（VAAPI 硬解＋VE IRQ 增量＋像素比对）。

**HEVC Main10 —— 策略项**：我方只上报 YUV420 RT format，`vah265dec` 因此 `vaCreateConfig`
`UNSUPPORTED_RT_FORMAT`、0/120；是否重开属已决定限制，需用户指示。
**HEVC Main 编码 —— SDK**：链内 `hevc1080` 两包同 rc=218（ctx 1920×1088／`pic_init_qp=30`／`hevc_pps`／忽略客户端 QP）。

##### MPEG‑2 Main 1080p opt-in 实现进展（2026-12-07，未完成；默认仍不上报）

**已实现并在宿主验证（默认能力上报不变）**

- `native/ffi/va_caps.h`：新增 `CC_CAP_MPEG2_MAIN = 1u << 14`，`CC_CAP_MAX_PROFILES` 13→14；
- `src/va_caps.rs`：`PROFILES` 增 `VAProfileMPEG2Main`(1)，`supports_decode` 要求新 flag；
  尺寸上限 **1920×1088、对齐 2**（客户端按码流请求 1920×1080；表面存储行按 32 取整、可见高度保留 1080，
  与原生探查的 storage 1920×1088／crop 1920×1080 一致）；
- `src/va_driver.rs`：仅当 `LIBVA_CEDARC_MPEG2=1` **且** `LIBVA_CEDARC_MPEG2_MAIN=1` 时置位；
- `src/cedar_decoder_stream.rs`：opt-in 下放宽 MPEG‑2 尺寸门禁、FBM 改为已验证的
  `nDisplayHoldingFrameBufferNum=4`／`nDecodeSmoothFrameBufferNum=3`、关闭「仅独立 I 帧」门禁与逐 AU reset
  （改走与 H.264/HEVC 相同的参考保持路径）。
- 宿主：`make rust-check-submit` rc=0；`cargo test --lib` **53 passed**（含新增
  `va_caps::tests::mpeg2_main_is_opt_in_only_and_reaches_1080p`，断言默认不上报 Main、opt-in 才上报且可达 1080p）。

**板端首探（boot `08f1b4af…`，官方 FFmpeg＋`LIBVA_DRIVERS_PATH` 进程私有，未改系统）**

| 探针 | 结果 |
| --- | --- |
| 仅解码 `-f null`（不导出） | rc=0、`irq_ve0=64`、**仅 1 帧**；日志大量 `Failed to end picture decode issue: 23 (internal decoding error)` 与 `18 (invalid parameter)` |
| 首帧 `hwdownload` | rc=251、0 字节 |
| `-loglevel debug` | `Created surface 0x2` → `Decode to surface 0x2` → `Failed to end picture decode issue: 23` → `hardware accelerator failed to decode picture` |

**结论**：caps／尺寸门禁已通（VE0 确有活动），但**失败点在 `vaEndPicture`**——我方 MPEG‑2 的提交／参考／租约路径
尚未支持真实 I/P/B；**能力仍不可上报**（默认也不上报，opt-in 仅为实验）。
下一步定位项：① `src/mpeg2.rs` 的 AU 组装（`cc_mpeg2_au` 与 `cc_mpeg2_gop_au`／`cc_mpeg2_main_stream_au` 的分工）
与 `src/va_driver/submit.rs:782` 的接线；② 核对 MPEG‑2 FBM anchor 是否真的采用 holding 4／smooth 3（9 表面）；
③ 用 env 门控追迹定位返回 23／18 的子步骤；④ 对照原生探查的 `frame_package=1`＋SDK 自有 FBM 配置。

##### MPEG‑2 Main 1080p opt-in：结论为**不可由本驱动在标准 VA-API 内关闭**（2026-12-07，实验已回退）

前一条「实现进展」记录的是一次**未完成即回退**的实验。根因与证据：

1. **板端症状的直接原因**：`build_au` 对 MPEG‑2 硬编码 `temporal_reference = 0` 并调用 `cc_mpeg2_au`
   （`pack(..., allow_b=false)`）——P 帧因「非 I 帧必须 `tr != 0`」返回 −EINVAL（板端 18），B 帧因
   `allow_b=false` 返回 −ENOTSUP（板端 23）。这解释了「I 帧出 1 帧、其余全失败」。
2. **接口级阻塞**：`VAPictureParameterBufferMPEG2` **没有 temporal_reference** 字段，FFmpeg 也只传
   slice 数据（不含图像头），而本驱动的设计是**从 VA 参数重新合成码流**（`src/mpeg2.rs` 的 `Writer`
   重写 sequence/GOP/picture header）。`native/mpeg_decode.h` 的既有契约写明：GOP 变体要求调用方提供
   closed GOP 内从 0 起连续的**显示位置**，*"it is not present in VA buffers"*。含 B 帧时锚点的显示位置
   在其 B 帧到达前不可知，驱动无法推导。
3. **fixture 佐证**：项目自己的两个 MPEG‑2 片源都是 B 帧为主——
   `mpeg2-main-hl-1080p30-control.mp4` 58 I / 3 P / **119 B**，`mpeg2-stress.mp4` 73 I / 28 P / **199 B**；
   纯 I/P 路径无法用它们验证。
4. 原生 CedarC **能**解码（`.qa/mpeg2-native-full-pixels/hil-31/board.log`：`original/rebuilt client_rc=0
   frames=180`），所以这是**我方设计＋标准接口**的限制，不是 SDK 或硬件限制。

⇒ 结论：MPEG‑2 Main（真实 I/P/B）需要**设计变更**（例如由客户端提供显示位置、或改用不重写图像头的路径），
不属于可在本驱动内以标准 VA-API 关闭的项。已实现的 opt-in scaffolding（caps flag/profile/尺寸、
解码流门禁、FBM 4/3、实验组装入口）**全部回退**，树回到已验证状态（`make rust-check-submit` rc=0、
`cargo test --lib` 52 passed），MPEG‑2 维持「仅独立 I 图像、显式 opt-in、不上报」。

#### 同口径轻客户端的 VA↔OMX 实测（2026-12-07，boot `08f1b4af…`／kernel `…+syncdedup1+dmabatch2-aw2511`）

矩阵口径的 VA 差距（−9%～−12%）包含 harness 自身开销（memory 描述＋PUSH 探针，正好命中我方
`vaDeriveImage`／`vaMapBuffer` 路径）。为做**同口径**对比，用同一个最小客户端
（`filesrc→qtdemux→h264parse→capsfilter→<解码元素>→fakesink`，`dmabuf_client.py`）在同一 boot、
同一轮内交错跑两臂各三轮；两臂均 150 帧、自然 EOS、`irq_ve0=150`（真实走 VE）：

| 轮 | `vah264dec`（我方驱动） | `omxh264dec`（原装 OMX） |
| --- | ---: | ---: |
| 1 | 112.675 | 112.964 |
| 2 | 109.552 | 114.950 |
| 3 | 108.192 | 115.511 |
| **中位** | **109.552** | **114.950** |

**同口径差距 = −4.7%**（每帧 9.13 ms 对 8.70 ms，差 **0.43 ms/帧**），约为矩阵口径（−9%～−12%）的一半。
（OMX 臂需 `GST_OMX_CONFIG_DIR` 指向含 `gstomx.conf`→`/etc/xdg/gstomx-allwinner.conf` 的目录，缺它会 rc=1 且无 VE 活动。）

**当前驱动内时间构成**（同 boot 相位观察器独占时间，150 AU）：`wait`（VE 完成等待）**7.229 ms/AU**；
非 wait 合计仅 **~1.37 ms/AU**——`va_end` self 0.451、`engine` self 0.281、`free` 0.221、`get` 0.129、
`va_init` 0.113、`sleep` 0.096、`va_begin` 0.037。⇒ VE 等待是结构性的（合同要求 `vaEndPicture` 同步到当前 AU
的真实完成），剩余可动空间约 0.43 ms/帧，来源是上述非 wait 项（`va_end` self 与 get/free 为主）。

#### `vaEndPicture` 内部子步骤分解（2026-12-07，临时探针，已删除）

为定位最大非 wait 项（`va_end` self 0.451 ms/AU）里可削减的记账开销，临时加入 env 门控微探针
（`LIBVA_CEDARC_VA_END_TRACE=1`，`src/vend_trace.rs`）跑一轮 150 AU 轻客户端解码，测完**已删除**、
`src/` 无残留、`cargo test --lib` 回到 52 passed。该轮因探针开销 wall_fps 降到 95.7，仅用于相对分解：

| 子步骤 | ms/AU（墙钟，含其内部的 get/free） | 占比 |
| --- | ---: | ---: |
| `map_target`（槽位/租约映射） | **0.426** | 44% |
| `post`（`reap_slots`／归还标记／`reset_bindings`） | **0.374** | 39% |
| `build_au`（H.264 AU 组装） | 0.157 | 16% |
| `submit_glue`（view 构造＋`cc_surface_prepare_write`＝一次 poll） | 0.009 | 1% |

**读法**：四项合计 0.966 ms/AU，其中约 0.35 ms/AU 是观察器已单独计到的 IOVA `get`(0.129)＋`free`(0.221)，
它们位于 `map_target`／`post` 内部；因此这两段里**纯记账**约 0.2–0.3 ms/AU 与 0.15 ms/AU。
`build_au` 只有 0.157 ms/AU——先前「AU 组装是主要非 wait 项」的猜测不成立。
⇒ 下一步若要再压缩，应在 `map_target`／`post` 的**记账逻辑**（槽位扫描、generation/租约校验、归还标记）
里找可省步骤；由于此前三次映射/复用类实验端到端均无收益（已回退），任何候选必须先做更细的独占归因，
再按两包交错 A/B 验证。

**更细独占归因的一轮（2026-12-07，失败并已回退）**：为把 `map_target`／`post` 内部的 SDK 调用与记账分开，
第二次临时探针（扫描循环／`dispose_slot`／`fcntl`+`mmap`／`getIommuAddr`／`reap_slots`／归还标记分别计时）
在板端使客户端 **rc=139 段错误**——属**临时仪器放置问题**（探针在含多处提前 `return` 的扫描循环与
`reap_slots` 路径上插桩），不是驱动缺陷。已全部回退：`src/` 无残留、`git diff --check` 干净、
`cargo test --lib` 回到 **52 passed**。
⇒ 结论保持上一轮的子步骤分解（`map_target` 0.426／`post` 0.374／`build_au` 0.157／`submit_glue` 0.009 ms/AU，
其中约 0.35 ms/AU 是已单独计到的 IOVA get/free）。若要继续做独占归因，应改用**不改驱动代码**的手段
（例如让观察器按时间区间把已计的 `get`/`free` 归入 `map_target`／`post` 窗口），而不是在含提前返回的
热路径上继续加探针。

#### 非侵入区间归因（2026-12-07，boot `08f1b4af…`，不改驱动代码）

方法：直接用现有 LD_AUDIT 观察器产物（`phases-20261207-164251/observe.jsonl`，150 AU），把每个 `va_end`
窗口内**相邻被钩事件之间的空隙**按「下一个事件是谁」分类；`get`/`free` 由观察器直接给出，因此可以从
`map_target`／`post` 窗口里扣除，得到纯记账时间。无需在热路径加探针。

每 AU（ms）：

| 项 | 值 | 说明 |
| --- | ---: | --- |
| 未覆盖胶水合计 | **0.451** | 复现先前 `va_end` self 0.451 |
| ├ 首个 `engine` 之前（复用 AU） | 0.178 | 94 次 × 0.284：AU 组装＋提交胶水＋槽位扫描＋入队 |
| ├ `get` 之前（需新映射的 AU） | 0.127 | 56 次 × 0.341：同上＋`dup`＋`mmap` |
| ├ 首个 `engine` 之前（映射 AU） | 0.066 | 56 次 × 0.178 |
| ├ 尾部（`va_end` 结束前） | 0.064 | 150 次 |
| ├ `free` 之前 / `sleep` 之前 | 0.008 / 0.004 | — |
| └ **后续 `engine` 之间** | **0.002** | 循环重入几乎免费 ⇒ 胶水集中在首个 `engine` 之前（占 82%） |

其他事实：

- `free` **100% 落在首个 `engine` 之后**（48/48，`get<free` 44 次）⇒ `free` 属于 `post`／`reap_slots`，不在 `map_target`；
  另有 18 次 `free` 在**另一线程**（`va_derive`／`va_image_destroy` 所在 tid），不在 AU 路径上。
- `engine#1`（`rc=5`＝`NO_BITSTREAM` 探测）self **0.040**；`engine#2`（真正提交）self 0.138；
  135/150 个 AU 恰好 1 次空轮询。
- `sleep` 138 次，`requested_ns=25000`（25 µs）但实测均值 **0.104 ms**（min 0.071）⇒ **定时器松弛过冲 0.073 ms/AU**。
- `wait`（VE 完成）7.229 ms/AU（p50 7.910、min 4.691）——结构性。

#### 候选「空轮询自旋」（poll-spin）：无收益，已回退

- 改动：前 4 次空轮询把 `nanosleep(25 µs)` 换成有界 `sched_yield` 自旋（`SPIN_EMPTY_POLLS=4`），其余不变。
  候选驱动 `.so` sha `e2e4f17a6119ad48`（含 `sched_yield` 引用），基线 `039723c357203b5b`。
- 观察器（`phases-20261207-172016`）：`sleep` 138→13，但 `engine` 289→**442**、`rc=5` 空探测 138→**291**、
  未覆盖胶水 0.451→**0.921 ms/AU**；每 AU 空轮询分布由「135 个 1 次」变为「79 个 1 次／15 个 2 次／51 个 3 次」
  ⇒ **25 µs 的真实自旋短于 SBM 发布延迟**（约 1/3 的 AU 需要 50–75 µs），探测反而变多。
- 两包交错 A/B（轻客户端 `vah264dec`＋fakesink，ABBA 顺序各 6 轮，两臂均 150 帧／自然 EOS／`irq_ve0=150`）：
  base 中位 **75.200 fps**（74.472–79.941）、cand 中位 **75.352 fps**（75.060–77.266）⇒ **+0.2%，噪声内无收益**。
- 已回退：`src/` 无 `SPIN_EMPTY_POLLS`／`spin_ns`／`sched_yield` 残留，`git diff --check` 干净，
  `cargo test --lib` **52 passed**、`make rust-check-submit` **21 passed**（rc=0）。
- **板端负载告警**：该 A/B 窗口内两臂同时只有 ~75 fps（此前同 boot 同客户端为 107–115 fps）。检查时
  `load average 2.00/2.57/2.50`、`kwin_wayland` 16%／`plasmashell` 14%、温度 37–38 °C、cpufreq 1.5/1.4 GHz、
  `refs=0`、无媒体进程 ⇒ 交错内部比较仍有效，但这段时间的**绝对 fps 不可与 17:20 前的窗口比较**。

#### 剩余可动空间的结论

每 AU 8.36 ms 的构成：VE `wait` **7.229**（结构性）、SDK `engine` self 0.281、IOVA `get`+`free` 0.303、驱动胶水 0.451。
空轮询周期（探测 0.040 ＋ 睡眠 0.104 ≈ 0.13 ms/AU）是胶水里唯一还剩的可动项，其上限取决于**能否不靠探测就知道
SBM 已发布**——`sbm-wakeup` 的 `cc_sbm_wakeup_snapshot/complete` 原语目前是 HEVC Main10 的 opt-in 路径，默认构建不开。
即使按实测发布延迟（25–75 µs）自旋一次，理论收益也只有 **≤0.1 ms/AU（≈1.1%）**，低于同 boot ±2% 的墙钟噪声，
只能用观察器归因验证。⇒ 不再做「换等待机制」类实验；同口径 VA↔OMX 差距 **−4.7%**（0.43 ms/帧）保持为当前结论。

#### sink 读回路径归因与「只读解码镜像跳过 END sync」（2026-12-07，boot `08f1b4af…`）

**更正**：先前写的「矩阵 memory 描述＋PUSH 探针命中我方 `vaDeriveImage`／`vaMapBuffer`」**不成立**——
`add_read_probe` 在计时跑里只读 meta／`fstat(dmabuf fd)`／caps，`map_frame` 仅在启用像素参考时调用。
真正原因是**矩阵 VA 行协商出裸 `video/x-raw`（NV12）**（`avc-high-1080p60-va-1.json` 的 `caps`），
GstVa 因此每帧经我方 `vaDeriveImage`＋`vaMapBuffer2`＋memcpy＋`vaUnmapBuffer` 拷到系统内存——
**我方 map 路径就在矩阵计时路径里**（这解释了矩阵口径下我方比 OMX 多丢的 1.193 ms/帧）。

**归因**（同包、filesink(`/dev/null`) 对 fakesink，150 帧；观察器 `observe-sync.so` 记录全部 ioctl）：

| 项 | ms/帧 | 说明 |
| --- | ---: | --- |
| sink 消费路径合计 | **1.640** | filesink 1.6593 s − fakesink 1.4119 s |
| `vaMapBuffer2` | 0.996 | 内部全未钩：`mmap64`（观察器只钩 `mmap`）＋`DMA_BUF_IOCTL_SYNC` START |
| `vaUnmapBuffer` | 0.644 | 未覆盖 0.472＝sync END；子事件 `munmap` 0.172 |
| `vaDeriveImage`／`vaSyncSurface`／`vaDestroyImage` | 0.011／0.003／0.004 | 可忽略 |

**候选 A（只读解码镜像同时跳过 START＋END）——否决**：矩阵 VA 行**像素匹配 148/150**（基线 150/150），
该行被降级为「表面吞吐诊断」⇒ **START 的 invalidate 必需**（VE 写非 cache 一致）。

**候选 B（只读解码镜像保留 START、跳过 END）——保留**：

- 依据：只读租约没有脏行要回写，END 只是把 START 的 invalidate 再做一遍（实测 0.46 ms/帧）。
- 结构：观察器 `va_unmap` 0.625 → **0.179 ms**（未覆盖 0.461→0.008，只剩 `munmap` 0.171）。
- 两包交错 A/B（filesink 模式＝矩阵消费路径，6 轮 ABBA，均 150 帧／自然 EOS／`irq_ve0=150`）：
  base 中位 **91.151 fps**（90.181–93.276）、cand 中位 **94.791 fps**（94.388–102.132），
  **6/6 轮全胜**，+4.0%，每帧 **−0.421 ms**（与预测 0.446 ms 一致）。
- 完整矩阵（`matrix-rosync2-full-20261207-174906`，rc=0）像素门禁：AVC High 1080p60 **150/150**、
  AVC Main 1080p30 **60/60**、AVC CB 720p30 **60/60**、AVC High 1080p30 四片 **60/60**、
  VP8 **600/600**、MJPEG **300/300**。
- 矩阵 AVC 1080p60：VA **73.879／73.708**（中位/最慢）对 OMX 79.851／77.882 ⇒ 差距 **−7.5%**（改前 −11.7%）。
- 宿主门禁：`cargo test --lib` **52 passed**、`make rust-check-submit` **21 passed**（rc=0）。
- 契约测试同步更新：只读解码镜像的 unmap 不再关闭 sync 括号；`unmap_with` 的「END 失败则保留租约重试」
  语义仍只对写租约成立。
- 未重跑编码回归：该改动只作用于 `read_only` 解码镜像租约，写租约（编码上传）路径未触及。
- 板端负载：这些轮次 `load` 在 0.57–1.80 之间波动，矩阵绝对值需在安静窗口复测；A/B 交错比较不受影响。

#### 保留改动的证据链补齐与一处更正（2026-12-07，boot `08f1b4af…`）

**更正**：上一节写的「矩阵 AVC 1080p60 差距 −11.7% → −7.5%」是**跨窗口相减**，不成立——
同一基线包 `current-tree.deb` 在 14:57 窗口 VA 为 70.539、在 18:00 窗口为 73.952。
同窗口成对矩阵（两包各跑一次 `--case avc-high-1080p60`，`matrix-pair-*20261207-180022`，`load≈2.0`）：

| 包 | OMX（中位／最慢） | VA（中位／最慢） | 像素 |
| --- | --- | --- | --- |
| base `current-tree` | 79.743／77.794 | **73.952／70.525** | 150/150 |
| cand `rosync2` | 77.860／77.782 | **73.767／72.199** | 150/150 |

⇒ **该改动不改变矩阵口径**（中位 −0.25%，噪声内）。矩阵每次跑要写 470,016,000 B（150 帧×3,133,440 B），
计时被 sink 落盘 I/O 主导，而我方省下的 0.446 ms/帧在解码线程上，故矩阵指标不动。
矩阵同窗口 VA↔OMX 差距按这两次为 **−7.3%（base）／−5.3%（cand）**；跨窗口看，同一包的 VA 行在 70.5–74.0
之间、OMX 在 77.8–79.9 之间波动，**报差距必须用同窗口成对数据**。

**其余证据（本次补齐）**：

- 官方 FFmpeg 解码吞吐两包交错 A/B（3 轮，均 rc=0／150 帧）：base 85.179／83.195／85.519（中位 **85.179**）、
  cand 87.108／85.568／84.698（中位 **85.568**）⇒ 2/3 轮候选更快、中位 +0.5%，**噪声内**。
  与「FFmpeg `-f null` 路径不逐帧走只读镜像 map」一致。
- 编码回归（`run-encode-regress.sh 1 rosync2 current-tree`，含 UHD owned-path）：
  `avc720`／`avc1080`／`jpeg720`／`avcuhd` 两包**输出字节与 SHA 完全相同**且 `strict_decode=ok`；
  `hevc1080` 两包同为 `rc=218`（既有 SDK 缺口未变）⇒ **编码路径未受影响**。
- 宿主门禁：`cargo test --lib` **52 passed**、`make rust-check-submit` **21 passed**（rc=0）。
- 完整矩阵（`matrix-rosync2-full-20261207-174906`，rc=0）像素门禁全部等价：
  AVC High 1080p60 150/150、AVC Main 1080p30 60/60、AVC CB 720p30 60/60、AVC High 1080p30 四片 60/60、
  VP8 600/600、MJPEG 300/300。

**结论（保留该改动）**：它把只读解码镜像 unmap 里冗余的第二次 cache invalidate 去掉
（观察器 `va_unmap` 0.625 → 0.179 ms，−0.446 ms/帧，负载无关），在**解码线程是瓶颈**的客户端上端到端可见
（filesink→/dev/null 轻客户端两包交错 A/B 6/6 轮全胜，91.151 → 94.791 fps，+4.0%）；
在**落盘 I/O 主导**的矩阵口径与 FFmpeg `-f null` 口径上不改变数字；像素、编码、宿主门禁均无回归。

#### 不落盘同口径对照（当前树，含「只读镜像跳过 sync END」）与 START invalidate 的裁决（2026-12-07，boot `08f1b4af…`）

同一最小客户端（`dmabuf_client.py`）、同一 boot、同一轮内交错跑 `vah264dec`（我方驱动 `7ade8a82…`）与
`omxh264dec`，各 3 轮，两臂均 150 帧／自然 EOS／`irq_ve0=150`：

| 消费路径 | VA 中位 fps | OMX 中位 fps | 差距 |
| --- | ---: | ---: | --- |
| fakesink（不映射） | **107.182**（107.182／106.938／112.466） | **112.644**（112.644／112.551／115.202） | **−4.8%**（0.45 ms/帧） |
| filesink→`/dev/null`（走我方 map） | **94.874**（95.193／94.874／94.489） | **113.842**（113.842／114.009／112.346） | **−16.7%（1.76 ms/帧）** |

⇒ **OMX 走拷贝路径几乎不掉**（112.6→113.8），我方掉 12.3 fps ⇒ **消费路径才是真正的差距所在**。
其中我方驱动 map/unmap 占 **1.13 ms/帧**（`va_map` 0.960＋`va_unmap` 0.168，保留改动后），
其余约 0.6 ms/帧在客户端拷贝/布局差异上。

**START invalidate 能否改到「解码完成时统一失效」——裁决：否决（净亏损）**

- 前提核实：filesink 跑 `va_map=150`／`va_end=150` ⇒ **每帧恰好 1 次 map**；fakesink 跑 `va_map=0`
  ⇒ **不映射的客户端今天成本为 0**。
- 因此把 invalidate 挪到解码完成时：对映射客户端**零节省**（1:1），却给不映射客户端（fakesink／DMABuf 消费）
  **每帧加 0.96–0.99 ms**（107 fps → ~97 fps）⇒ 净亏损，不做。
- 表面来自 `/dev/dma_heap/system`（可缓存），故 invalidate 必需（跳过 START 的候选实测像素 148/150）。
  改用非缓存分配虽可省掉 invalidate，但会让客户端那 3.13 MB/帧的 memcpy 变成非缓存读，
  对拷贝路径大概率净亏损，未采纳。

**剩余杠杆**：每帧 `mmap64`＋`munmap`（`munmap` 实测 0.160 ms；`mmap64` 未能用观察器拆出——
新增的 `mmap64` 钩子已绑定（`wrapped=1`）但零事件，需一次性「仪器包」（只跳过 START，已知破坏像素）
才能定量）。若要做 CPU 映射缓存，须遵守与 IOVA 空闲复用相同的证据规则（实际绑定、两侧归还、同一 backing）。

#### CPU 映射缓存（只读解码镜像）——保留（2026-12-07，boot `08f1b4af…`）

**先拆分 `va_map` 0.960 ms/帧的构成**（一次性仪器包 `mmapprobe.deb`：只跳过 START sync，已知破坏像素
148/150，仅测量后回退）：`mmap64` **0.492**、`munmap` **0.163**、必需的 sync START **0.468** ms/帧
⇒ 映射缓存可省 **0.655 ms/帧**，远超 0.2 ms/帧门槛。

**实现**：按 Surface 槽位缓存只读 CPU 映射（租约与 backing 同槽位）；条目用 `fd`＋`fstat(dev,ino)`
身份校验（映射 pin 住 dma-buf ⇒ inode 不会被复用，身份不会误判）；只读租约 unmap 一律回填缓存、
不再 munmap；`destroy_surfaces` 里 `purge_cpu_map` 释放；写租约（编码上传）路径不变。

| 证据 | 结果 |
| --- | --- |
| 结构（观察器） | `va_map` 0.960 → **0.537**（无 mmap，仅 sync START＋fstat 0.008）、`va_unmap` 0.169 → **0.012**（**无 munmap**）⇒ **−0.579 ms/帧** |
| 两包交错 A/B（filesink，6 轮 ABBA，base `7ade8a82`／cand `a349a4d9`） | base 中位 **94.965**、cand **101.221 fps**，**6/6 轮全胜**，+6.6%，每帧 **−0.651 ms** |
| 同窗口成对矩阵（`matrix-pair2-*`，load≈3.2） | VA 73.978／73.868 → **77.479／75.926**（中位 +4.7%）；OMX 79.982／79.781 ⇒ VA↔OMX **−7.5% → −2.9%**；两侧像素 150/150 |
| 完整矩阵像素门禁 | AVC High 1080p60 **150/150**、AVC Main 1080p30 **60/60**、AVC CB 720p30 **60/60**、AVC High 1080p30 四片 **60/60**、VP8 **600/600**、MJPEG **300/300** |
| 编码回归（cpumap2 对 rosync2） | `avc720`／`avc1080`／`jpeg720`／`avcuhd` 输出 SHA 全同且 `strict_decode=ok`；`hevc1080` 两包同 rc=218（不变） |
| 宿主门禁 | `cargo test --lib` **53 passed**（新增 `read_only_cpu_map_cache_reuses_only_the_same_backing`）、`make rust-check-submit` **22 passed** |

**取舍与边界**：缓存会在表面存活期间为每个槽位持有一个 CPU 映射（1080p 约 3.13 MB），
`destroy_surfaces` 释放；backing 更换由身份校验自动识别并丢弃旧条目。host 夹具用 socket fd 冒充
backing，故真实 DMA-BUF 的 sync 未在 host 测试覆盖，只验证了缓存助手的身份/尺寸失效逻辑；
像素等价由板端矩阵逐帧核对。VP8（86.183 对 OMX 109.028，−21%）与 MJPEG（60.011 对 80.634，−25.6%）
的矩阵差距本轮未变。

#### 保留两项改动后的不落盘同口径对照（2026-12-07，boot `08f1b4af…`，驱动 `a349a4d9…`）

同一最小客户端、同一 boot、同一轮内交错 3 轮，两臂均 150 帧／自然 EOS／`irq_ve0=150`（板端 `load≈1.2–1.3`）：

| 消费路径 | VA 中位 fps | OMX 中位 fps | 差距 | 改动前 |
| --- | ---: | ---: | --- | --- |
| fakesink（不映射） | **107.774**（108.852／107.448／107.774） | **112.789**（112.789／112.919／112.195） | **−4.4%**（0.41 ms/帧） | −4.8% |
| filesink→`/dev/null`（走我方 map） | **101.029**（100.897／101.029／102.030） | **113.115**（111.859／113.115／114.124） | **−10.7%（1.06 ms/帧）** | **−16.7%（1.76 ms/帧）** |

⇒ 消费路径差距收窄 **0.70 ms/帧**；我方 map 路径现占 **0.549 ms/帧**（`va_map` 0.537＋`va_unmap` 0.012），
其余约 0.5 ms/帧在客户端拷贝/布局差异（我方 NV12、OMX YV12）。不映射场景仍为 −4.4%（两项改动不触及该路径）。

#### VP8 / MJPEG 同口径对照与 VP8 映射开销（2026-12-07，当前树驱动 `a349a4d9…`）

按 codec 参数化的最小客户端（`.qa/avc-1080p60-dmabuf-export/codec_client.py`，链取自矩阵 manifest 的
fixtures）交错 3 轮，两臂均 rc=0／自然 EOS／真实走 VE：

| codec | 帧 | fakesink VA／OMX | 差距 | filesink VA／OMX | 差距 |
| --- | ---: | --- | --- | --- | --- |
| AVC High 1080p60 | 150 | 107.774／112.789 | **−4.4%**（0.41 ms/帧） | 101.029／113.115 | −10.7%（1.06 ms/帧） |
| VP8 v0 1080p60 | 600 | 92.922／111.755 | **−16.8%**（1.81 ms/帧） | 87.074／120.227 | −27.6%（3.17 ms/帧） |
| MJPEG Baseline 1080p60 | 300 | 67.864／93.369 | **−27.3%**（4.02 ms/帧） | 64.549／93.873 | −31.2%（4.84 ms/帧） |

⇒ **VP8／MJPEG 的差距主要在解码侧**（不映射也差 16.8%／27.3%），与已优化到 −4.4% 的 AVC 形成对比。

**观察器相位（fakesink）**：VP8 `va_end` self **8.609 ms/AU**（`va_end` 9.304）、MJPEG `va_end` self
**10.440 ms/AU**；两者**都没有 `engine`／`wait`／`get`／`free`／`sleep` 事件**——钩子均已绑定
（`VideoEngineDecode`／`ioctl`／`nanosleep` 皆 `wrapped=1`）但零事件 ⇒ 这两个 codec 的 SDK 路径与 H.264
不同，`va_end` 内部目前无法归因，需先新增钩子。

**VP8 映射开销（已量化的可动项）**：600 AU 触发 **651 次 `mmap`（均值 0.446 ms、p50 0.535 ms）＋651 次
`munmap`（均值 0.180 ms）** ⇒ **1.085 次/AU、0.626 ms/AU**，另有 651 次 `fstat`、689 次 `close`。
空闲映射复用被 `h264_idle_enabled()` 限定为 `codec == CC_CODEC_H264` ⇒ **VP8 完全没有复用**；
MJPEG 仅 68 次 mmap／300 AU（已有 `jpeg_iova_reuse` 路径）。

⇒ 下一步候选：把空闲映射复用扩展到 VP8，遵循 H.264 Phase 1 的证据规则（实际绑定、SDK 与显示两侧归还、
同一 backing；VP8 侧现有 `vp8_confirmed`／`vp8_generation`），用两包交错 A/B＋矩阵 VP8 行像素（600/600）
验证，无端到端收益即回退。

#### 空闲映射复用扩展到 VP8——保留（2026-12-07，boot `08f1b4af…`，驱动 `5f766d0c…`）

**改动**：`h264_idle_enabled()` 的 codec 门禁由 `== CC_CODEC_H264` 放宽为 `H.264 | VP8`；开关按 codec 取
`LIBVA_CEDARC_H264_IOVA_REUSE`／`LIBVA_CEDARC_VP8_IOVA_REUSE`（默认同为 `w<=1920 && h<=1088`）。
**证据链完全不变**：pin 住的池＋generation、bind 时描述符校验、SDK `picture_returned`、显示侧
`get/put` 计数为 1 且与 `selected` 一致、`detached`、`pending/selected` 为空。VP8 的完成证明仍先要求
`vp8_confirmed`。其余 codec 仍关闭（测试断言 H.265 关闭、VP8 开启）。

| 证据 | 结果 |
| --- | --- |
| 结构（观察器，600 AU） | `mmap` 651 → **255**（1.085 → 0.425 次/AU）；mmap+munmap 0.679 → **0.253 ms/AU** |
| 两包交错 A/B（VP8，base `a349a4d9`／cand `5f766d0c`，3 轮） | fakesink 91.914 → **107.765 fps**（**3/3 轮全胜**，+17.2%，−1.60 ms/帧）；filesink 87.256 → **101.568 fps**（3/3，+16.4%，−1.61 ms/帧） |
| 矩阵 VP8 行 | **可见像素 600/600**；VA 98.309／97.477 对 OMX 110.109／109.848 ⇒ **−10.7%**（改前 −21%） |
| 同口径 VA↔OMX（VP8，候选） | fakesink 107.701／119.588 ⇒ **−9.9%**（改前 −16.8%）；filesink 100.706／118.756 ⇒ **−15.2%**（改前 −27.6%） |
| 完整矩阵（`matrix-vp8reuse-full2-20261207-191048`，rc=0） | 像素门禁全部等价（150/150×2、300/300×3、600/600×2、60/60×6、高 8 位 120/120×2）；AVC 1080p60 VA 75.853／75.784 对 OMX 79.797／77.354（−5.0%） |
| 宿主门禁 | `cargo test --lib` **53 passed**、`make rust-check-submit` **22 passed** |

**事故记录**：第一次完整矩阵被准入闸门 HOLD（rc=75，全部行 `NOT_RUN`）——原因是首行 probe 的 cleanup 阶段
`fuser` 与 `ps` **各自 5 秒超时**（板端当时过载，结束时 `load=4.43`），并非泄漏：
`refs=0`、`media=` 空、`pm0/pm2=suspended`、收尾 `stage_cleaned=1`。板端恢复后重跑一次即通过。

#### VP8／MJPEG 的 `va_end` 内部归因：墙钟 vs 线程 CPU（2026-12-07，驱动 `5f766d0c…`）

**为什么之前的钩子无效**：我方驱动用 `Handle::owned_symbol()`（`dlsym` ＋ `dladdr1(RTLD_DL_LINKMAP)`
校验符号归属）解析 `DecodeVideoStream`／`RequestVideoStreamBuffer`／`SubmitVideoStreamData`／
`RequestPicture`／`ReturnPicture`／`ResetVideoDecoder`——LD_AUDIT 的 `la_symbind64` 对 `LA_SYMB_DLSYM`
直接放行，且这些调用不经过 PLT ⇒ 钩不到；而 `VideoEngineDecode`（libvdecoder→libvideoengine 的内部调用）
在 VP8／MJPEG 路径上不被调用 ⇒ 零事件。**`dlsym` interposer 也不可行**：归属校验会让 codec 加载失败。

改用**签名无关**的归因：观察器变体 `observe-cpu.so` 在 `vaEndPicture` 上同时记录墙钟与
`CLOCK_THREAD_CPUTIME_ID`（fakesink，MJPEG 300 AU／VP8 600 AU）：

| codec | `va_end` 墙钟 | 线程 CPU | **等待（墙钟−CPU）** | CPU 占比 |
| --- | ---: | ---: | ---: | ---: |
| MJPEG Baseline 1080p60 | 10.140 ms/AU（p50 10.136） | **2.144 ms/AU** | **7.996 ms/AU** | **21.1%** |
| VP8 v0 1080p60（含空闲映射复用） | 7.898 ms/AU（p50 7.156） | **1.592 ms/AU** | **6.306 ms/AU** | 20.2% |

⇒ **MJPEG 的 `va_end` 79% 是等待**（VE/IO），与 AVC 的 `wait` 7.229 ms/AU 同性质——合同要求
`vaEndPicture` 同步到当前 AU 的真实完成、禁止跨帧流水，故这部分是**结构性**的，无驱动侧杠杆。
CPU 部分（MJPEG 2.144／VP8 1.592 ms/AU）包含驱动记账与 SDK 自身 CPU，**在现有可安全使用的仪器下无法再拆**
（拆开需要 hook 上述 `dlsym` 解析的 SDK 入口，而归属校验会阻止 interposer）。

同口径差距对照：MJPEG fakesink 差距 4.02 ms/帧——即便 CPU 部分全部可省，也只能覆盖其中 ≤2.1 ms，
其余属等待与客户端；⇒ **MJPEG／VP8 的解码侧差距判定为结构性＋SDK＋客户端，不再继续找驱动侧杠杆**。

---

## 收口整理（2026-12-07，boot `08f1b4af…`／kernel `…+syncdedup1+dmabatch2-aw2511`）

### 保留的三项改动（均未提交、未推送）

| # | 改动 | 结构证据 | 端到端证据 | 门禁 |
| --- | --- | --- | --- | --- |
| A | 只读解码镜像 unmap 跳过 `DMA_BUF_IOCTL_SYNC` END | `va_unmap` 0.625 → **0.179 ms/帧**（未覆盖 0.461→0.008，只剩 `munmap`） | filesink 轻客户端两包交错 A/B **6/6 轮全胜** 91.151 → **94.791 fps**（+4.0%，−0.421 ms/帧）；同窗口成对矩阵**不变**（中位 −0.25%，矩阵被 470 MB 落盘 I/O 主导） | 完整矩阵像素等价；编码回归 SHA 全同；`cargo test --lib` 53 passed、`rust-check-submit` 22 passed |
| B | 按 Surface 槽位缓存只读 CPU 映射（`fd`＋`fstat(dev,ino)` 身份校验，`destroy_surfaces` 释放） | `va_map` 0.960 → **0.537**（无 mmap）、`va_unmap` 0.169 → **0.012**（无 munmap）⇒ **−0.579 ms/帧** | filesink A/B **6/6 轮** 94.965 → **101.221 fps**（+6.6%，−0.651 ms/帧）；同窗口成对矩阵 VA 73.978 → **77.479**（+4.7%），VA↔OMX **−7.5% → −2.9%** | 完整矩阵像素等价（150/150·60/60·60/60·60/60·600/600·300/300）；编码回归 SHA 全同；53/22 passed |
| C | 空闲映射复用由 H.264 扩展到 VP8（证据链不变；按 codec 取 `LIBVA_CEDARC_{H264,VP8}_IOVA_REUSE`） | VP8 600 AU：`mmap` 651 → **255**（1.085 → 0.425 次/AU），mmap+munmap 0.679 → **0.253 ms/AU** | VP8 A/B **3/3 轮**：fakesink 91.914 → **107.765**（+17.2%，−1.60 ms/帧）、filesink 87.256 → **101.568**（+16.4%）；矩阵 VP8 行 VA 98.309／97.477 对 OMX 110.109／109.848（**−10.7%**，原 −21%） | 矩阵 VP8 **600/600**；完整矩阵像素全等价（含高 8 位 120/120×2）；53/22 passed |

### 被否决/回退的候选（附否决依据）

- **空轮询自旋（poll-spin）**：25 µs 真实自旋短于 SBM 发布延迟，`engine` 289→442、空探测 138→291、胶水 0.451→0.921 ms/AU；A/B 中位 +0.2% ⇒ 回退。
- **只读镜像同时跳过 START sync**：矩阵像素 **148/150**（基线 150/150）⇒ START invalidate 必需，回退。
- **把 START invalidate 挪到解码完成时**：每帧恰好 1 次 map（`va_map=150`/`va_end=150`）⇒ 映射客户端零节省；不映射客户端（`va_map=0`）每帧 +0.96–0.99 ms ⇒ 净亏损，不做。
- **非缓存（uncached）表面分配**：可省 invalidate，但客户端 3.13 MB/帧 memcpy 变非缓存读，拷贝路径大概率净亏损，未采纳。
- **把 `sbm-wakeup` 发布就绪原语引入默认 H.264 路径**：需要 interpose anchor（独立 .so＋`WAKE_RUNTIME_DIR`＋归属/RPATH 校验），与「默认构建不开唤醒」冲突；理论收益 ≤1.1%，低于 ±2% 墙钟噪声 ⇒ 不做。

### 当前差距（当前树驱动 `5f766d0c…`）

| 项 | fakesink（不映射） | filesink→`/dev/null`（走 map） | 矩阵同窗口 |
| --- | --- | --- | --- |
| AVC High 1080p60 | 107.774／112.789 ⇒ **−4.4%** | 101.029／113.115 ⇒ **−10.7%** | VA 75.853／75.784 对 OMX 79.797／77.354 ⇒ **−5.0%** |
| VP8 v0 1080p60 | 107.701／119.588 ⇒ **−9.9%** | 100.706／118.756 ⇒ **−15.2%** | VA 98.309／97.477 对 OMX 110.109／109.848 ⇒ **−10.7%** |
| MJPEG Baseline 1080p60 | 67.864／93.369 ⇒ **−27.3%** | 64.549／93.873 ⇒ **−31.2%** | 未做同窗口成对 |

- **MJPEG UHD 编码**：21.444 fps 对同 boot 原生 23.731 fps（**−9.6%**，计时边界不同）；分账显示 VE2 ≈70%、剩余在 SDK＋客户端。
- **四项功能缺口**（当前 boot 全为负）：HEVC Main10 `vah265dec` 0/120 `UNSUPPORTED_RT_FORMAT`（策略：维持 10-bit 入／8-bit 出）；
  H.264 High10 原生 CedarC 0 次解码完成（SDK/硬件）；HEVC Main 编码两包同 `rc=218`（SDK）；
  MPEG‑2 Main 因 VA 无 `temporal_reference` 且 fixture 以 B 帧为主（接口级；仅独立 I 图像、显式 opt-in、不上报）。

### 归因边界（已查清）

- `va_end` 内部：**MJPEG 79% 是等待**（墙钟 10.140／线程 CPU 2.144／等待 7.996 ms/AU），VP8 80% 是等待（7.898／1.592／6.306），
  AVC `wait` 7.229 ms/AU ⇒ 合同要求每 AU 同步到真实完成、禁止跨帧流水，属**结构性**。
- SDK 入口（`DecodeVideoStream` 等）由 `owned_symbol()`（`dlsym`＋`dladdr1(RTLD_DL_LINKMAP)` 归属校验）解析，
  **不经过 PLT，LD_AUDIT 钩不到；`dlsym` interposer 会因归属校验使 codec 加载失败** ⇒ 现有安全仪器下无法再拆 CPU 部分。
- 观察器变体：`observe-sync.so`（记录全部 ioctl）、`observe-sync2.so`（＋`mmap64`）、`observe-cpu.so`（＋`va_end` 线程 CPU）。
- 板端负载在 0.2–4.4 之间波动 ⇒ **报差距必须用同窗口成对/交错数据**；一次完整矩阵曾因板端过载
  （`fuser`/`ps` 各 5 s 超时）被准入闸门 HOLD（非泄漏），恢复后重跑通过。

#### MPEG‑2 独立 I 图像 opt-in 边界取证（2026-12-07，boot `08f1b4af…`，驱动 `5f766d0c…`）

**代码定义的边界**（`src/va_driver.rs:329`、`src/va_caps.rs:44-58`、`src/cedar_decoder_stream.rs:835/1335/1683-1691`、`src/mpeg2.rs:229-262`）：

- 能力：`LIBVA_CEDARC_MPEG2=1` 且 codec 可加载才置 `CC_CAP_MPEG2`（默认不上报）。
- **上报的 profile 只有 `VAProfileMPEG2Simple`（libva 0）**——`PROFILES` 里没有 `VAProfileMPEG2Main`（libva 1）。
- 尺寸：`(w|h) & 31 == 0 && w <= 704 && h <= 576`。
- 每 AU 必须是**自包含 I 图像**（`self_contained_mpeg2_i`：恰好一个序列头 → 一个 I 图像头 → slice）；
  后续 AU 前 `reset(decoder)`＋`reap_slots`；`pack(allow_b=false)` 只接受 `tr==0` 的 I 图像（P→EINVAL、B→ENOTSUP）。

**板端实测**（ffmpeg 7.1.5 `-hwaccel vaapi`，704×576；软件参考逐字节比对；VE IRQ 增量判定是否真走 VE）：

| 条件 | 结果 | 判定 |
| --- | --- | --- |
| 不设 env（Simple 全 I／Main GOP） | `Failed setup for format vaapi: hwaccel initialisation returned error`，60 帧输出 SHA 与软件参考相同，`irq_ve0=0` | 能力不上报 ⇒ **软件回退** |
| env=1 ＋ **Main** GOP（39B/3I/18P） | `Codec mpeg2video profile 4 not supported for hardware decode`（profile 4 = FF_PROFILE_MPEG2_MAIN），`irq_ve0=0` | **`VAProfileMPEG2Main` 不在上报列表** ⇒ 软件回退 |
| env=1 ＋ **Simple** 全 I（60 I） | hwaccel **被接受**、**`irq_ve0=6`（真走 VE）**，但 `AVHWFramesContext: Failed to create image for surface 0x2: 20 (the requested function is not implemented)` → `Failed to transfer data to output frame: -5` → **0 帧、rc=251** | opt-in 窄路径能进 VE，但**输出转存失败** |

**根因（跨 codec 的客户端模型边界）**：`vaCreateImage`／`vaGetImage`／`vaPutImage`／`vaPutSurface`／
`vaSetImagePalette` 在 `src/va_driver.rs:683-694` 由 `unsupported!` 宏生成 ⇒ 一律 `UNIMPLEMENTED`。
ffmpeg 的 VAAPI 硬解在把解码表面转到系统内存时需要 `vaCreateImage`/`vaGetImage` ⇒ **对所有 codec 都会失败**；
这与矩阵里 legacy `vaapih264dec` 0/150（`vaCreateImage` UNIMPLEMENTED）一致。我方已验证的消费模型是
`vaDeriveImage`＋`vaMapBuffer`（GstVA）与不转存的 `wrapped_avframe -f null`。

⇒ 结论：MPEG‑2 缺口 = ① 默认不上报（策略）＋ ② opt-in 只覆盖 **Simple**（Main 不上报）＋
③ 板端没有 `vampeg2dec`/`vaapimpeg2dec` 元素、而 ffmpeg 路径被未实现的 `vaCreateImage`/`vaGetImage` 阻断
⇒ **在本板上无法用现有客户端把 MPEG‑2 解码端到端跑通**；维持「仅独立 I 图像、显式 opt-in、不上报」。

#### 实现 `vaCreateImage` / `vaGetImage`——打通 ffmpeg VAAPI 硬解→系统内存（2026-12-07，驱动 `8909dd36…`）

**问题**：两者原先由 `unsupported!` 宏生成（`UNIMPLEMENTED`）。ffmpeg 的 `vaapi_map_to_memory` 走
`vaCreateImage`＋`vaGetImage`，因此**所有 codec** 的「VAAPI 硬解 → 系统内存」都被阻断
（此前矩阵里 legacy `vaapih264dec` 0/150「`vaCreateImage` UNIMPLEMENTED」即此因）。

**实现**：`create_image` 分配一个**拥有自己 CMA DMA-BUF 的 image 槽位**（`image_owned`；
`upload_state=CmaNeedsWrite`，`read_only=false`，`restore_native=false`，id/image/buf 各占一个 `last_id`）；
`get_image` **不取源表面租约**，直接 `upload_map(src, Read)`＋`upload_map(dst, Write)`、按矩形逐行
memcpy（要求 x/y 为偶数、矩形在两侧 pitch/height/size 内；split-10/Main8 源返回 `UNIMPLEMENTED`），
两侧各自 `upload_end`＋`munmap`，成功后置 `CmaReady`。`derive()`／`begin()`／`retire_upload_mapping()`
对 `image_owned` 槽位拒绝，`release_image()` 释放其 backing 并清槽位。

| 证据 | 结果 |
| --- | --- |
| 宿主门禁 | `cargo test --lib` **53 passed**、`make rust-check-submit` **22 passed** |
| **ffmpeg VAAPI 硬解→系统内存（AVC 1080p60，150 帧）** | rc=0、150 帧、**SHA `bdce927d…` 与软件参考逐字节相同**、`irq_ve0=150`（真走 VE）⇒ **bit-exact** |
| **legacy `vaapi*dec` 首次可用**（成对单行：AVC High 1080p30 四片） | base 0/60（`vaCreateImage` UNIMPLEMENTED）→ cand **60/60 帧 · 可见像素 60/60**（39.1 fps） |
| 完整矩阵（`matrix-getimage-full2-20261207-203350`，rc=0） | 像素门禁 **150/150×3、300/300×3、600/600×2、60/60×8、高 8 位 120/120×2 全部等价**（门禁行数 15→18，legacy 行现在也出帧并过像素核对）；无 `vah264dec` 计时失败、无 HOLD |

**一次瞬时**：首次完整矩阵里四片行 `vah264dec` 第 1 轮 `rendered 22/60`（同时 OMX 侧「像素匹配 59/60」、
该行被标为表面吞吐诊断）；同会话成对复测与再次完整矩阵**均未复现**。
**风险提示**：legacy `vaapi*dec` 现在会真正运行并消耗 VE/CMA，改变了矩阵批次的资源画像。

**MPEG‑2（opt-in，仍不上报）**：现在可经 ffmpeg VAAPI 解码 **60/60 帧**（此前 0 帧）、`irq_ve0=180`，
但与软件参考**不 bit-exact**：**Y/UV 最大绝对差均为 1**，差异字节 Y 0.157%／UV 0.312%，
PSNR 平均 74.94 dB（y 76.16／u 72.70／v 73.75）⇒ 按规范需以**同流原装 OMX 可见像素**为基准复核后才能定性，
在此之前维持「仅独立 I 图像、显式 opt-in、不上报」。

#### MPEG‑2（opt-in）像素定性：以同流原装 OMX 为基准（2026-12-07，驱动 `8909dd36…`）

三方对比（704×576、`VAProfileMPEG2Simple`、全 I、60 帧；我方 VA 经 ffmpeg `-hwaccel vaapi`＋opt-in；
OMX 经 `filesrc ! mpegvideoparse ! omxmpeg2videodec ! videoconvert ! I420`；软件参考经 ffmpeg）：

| 对比 | 结果 |
| --- | --- |
| **VA vs OMX（基线）** | **Y max=0、UV max=0、0 差异字节（60 帧）⇒ 与原装 OMX bit-exact** |
| VA vs 软件参考（诊断） | max=1，差异字节 Y 0.1573%／UV 0.3115% |
| OMX vs 软件参考（诊断） | **与上一行完全相同**（max=1、同计数）⇒ ±1 是硬解与软解的已知舍入差，OMX 亦然 |

⇒ 该窄路径（`VAProfileMPEG2Simple`、仅独立 I 图像、≤704×576 且 32 对齐、显式 opt-in）的像素正确性已按规范
以 OMX 可见像素为基准确立。**仍维持默认不上报**：`VAProfileMPEG2Main` 不在 `PROFILES`；P/B 被
`pack(allow_b=false)` 拒绝；板端无 `vampeg2dec`／`vaapimpeg2dec` 元素。

#### 实现 `vaPutImage`（2026-12-07，驱动 `c7aa6445bba8be45`）

**可行性依据（实测）**：板上 `libavutil.so.59` 导入 `vaPutImage`（同时导入 `vaDeriveImage`／`vaGetImage`／`vaCreateImage`，
其余 ffmpeg 库均不导入）；ffmpeg 7.1 `libavutil/hwcontext_vaapi.c` 中它只在 `vaapi_unmap_frame()` 里调用，
条件是「写映射且非 direct（未 derive）」，即 `av_hwframe_map(READ|WRITE)` 或 derive 不可用时的上传路径。
两个 GStreamer VA 插件在本板均为 **0 features**，`libgstva-1.0.so` 虽导入 `vaPutImage` 但无元素可用。

**实现**（`src/va_driver/upload.rs`，vtable 由 `unsupported!` 桩改为真实入口）
- 源必须是 `vaCreateImage` 创建的 image（`image_owned`），目标必须是本驱动自有的表面；角色不可互换。
- **不做缩放、不做格式转换**：`dest_w/src_w`、`dest_h/src_h` 必须相等，偏移必须为偶且非负，矩形必须落在
  image 与表面几何内（先做纯几何校验，再触碰描述符）。
- 目标**按需分配自己的 CMA backing**（与 `vaDeriveImage` 相同）：`vaCreateSurfaces` 的表面初始 `fd=-1`，
  而写映射的客户端不会先 derive 目标表面；写完成后 `CmaNeedsWrite → CmaReady`，这样它才可作为编码输入。
- 所有权护栏：构造中／已导出／编码器重建持有／已派生租约／已映射／编码器在飞 → `SURFACE_BUSY`；
  导入对象、split‑10／Main8／Main10 目标、legacy 解码表面、仍被解码器持有的画面 → `UNSUPPORTED_MEMORY_TYPE`；
  native/system DMA-BUF → `UNSUPPORTED_MEMORY_TYPE`；源 image 仍在映射 → `SURFACE_BUSY`。
- 映射与拷贝：源 `Read`、目标 `Write`，逐行拷 Y 与交错 UV，写侧 `DMA_BUF_IOCTL_SYNC END` 后再 munmap。

**板端验证（`.qa/avc-1080p60-dmabuf-export/put_image_qa.c`，`RESULT: PASS (0 failures)`）**
- 整帧 put + `vaGetImage` 回读：**0 mismatch**；
- 子矩形（源 64,64 128×128 → 目标 96,96）：补丁区等于**源矩形**内容、其余保持原图案（**0 mismatch**）；
- 7 项拒绝状态码精确匹配：缩放／奇偏移 → `18 INVALID_PARAMETER`；源或目标矩形越界 → `19 RESOLUTION_NOT_SUPPORTED`；
  派生 image 作源 → `8 INVALID_IMAGE`；目标已被租约占用 → `16 SURFACE_BUSY`；租约释放后再次 put → `0`。
- 宿主契约单测 `put_image_refuses_everything_but_an_owned_surface_and_created_image`（含按需分配失败 `ALLOC`）。

**未做／边界**：`vaPutSurface` 仍为 `UNIMPLEMENTED`——无窗口系统的 DRM 显示没有 drawable，实现它等于扩报能力。
ffmpeg CLI 的 `hwmap` 尝试**未进入 VAAPI 帧上下文**（日志 `h264 (native) -> wrapped_avframe (native)`，
`hwmap` 对软件帧返回 ENOSYS），因此本次未用它验证 put 路径；`vaPutImage` 的正确性证据是上面的聚焦客户端。
门禁：`cargo test --lib` 54 passed、`make rust-check-submit` 23 passed、`make rust-check-encode` rc=0
（`rust-check-codecs` 仍因容器无 `ffmpeg` 而 rc=2，既有环境缺口）。

#### 全宽 `vaGetImage`／`vaPutImage` 整平面复制短测（已否决，2026-12-10）

候选只对 `x=0`、目标 `x=0`、宽度等于 pitch 且源目标 pitch 相同的 NV12
平面，把逐行 `copy_nonoverlapping` 合并为 Y、UV 各一次。任意 crop、不同 pitch、
旋转或尺寸转换仍保留原逐行路径，像素字节和同步括号不变。

使用 stock FFmpeg 7.1.6 的 VAAPI 解码和 `hwdownload,format=nv12`。按
FFmpeg 的 `AV_HWFRAME_MAP_READ` 路径，这里实际调用 `vaGetImage`。MJPEG
1080p60 源循环为 600 帧，取第 300→600 帧尾窗，baseline／candidate 三对交错：

| 臂 | 三轮 fps | 中位 | 最慢 |
| --- | --- | ---: | ---: |
| baseline `858daad1…` | `59.313380／58.638273／58.664182` | 58.664182 | 58.638273 |
| candidate `2456780c…` | `59.732182／59.483852／58.680090` | 59.483852 | 58.680090 |

三对均为正，但逐对中位仅 **+0.706%**、最慢轮 **+0.071%**，低于保留阈值。
每臂前 60 帧 `framemd5` 完全一致，所有运行 rc=0／600帧，VE2 不变，
批末 `refcnt=0`、VE0/VE2 suspended、无设备和媒体进程。fast path 已撤回，
主树恢复到 baseline 包 `858daad1…`。证据在
`.qa/get-put-contiguous-copy-20261210/`。

##### 解码侧重新准入与硬件解码实证（2026-12-08，boot `95c86726…`，驱动 `0455b84cc8f61c18`）

解码侧不再依赖 `/dev/cedar_dev_ve0`（我们代码不打开任何 `cedar_dev*` 节点，只有编码用 `VE2`；
SDK 走 `/dev/cedar_dev`）。同一批次内完成准入与实证：

- 准入：`refs=0`、无设备持有者、无媒体进程、`CmaFree 53,760 kB`、`/dev/cedar_dev` + `/dev/cedar_dev_ve2`
  （**无 ve0**）。OMX gst 元素在**默认配置查找**下为 0 features（插件找 `gstomx.conf`，板上厂商文件名为 `gstomx-allwinner.conf`；
用进程私有 `GST_OMX_CONFIG_DIR` 即可注册 13 个元素，见本文「OMX 对照打通」一节；此处的 `omxh264videodec`/
`omxhevcvideodec`/`omxmpeg2videodec`/
  `omxmjpegvideodec`）**OMX 对照已于 2026-12-08 打通并量化（见「OMX 对照打通」一节）。**
- `vainfo`：HEVC 解码只上报 **3840×(2160..2176)**；`VAProfileHEVCMain`／`Main10` 均有 `VLD`；
  `MPEG-2 Main` 不在列表；HEVC 编码 `EncSlice` 未上报（opt-in）。

| 样片 / 口径 | 结果 | `cedar_dev` IRQ |
| --- | --- | --- |
| H.264 High 1080p60（`bbb_sunflower_1080p_60fps_normal.mp4`，前 120 帧） | **rc=0，硬件解码成立** | **+131** |
| HEVC Main 8-bit UHD（`Test Jellyfin 4K HEVC 8bit 40M.mp4`） | `vaEndPicture` 报 `23 (internal decoding error)` | **+0** |
| HEVC Main 8-bit UHD（现场生成合规片：libx265 `bframes=0:slices=1:wpp=0`，Main 3840×2160） | 解码推进后输出转移失败：`Failed to read image from surface: 20 (not implemented)` | +9 |
| HEVC Main10 UHD（`Test Jellyfin 4K HEVC 10bit 40M.mp4`，读回/无读回两口径） | 驱动打印 `cedarc HEVC Main10 I/P: decode failed token=1 rc=5 bound=0`，`vaEndPicture` 23 | **+0** |

**要点**
- Jellyfin 8-bit 样片经 `trace_headers` 确认**在已验子集内**（Main、3840×2160、`has_b_frames=0`、
  `first_slice_segment_in_pic_flag=1`、slice_type 2→1 即单片 I/P），仍被拒 ⇒ 不是子集越界。
- 读回路径 `vaGetImage` 未实现（20）与文档既有已知限制一致（GstVA 功能轮 `vaGetImage` 成功次数为 0）；
  文档的 HEVC 验收走的是 `vaDeriveImage` + 只读映射与「无读回」口径。
- **HEVC Main8/Main10 在本 boot 均不能完成解码**，需先判定是文档记录的 HEVC 运行库兼容问题
  （`pMetaData` 64 B 对 24,856 B、共用 HEVC 插件 `libawh265.so` 容量要求）还是新问题。
- 板端 boot 每批次更换（本次 uptime 仅 44 s），**跨批次不可做同 boot 比较**。

##### HEVC 解码读回阻断点定位（2026-12-08，多 boot 复核）

上一节「HEVC Main8/Main10 在本 boot 均不能完成解码」**需要修正**：跨 4 个 boot 复测后，
真实情况是**解码本身能推进，阻断在输出读回**。

| boot | 口径 | 结果 |
| --- | --- | --- |
| `027fdd3f…` | H.264 1080p60 **读回**（`-hwaccel_output_format nv12 -f null`） | **rc=0、IRQ +131**（线性 NV12 读回可用） |
| `95c86726…` | HEVC Main8 Jellyfin / 合规片 / Main10 | Main8 Jellyfin 解码失败（23、IRQ +0）；合规片与 Main10 推进后读回失败 |
| `0617acea…` | Main8／Main10 Jellyfin（length4 与 annexb 两口径） | **解码推进（IRQ +9）**，均止于 `Failed to read image from surface 0x2: 20`；我方 Annex B 合成片反而解码失败（`no valid completion token=1 rc=5`＝`VDECODE_RESULT_NO_BITSTREAM`） |
| `034ff8ae…` | 无读回变体 `-extra_hw_frames 1/2`、`-threads:v 1` | 全部 `frame=0` 且仍触发读回；`-extra_hw_frames 2` 转为解码失败（rc=5）；H.264 同口径 rc=0、`frame=120`、IRQ +131 |

**精确阻断点**：`src/va_driver/upload.rs:631-634` 的 `vaGetImage` 显式拒绝 HEVC/VP9 P2 目标表面——

```rust
// Split-10 and Main8 layouts are not linear NV12; they stay unimplemented.
if (*src).vp9_p2_target || (*src).hevc_main8_target || (*src).hevc_main10_target {
    return UNIMPLEMENTED;
}
```

**后果**：原版 FFmpeg 7.1.5 对 HEVC **即使使用 `wrapped_avframe -f null` 也会发起表面→系统内存转移**
（与 H.264 不同），因此 HEVC 在标准客户端下拿不到任何输出帧；已验消费模型
（`vaDeriveImage`＋`vaMapBuffer` 的 GstVA、以及不转存口径）之外的**软件读回消费者全部被阻断**。

**下一步（可实施）**：为 `hevc_main8_target`（线性 NV12 绑定布局，按可见区裁剪）与
`hevc_main10_target`（同一对象的高 8 位只读视图，`>>2` 口径）实现 `vaGetImage` 矩形拷贝，
按 AGENTS 需完整验证（逐帧像素对软件参考、Main10 `>>2`、帧数/PTS/自然 EOF、回归）后才能默认启用。

##### `vaGetImage` 读回扩展到 HEVC Main8 / Main10（2026-12-08，驱动 `30e70cb13d176f97`）

`src/va_driver/upload.rs` 原先对 `hevc_main8_target`／`hevc_main10_target`／`vp9_p2_target`
显式 `return UNIMPLEMENTED`（注释：Split-10 与 Main8 布局非线性 NV12），这正是原版 FFmpeg
对 HEVC 拿不到任何输出帧的原因。现改为：

- 只允许**可见矩形**（Main8/Main10 = `HEVC_MAX` 3840×2160；P2 = `CC_VP9_P2_WIDTH×HEIGHT`），
  Main8 的 2176 物理行填充与 split-10 的 lower2 尾区不会被读出；
- 要求目标是**已完成解码**（`token > 0`、`!constructing`、`result == 0`，并复用
  `hevc_main8_surface()`／`split10()` 校验），与 PRIME2 导出路径一致，否则返回 `DECODE`；
- 拷贝仍走既有 `upload_map(Read)` → 目标 image（`vaCreateImage` 自有 CMA）→ `upload_end` 路径，
  **不新增分配、不做格式转换、不写回目标表面**。

**同批次验证（boot `034ff8ae…`、kernel `…dmabatch2-aw2511`、`refs=0`）**

| 项 | 结果 |
| --- | --- |
| HEVC Main8 UHD 读回全量解码（自然 EOF） | **rc=0、frame=1797、`cedar_dev` IRQ +1797**（33 fps） |
| HEVC Main10 UHD 读回全量解码（自然 EOF） | **rc=0、frame=1797、IRQ +1797**（29 fps；`HEVC I/P IOVA: cache=1 get=1050 free=1050 hits=747 free_errors=0`） |
| H.264 1080p60 读回全量（对照） | rc=0、frame=38072、IRQ +38072（78 fps） |
| Main8 逐帧 MD5（前 8 帧，VA vs 软件参考） | `be711094ed495a97` = `be711094ed495a97` → **MATCH** |
| Main10 主机 numpy 比对（前 2 帧，VA NV12 vs 软件 yuv420p10le `>>2`） | **frame 0 / frame 1 均 bit-exact MATCH** |
| 编码回归 avc720 / avc1080 / jpeg720 | `da6757db5a522eee` / `f2a2350217c5c4a1` / `642f3e1ab4f5bfc4` 与文档基线逐位一致，60 帧、strict_decode=ok |
| 门禁 | `rust-check-submit` rc=0（23 passed）、`rust-check-encode` rc=0（三项 PASS） |

**未验证**：`vp9_p2_target` 走同一代码路径，但**本轮未做板验**，按规范不视为已启用。
此前记录的「ffmpeg 读回对所有 codec 都会失败」「GstVA 功能轮 `vaGetImage` 成功次数为 0」
对 HEVC Main8/Main10 已不再成立（历史条目保留不改写）。

##### VP9 Profile 2 读回板验（2026-12-08，驱动 `30e70cb13d176f97`，boot `034ff8ae…`）

上一节标注「`vp9_p2_target` 未验证」现已补齐。样片由主机 `libvpx-vp9` 现场生成
（可复现命令，产物只留本地）：

```
ffmpeg -f lavfi -i "testsrc2=size=3840x2160:rate=60" -frames:v 120 -pix_fmt yuv420p10le \
  -c:v libvpx-vp9 -profile:v 2 -b:v 50M -g 120 -keyint_min 120 \
  -deadline realtime -cpu-used 8 -auto-alt-ref 0 -lag-in-frames 0 \
  -row-mt 0 -tile-columns 0 -tile-rows 0 -frame-parallel 0 -f ivf vp9-p2.ivf
```

`ffprobe`：VP9 **Profile 2**、3840×2160、`yuv420p10le`、60 fps、120 帧；SHA `4fe3428934ea575b`（8,512,286 B）。

| 项 | 结果 |
| --- | --- |
| 读回全量解码（自然 EOF，文档输入约束 `-nofind_stream_info -threads:v 1`） | **rc=0、frame=120、`cedar_dev` IRQ +120**（每帧一次 VE 中断） |
| 主机 numpy 比对（前 2 帧，VA NV12 vs 软件 `yuv420p10le` `>>2`） | **frame 0 / frame 1 bit-exact MATCH** |
| PTS 对照（前 8 帧，VA vs 软件） | **MATCH**：`0,1,2,3,4,5,6,7` |

⇒ `vaGetImage` 新增路径的三个目标类型（`hevc_main8_target`／`hevc_main10_target`／`vp9_p2_target`）
均已板验通过。

##### MPEG‑2 已验窄路径在当前驱动的回归（2026-12-08，驱动 `30e70cb13d176f97`，boot `0cf6b325…`）

本会话新增 `vaGetImage` 读回后复核 MPEG‑2 opt-in 窄路径（`LIBVA_CEDARC_MPEG2=1`）：

| 用例 | 结果 | `cedar_dev` IRQ | 像素 vs 软件 |
| --- | --- | --- | --- |
| 既有已验片源 `.qa/mpeg4-fixtures/mpeg2-i.mkv`（Simple 320×256 全 I） | rc=0、frame=1 | **+3**（真走 VE） | 474 处差异、**max_abs_diff=1**（与既有记录一致） |
| 新做 Simple 704×576 全 I（60 帧） | **rc=0、frame=60** | **+180**（与既有 60 帧/180 中断记录一致） | 前 2 帧各约 1300 处差异、**max_abs_diff=1** |
| 对照：不设 opt-in | `Failed setup for format vaapi` → 软件回退 | +0 | — |

**可复现的 Simple 片源做法**（ffmpeg `mpeg2video` 恒写 Main@ML）：把每个 sequence extension
（`00 00 01 B5`，`extension_start_code_identifier == 1`）后的 `profile_and_level_indication`
改为 Simple——该字段跨 **byte[i+4] 低 4 位（profile_idc）+ byte[i+5] 高 4 位（level_idc）**，
原值 `0x48` = Main@ML，置 `byte[i+4] = (byte[i+4] & 0xF0) | 0x05` 后 ffprobe 报 `Simple`。

**MPEG‑2 Main 维持已定论的负结果**（2026-12-07，实验已回退）：`VAPictureParameterBufferMPEG2`
**没有 `temporal_reference` 字段**、FFmpeg 只传 slice 数据，而我方驱动要从 VA 参数重写图像头；
含 B 帧时锚点显示位置在其 B 帧到达前不可知 ⇒ 标准 VA-API 内无法由本驱动关闭，需设计变更。
`vainfo` 默认仍无 MPEG‑2 行，opt-in 仅 `VAProfileMPEG2Simple`。

##### 解码吞吐同 boot 交错 A/B：本会话改动是否劣化（2026-12-08，boot `0cf6b325…`）

A＝本会话前已验证驱动 `0455b84cc8f61c18`（决定 B），B＝当前 `30e70cb13d176f97`（＋`vaGetImage` 读回）。
口径：原版 FFmpeg `-c:v wrapped_avframe -f null`，进程启动到退出计时，三轮交错（奇偶轮换序）。

| codec | A 中位／最慢 | B 中位／最慢 | 配对胜负 | `cedar_dev` IRQ/轮 |
| --- | --- | --- | --- | --- |
| AVC High 1080p60（BBB 前 360 帧） | 71.556／69.552 | 71.174／65.324 | 中位持平（B 有一轮离群） | 371 |
| VP8 v0 1080p60（全 600 帧） | 79.166／74.303 | **81.389／79.660** | **B 3/3 轮更快（+2.8%）** | 1200 |
| MJPEG Baseline 1080p60（全 300 帧） | 55.381／53.667 | **57.186／52.966** | B 2/3 轮更快（+3.3%） | 300 |

**结论：本会话改动未劣化解码吞吐**（VP8/MJPEG 反而略快）。全部轮次 `rc=0`、IRQ 与帧数成比例（真走 VE）。

**但本 boot 的绝对值不可与文档基线比较**：MJPEG 两种口径复测出现 **3× 离群**——

| 轮 | 无读回 | 读回（`-hwaccel_output_format nv12 -f null`） |
| --- | --- | --- |
| 1 | 56.721 fps | **20.570 fps** |
| 2 | **20.074 fps** | 54.615 fps |
| 3 | 58.286 fps | 51.822 fps |

两种口径**交替**出现慢轮（14.5 s 对 5.3 s），且 `JPEG_IOVA get=1 free=1 hits=299 free_errors=0`
证明映射复用正常生效 ⇒ 属**外部瞬时干扰**（板上另一会话在 `192.168.2.237` 做内核实验并重启）。
在约 33% 离群率下三轮不足以判定；**需安静窗口 + ≥7 轮并报告离群数**后，才能与文档基线
（AVC 73.316／73.222 或 85.2、VP8 77.793／77.717、MJPEG 88.028／87.527）做同口径比较。

##### 解码吞吐 7 轮交错 A/B（本会话改动是否劣化，2026-12-08，boot `0cf6b325…`）

A＝本会话前 `0455b84cc8f61c18`（决定 B）／B＝当前 `30e70cb13d176f97`（＋`vaGetImage` 读回）。
口径：原版 FFmpeg `-c:v wrapped_avframe -f null`，进程启动到退出计时，7 轮交错（奇偶换序），
42 次运行全部 `rc=0`、IRQ 与帧数成比例、boot 全程未变、在线会话数恒为 3。

| codec | A 中位／最慢 | B 中位／最慢 | B vs A | vs 文档基线 |
| --- | --- | --- | --- | --- |
| AVC High 1080p60（BBB 前 360 帧） | 70.025／24.027（**1 离群**） | 70.561／68.415（0 离群） | **+0.8%** | −4.5%／−3.8%（对 73.316） |
| VP8 v0 1080p60（600 帧） | 79.893／77.851 | 80.699／79.020 | **+1.0%** | +2.7%／+3.7%（对 77.793） |
| MJPEG Baseline 1080p60（300 帧） | 56.138／53.629 | 56.657／55.721 | **+0.9%** | **−36.2%**（对 88.028） |

**结论**：本会话改动**未劣化**任何一项（三项 B 均略高，差异 ≤1%）；42 次运行仅 1 次离群
（AVC r1-A 24.0 fps，其前后 `sudo` 活动为 0、boot 未变）。
**MJPEG 仍比文档基线低约 36%**（读回与无读回两种口径都如此，且 `JPEG_IOVA get=1 free=1 hits=299`
证明映射复用生效）——这是**未解释的真实缺口**，需先排除样片差异（本次样片为主机新生成，
约 59 Mbps／300 帧；文档基线样片为 60 Mbps／300 帧）。

**测量纪律提醒**：本批的 `sudo90s` 标记被**我自己的 `sudo journalctl` 查询污染**
（每次标记都会写一条 `COMMAND=…journalctl`），因此"干净轮次"过滤失效；后续批次已改为
`grep -v journalctl` 排除自身。离群判定、boot 恒定与会话数仍可用。

##### MJPEG 解码 −32% 差距的归因：与本会话改动无关（2026-12-08，boot `0cf6b325…`）

用**文档基线样片** `.qa/omx-full-inputs/mjpeg-baseline-420-1080p60-300f.avi`
（36,531,364 B，SHA `10e1327e00543fb1`，1080p60／300 帧／`yuvj420p`）做同 boot 交错 A/B，
A＝本会话前基线包 `getimage.deb`（驱动 `8909dd36459ec801`），B＝当前 `30e70cb13d176f97`：

| 口径 | A 中位／最慢 | B 中位／最慢 | 文档基线（`0.1.0-9` 期） |
| --- | --- | --- | --- |
| 读回（文档口径） | **60.302**／58.083 | **60.976**／18.017（1 离群） | 88.028／87.527 |
| 无读回 | **60.606**／60.132 | **61.187**／59.761 | — |

**结论**：A 与 B 相等（≈60 fps）⇒ **−32% 的差距不是本会话改动引入的**，它在本会话之前的
基线包中已存在。样片只解释约 +5 fps（自生成片 56 → 文档片 61），其余差距需在
`0.1.0-9` → `0.1.0-16~getimage1` 之间做**历史二分**（本地暂无该区间包），或核对
88.028 记录时的 boot／内核／口径（是否预热、帧数、计时边界）。

##### MJPEG 解码差距的历史二分：旧包在本板无法被原版 FFmpeg 消费（2026-12-08，boot `0cf6b325…`）

用 `.qa/radxa-devcon-build.22hfwrss/packages/` 的历史包与当前包做同 boot 4 臂交错（文档基线样片
`mjpeg-baseline-420-1080p60-300f.avi`，各 5 轮）：

| 臂 | 驱动 SHA | 读回口径 | 无读回口径（`wrapped_avframe -f null`） |
| --- | --- | --- | --- |
| `0.1.0-9` | `c6be003b7e1ebfc5` | rc=218、`Failed to transfer data to output frame: -38` | rc=234、`… -22` |
| `0.1.0-10` | `67c31bb71cc660c4` | 同上 | 同上 |
| `0.1.0-11` | `4dce9a6607ca458d` | 同上 | 同上 |
| 当前 `0.1.0-16~hevcget1` | `30e70cb13d176f97` | rc=0、中位 **61.212**（1 离群） | rc=0、中位 **61.450**（1 离群） |

**结论**
- 旧包在本板 + 原版 FFmpeg 7.1.5 下**两种口径都无法消费**（读回未实现；即使 `wrapped_avframe`
  也被迫走转移并失败），因此**无法用它们复现文档记录的 88.028／87.527**。
- 现有可复现事实：当前驱动在该文档样片上稳定 **≈60–61 fps**（两种口径、10+ 轮一致），
  且与本会话前的基线包 `getimage.deb`（`8909dd36459ec801`）**相等** ⇒ 差距**不是本会话引入**。
- 该 −32% 差距的成因仍**未定位**：可能是 `0.1.0-9` 之后某次改动，也可能是 88.028 记录时的
  客户端/环境差异（旧包在本板已不可运行，无法直接验证）。下一步应做**当前 MJPEG 解码的逐帧相位分解**
  （VE 等待 vs map/unmap vs 尾部），与文档已有的 AVC 分账（map 1.00／queue 0.33／decode 6.94／tail 0.91 ms）对照。

##### MJPEG 解码逐帧相位分解（2026-12-08，boot `0cf6b325…`，临时探针已撤回）

临时 env 门控探针（`LIBVA_CEDARC_DEC_PHASE_TRACE=1`，驱动 `9e0e7af75f927cc4`）测量驱动侧
`vaBeginPicture`／`vaRenderPicture`／`vaEndPicture` 与流式解码内 `queue_au`／decode 轮询（VE 等待）。
每 100 帧取平均；样片为文档基线 `mjpeg-baseline-420-1080p60-300f.avi` 与 BBB 1080p60（前 360 帧）。

| codec／口径 | 墙钟/帧 | begin | render | end | stream queue | stream decode（VE 等待） | 驱动内合计 | **驱动外** |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| MJPEG 无读回 | 16.31 ms | 0.010–0.020 | 0.030–0.036 | **8.449–8.483** | 0.115–0.123 | **8.014–8.040** | ≈8.50 | **≈7.8 ms** |
| MJPEG 读回 | 16.09 ms | 0.010–0.017 | 0.030–0.034 | 8.445–8.495 | 0.113–0.122 | 8.032–8.071 | ≈8.50 | ≈7.6 ms |
| AVC 无读回 | 14.17 ms | 0.016–0.106 | 0.008–0.020 | 7.903–8.837 | 0.195–0.259 | 6.288–7.545 | ≈8.2–8.9 | ≈5.3–6 ms |
| AVC 读回 | 14.14 ms | 0.017–0.114 | 0.012–0.015 | 7.632–9.002 | 0.205–0.267 | 6.287–7.694 | ≈8.2–9.0 | ≈5.2–6 ms |

**探针可信度**：AVC 侧复现了文档既有分账（queue 0.20–0.27 对文档 0.33；decode 6.29–7.69 对文档 6.94；
`end − (queue+decode)` ≈1.3–1.5 ms 对文档 map 1.00＋tail 0.91）。

**结论**
- MJPEG 驱动内 8.5 ms/帧中 **8.0 ms（94%）是 VE 完成等待**——合同要求 `vaEndPicture` 同步到当前 AU 的
  真实完成，这部分是硬件/合同边界；queue 0.12、begin+render 0.05、残余（map/getput/tail）≈0.33 ms。
- **约 7.6–7.8 ms/帧在驱动之外**（AVC 为 5.2–6 ms）——这是 MJPEG 相对 AVC 多出的部分，也是
  「文档 88.028 fps（11.26 ms/帧）无法达到」的主要未知量：驱动内 VE 等待已占 8.0 ms。
- 因此 **−32% 差距不主要在我方解码路径**；下一步应测未插桩的 VA 入口
  （`vaCreateBuffer`／`vaDestroyBuffer`／`vaSyncSurface` 等）与 ffmpeg 侧开销。
- 探针已全部撤回：重建驱动 SHA `30e70cb13d176f97` 与已验证状态 **MATCH**，
  `rust-check-submit` rc=0（23 passed）、`rust-check-encode` rc=0。

##### VA 入口分账：MJPEG 的"驱动外"是 ffmpeg 侧；AVC 的 `vaCreateBuffer` 是新可优化点（2026-12-08）

临时 env 门控探针（`LIBVA_CEDARC_DEC_ENTRY_TRACE=1`，驱动 `78eac20b3e464efa`，boot `0cf6b325…`）
统计每帧 `vaBeginPicture`／`vaRenderPicture`／`vaEndPicture`／`vaCreateBuffer`／`vaDestroyBuffer`／
`vaSyncSurface(2)` 的耗时与调用次数（每 100 帧平均）：

| codec／口径 | 墙钟/帧 | begin | render | end | create | destroy | sync | 驱动内合计 | **驱动外** |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| MJPEG 无读回 | 16.22 ms | 0.010–0.016 | 0.038–0.042 | 8.433–8.498 | **0.024–0.032**（n=5.0） | 0.002–0.005（n=5.0） | 0.001（n=1.0） | **8.508–8.594** | **≈7.7 ms** |
| AVC 无读回 | 13.75 ms | 0.018–0.109 | 0.011–0.019 | 7.931–9.108 | **2.659–2.796**（n=4.0） | 0.246–0.331（n=4.0） | 0.001–0.005 | **10.959–12.261** | ≈2.1 ms |
| AVC 读回 | 14.01 ms | 0.018–0.149 | 0.010–0.015 | 7.820–9.154 | **2.675–3.588**（n=4.0） | 0.202–0.366（n=4.0） | 0.002–0.093 | 11.222–12.379 | ≈2.0 ms |

**结论**
- **MJPEG**：驱动内 8.5 ms/帧里 `end`（VE 完成等待）占 8.4 ms，`create`／`destroy`／`sync` 合计仅 ≈0.04 ms；
  **驱动外 ≈7.7 ms/帧是 ffmpeg 侧**（AVC 同口径只有 ≈2.1 ms）⇒ MJPEG 相对 AVC 多出的 ≈5.6 ms/帧
  发生在 ffmpeg 的 MJPEG 解析/组包与帧处理，**不在我方 VA 入口**。因此文档 88.028 fps 的差距
  主要由 VE 等待（合同边界）＋ ffmpeg 侧固有开销构成，我方驱动侧可动空间 ≈0.09 ms/帧。
- **AVC**：`vaCreateBuffer` 每帧 **2.66–3.59 ms（n=4 个缓冲）** ＋ `vaDestroyBuffer` 0.20–0.37 ms，
  约占 AVC 帧时间（13.75 ms）的 **22–26%** ⇒ **新的可优化点**（H.264 缓冲创建路径）。
- 探针已全部撤回：重建驱动 SHA `30e70cb13d176f97` 与已验证状态 **MATCH**，
  `rust-check-submit` rc=0（23 passed）、`rust-check-encode` rc=0。

##### H.264 解码 `-threads 1` 失败：根因与修复（2026-12-08，驱动 `eae7eb1f2eb02a26`）

**症状**：原版 FFmpeg `-threads 1` 解 BBB 1080p60（前 360 帧）**稳定失败于 247 帧**
（`vaEndPicture` 报 `23 (internal decoding error)`），默认线程正常；第 250 帧是 IDR。

**根因（诊断证据）**：单线程提交时 ffmpeg 更早复用表面，`map_target()` 返回 `busy=true`
（"The object still backs a decoder reference"），而 H.264 的 IDR 重置兜底只接受
**Annex B 自包含 IDR**——`self_contained_h264_idr()` 要求 `00 00 01` 起始码且 SPS→PPS→IDR 同 AU；
MP4 是 4 字节长度前缀 ⇒ 兜底永不触发 ⇒ 槽位耗尽（`slot null busy=true`）⇒ `no completion rc=5`。
**与 IOVA 复用无关**：关闭 `LIBVA_CEDARC_H264_IOVA_REUSE=0` 同样在 247 帧失败。

**修复**：`length4_framed()`（按 4 字节大端长度精确走完 AU 来判定分帧，避免长度字节恰好形似
起始码的误判）＋ `length4_independent_h264_idr()`（AU 内所有 VCL 均为 IDR 且首个 VCL 为 IDR；
参数集可不在带内）＋ `independent_h264_idr()` 统一分派，兜底条件改用它。

**验证（boot `0cf6b325…`）**

| 口径 | 结果 | 统计 |
| --- | --- | --- |
| `-threads 1`（修复前 247 帧 rc=251） | **rc=0、360 帧**（65.610／69.284 fps） | `idr_resets=1`（新兜底在 IDR 边界触发一次） |
| 默认线程 | rc=0、360 帧（71.942／67.835 fps） | `idr_resets=0`（行为不变） |
| **全 360 帧逐帧 MD5** | VA(`-threads 1`)＝VA(默认)＝软件 `cf22676fe6e7d78f` **MATCH** | 跨 GOP 边界逐位一致 |

**跨路径回归（同驱动）**：编码 avc720 `da6757db5a522eee`／avc1080 `f2a2350217c5c4a1`／
jpeg720 `642f3e1ab4f5bfc4` 与文档基线一致且 strict_decode=ok；HEVC Main8 读回前 8 帧 MD5
`be711094ed495a97` **MATCH**；MPEG‑2 Simple opt-in rc=0／60 帧／IRQ +180。
门禁：`rust-check-submit` **23 passed**、`rust-check-encode` 三项 PASS。
（该门禁有已知并发抖动：曾出现一次 FAILED＋挂死，两项测试单独 `--test-threads=1` 均通过，
重跑整门禁 rc=0。）

##### AVC 解码 `vaCreateBuffer` 2.7–3.6 ms/帧 的归因：非关键路径的锁等待（2026-12-08，无需优化）

入口分账（临时探针 `LIBVA_CEDARC_DEC_ENTRY_TRACE=1`，同一驱动同一 boot，BBB 1080p60 前 300 帧）：

| 口径 | begin | render | end（VE 等待） | **create** | destroy | 驱动内合计 | 墙钟/帧 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 默认线程 | 0.018–0.115 | 0.011–0.021 | 7.90–8.97 | **2.697–3.501（n=4）** | 0.307–0.355 | 10.995–13.007 | **14.29 ms** |
| `-threads 1` | 0.008–0.044 | 0.004–0.005 | 6.88–7.87 | **0.007–0.008（n=4）** | 0.002 | 6.902–7.929 | **14.27 ms** |

**结论**
- `create` 在无并发时降到 **0.007 ms** ⇒ 那 2.7–3.6 ms **全部是全局 `lock()` 的争用等待**
  （`create_buffer` 只是 `malloc`+`memcpy`，与数据量无关：MJPEG 同函数仅 0.03 ms）。
- **墙钟完全相同**（14.29 vs 14.27 ms）⇒ 默认线程下这些调用发生在**另一线程**并与主线程的
  VE 等待重叠，**不在关键路径上**；因此「占帧时间 22–26%」的解读是错的，**没有可优化空间**。
- 我方解码路径除合同要求的 `vaEndPicture` 同步 VE 完成外，自身开销仅 **≈0.03 ms/帧**
  （begin 0.008–0.044 ＋ render 0.004–0.005 ＋ create 0.007 ＋ destroy 0.002）。
- 关键路径构成：VE 等待 6.9–9.0 ms（合同边界）＋ ffmpeg 侧 ≈6.4 ms/帧。
  ⇒ 与原厂 OMX 的差距是**结构性**的（客户端开销 ＋ 合同强制的同步 VE 等待），不是我方驱动开销。
  **补注（2026-12-08）**：本节的 ffmpeg 侧 ≈6.4 ms/帧 属**缺省转移口径**；改用文档口径
  `-hwaccel_output_format vaapi` 后该开销整体消失（见「解码吞吐矩阵重测」），且实测 VA 落后 OMX
  仅 **4.3%–11.3%**（见「OMX 对照打通」），因此「客户端开销」应理解为**口径选择**而非固有成本。
- 探针已撤回：重建驱动 SHA `eae7eb1f2eb02a26` 与已验证状态 **MATCH**，门禁 23 passed／三项 PASS。

##### 最终验证（当前驱动 `eae7eb1f2eb02a26`，boot `0cf6b325…`）与 HEVC Main10 的间歇性失败

| 能力 | 结果 |
| --- | --- |
| AVC `-threads 1`／默认线程（BBB 前 360 帧） | 均 rc=0／360 帧；**全 360 帧逐帧 MD5 与软件 MATCH** |
| HEVC Main8 读回 | rc=0／**1797 帧**／`cedar_dev` IRQ +1797；前 8 帧 MD5 `be711094ed495a97` **MATCH** |
| HEVC Main10 读回 | 当前驱动 3/3 rc=0／1797 帧／IRQ +1797（`HEVC I/P IOVA cache=1 get=1050 free=1050 hits=747`） |
| VP9 P2 读回（`-nofind_stream_info -threads:v 1`） | 两臂均 rc=0／120 帧／IRQ +120 |
| MPEG‑2 Simple opt-in（704×576 全 I） | rc=0／60 帧／IRQ +180 |
| 编码回归 avc720／avc1080／jpeg720 | `da6757db5a522eee`／`f2a2350217c5c4a1`／`642f3e1ab4f5bfc4` 与基线一致，strict_decode=ok |
| 门禁 | `rust-check-submit` 23 passed、`rust-check-encode` 三项 PASS |

**HEVC Main10 间歇性失败（非本会话改动引入）**：同 boot A/B（基线 `30e70cb13d176f97` vs 当前
`eae7eb1f2eb02a26`，各 3 轮交错）中，**失败出现在基线臂**（r2：`decode failed token=1 rc=5 bound=0`，
rc=251／0 帧），当前驱动 3/3 通过；此前另一批次里当前驱动也出现过一次同样的失败。
即该失败是**两个驱动都会出现的间歇性问题**（与更早 boot `95c86726…` 上观察到的同型失败一致），
与本会话的 `-threads 1` IDR 修复无关。**待查项**：`cedarc HEVC Main10 I/P: decode failed token=1 rc=5`
（`VDECODE_RESULT_NO_BITSTREAM`）在 Main10 首帧即出现，指向 SDK 侧未取得完整 AU。

##### HEVC Main10 首帧间歇性失败：根因是等待预算被耗尽，已修复（2026-12-08，驱动 `76a73733f94056c4`）

**症状**：HEVC Main10 读回偶发 `cedarc HEVC Main10 I/P: decode failed token=1 rc=5 bound=0`
（`rc=5` = `VDECODE_RESULT_NO_BITSTREAM`），**首帧即失败**；基线 `30e70cb13d176f97` 与
`eae7eb1f2eb02a26` 都会出现。

**根因**：`cedar_decoder_stream.rs` 的空 SBM 轮询预算实际只有 **≈1.6 ms**——
`DECODE_STEPS = 64` 小于 `FAST_EMPTY_POLLS = 80`，因此 64 次循环**全部**走 25 µs 快轮询，
`FINE_EMPTY_NS`（200 µs）与 `sleep_ms(2)` 两个分支是**死代码**。SDK 的 SBM worker 在首帧
（Main10 + length4/前缀跨度 + IOVA）发布超过 ~1.6 ms 时，循环耗尽即返回 NO_BITSTREAM。

**证据（同 boot、每轮前 8 帧、20 轮交错）**

| 臂 | 驱动 | 失败 |
| --- | --- | --- |
| 基线（64 步预算） | `eae7eb1f2eb02a26` | **7/20**（另一批 6/20） |
| 400 步预算 | `9b7481ddf1015760`（探针）／`76a73733f94056c4`（正式） | **0/20** 与 **0/20** |

失败轮耗时 803–854 ms（比成功的 ~1040 ms 更早放弃），`irq_delta=0`。

**修复**：`STREAM_DECODE_STEPS = 400`（流式路径专用；`cedar_decoder.rs` 的 legacy `DECODE_STEPS` 不变），
预算变为 80×25 µs（2 ms）＋ 60×200 µs（12 ms）＋ 其余约 260×2 ms（≈520 ms），最坏 ≈534 ms。
这与合同一致（`vaEndPicture` 必须同步到真实完成，不得提前判失败）。

**验证（boot `0cf6b325…`，驱动 `76a73733f94056c4`）**

| 项 | 结果 |
| --- | --- |
| Main10 首帧失败率（20 轮交错） | **0/20**（基线 7/20） |
| Main10 全量读回 | rc=0／**1797 帧**／IRQ +1797；前 2 帧主机 numpy 对软件 `>>2` **bit-exact** |
| Main8 全量读回 | rc=0／1797 帧／IRQ +1797；前 8 帧 MD5 `be711094ed495a97` **MATCH** |
| AVC `-threads 1`／默认（360 帧） | 均 rc=0／360 帧（IRQ +363／+371）；**全 360 帧逐帧 MD5 `cf22676fe6e7d78f` MATCH** |
| VP9 P2（120 帧） | rc=0／120 帧／IRQ +120 |
| MPEG‑2 Simple opt-in（60 帧） | rc=0／60 帧／IRQ +180 |
| 编码回归 avc720／avc1080／jpeg720 | `da6757db5a522eee`／`f2a2350217c5c4a1`／`642f3e1ab4f5bfc4` 与基线一致，strict_decode=ok |
| 门禁 | `rust-check-submit` 23 passed、`rust-check-encode` 三项 PASS |

##### MJPEG 解码差距的量化：与文档 88.028 的对比＋软件解码对照（2026-12-08，驱动 `76a73733f94056c4`）

boot `0cf6b325…`、文档基线样片 `.qa/omx-full-inputs/mjpeg-baseline-420-1080p60-300f.avi`
（SHA `10e1327e00543fb1`，1920×1080／`yuvj420p`／60 fps／300 帧），7 轮交错，
每轮干扰标记（boot／uptime／会话数／最近 60 s 非自身 sudo 活动／`CmaFree`）全部干净
（`sudo60s=0`、sessions=3 恒定、boot 未变、`CmaFree` 53,952–54,364 kB）：

| 臂 | 中位 fps | 最慢 fps | 离群(>25%) | 平均 ms/帧 | IRQ/轮 |
| --- | --- | --- | --- | --- | --- |
| **软件解码（对照）** | **115.652** | 107.450 | 0 | **8.736** | 0 |
| VA 无读回（`wrapped_avframe -f null`） | 59.773 | 19.094 | 1 | 21.693（含离群） | 300 |
| VA 读回（文档口径） | **60.060** | 58.951 | 0 | **16.591** | 300 |

**结论**
- 相对文档基线（读回口径 **88.028／87.527**，`0.1.0-9` 期）：当前 **60.060／58.951 ⇒ −31.8%**。
- **软件解码对照 8.736 ms/帧** 说明该码流本身并不慢；VA 路径 16.591 ms/帧 ≈
  驱动内 VE 完成等待 **8.0 ms**（相位分解实测，合同边界）＋ ffmpeg 侧 **≈8.1 ms**。
- 即在本板上 **VA MJPEG 解码比纯软件解码还慢约 1.9×**（16.591 vs 8.736 ms/帧），
  其中硬件解码本身（8.0 ms）与整条软件管线（8.7 ms）相当，差距来自 VA 路径上 ffmpeg 侧的
  ≈8.1 ms/帧开销（与驱动入口无关：我方非 VE 等待开销仅 ≈0.03 ms/帧）。
- 文档 88.028（11.26 ms/帧）在当前管线（8.0 + 8.1 = 16.1 ms/帧）下**不可复现**；
  其记录环境（`0.1.0-9` 期）已不可直接对照（旧包在本板无法被原版 FFmpeg 消费）。
- 唯一离群轮（VA 无读回 r1：19.094 fps／52.4 ms/帧）标记干净，属瞬时干扰。

##### VA 路径 ffmpeg 侧 ≈8.1 ms/帧 的归因：每帧映射/缺页/清零（2026-12-08，perf）

**CPU vs 墙钟（5 轮，标记全干净，文档样片 300 帧）**

| 模式 | 墙钟 ms/帧 | CPU ms/帧 | user | sys | cpu/wall |
| --- | --- | --- | --- | --- | --- |
| 软件解码 | 8.670 | 9.293 | 8.687 | ≈0.6 | 1.07 |
| VA 无读回 | 16.527 | 9.113 | 4.603 | ≈4.5 | 0.55 |
| VA 读回 | 16.527 | 9.190 | 4.813 | ≈4.4 | 0.56 |

**perf（100 帧）**：软件模式 `libavcodec` **82.29%**、kernel 3.17%；
VA 模式 **kernel 41.64% ＋ libc 27.51% ＋ ld-linux 19.15%**，`libavcodec` 6.12%、
**我方驱动 `cedarc_rs_drv_video.so` 仅 2.68%**、SDK 库（`libawmjpeg`／`libVE`／`libMemAdapter`）≈0%。
`perf stat`：VA 模式 **缺页 167,487**（软件 7,066，约 **1,675 次/帧**）、上下文切换 809、CPU 利用 0.623。

**内核符号 Top（VA 模式）**：`el0_da` 5.85%、`memset` 3.52%、`kmem_cache_alloc` 2.19%、
`mtree_range_walk` 2.18%、`tlb_flush` 2.02%、`mt_find` 1.70%、`__pi_dcache_inval_poc_nosync` 1.59%、
`mas_walk` 1.13%、`handle_mm_fault` 1.10%、`ptep_clear_flush` 1.08%、`mas_prev_slot` 0.92%、
`unmap_page_range` 0.92%、`__handle_mm_fault` 0.84%；libc 热点地址合计 ≈21%（memcpy/memset）。

**结论**：VA MJPEG 路径的额外开销**不是 ffmpeg 的软件熵解码**，而是**每帧的映射/解映射、缺页、
清零与 cache 失效**（VMA 树操作 + TLB 刷新 + 缺页 + 内核 memset + dcache 失效 + libc memcpy）。
我方驱动 `.so` 自身 CPU 仅 2.68%，但这些系统调用很可能由我方每帧的**目标表面分配/准备/释放**
触发（`begin()` 的 `cc_surface_alloc` ＋ `cc_surface_prepare_write`，以及结束时的释放路径）——
这是**可优化项**，下一步应确认该路径是否每帧重新分配/映射，并评估在满足"同一 backing 已归还"
证据前提下的复用方案。

**后续更正（2026-12-08，同驱动 `76a73733f94056c4`）**：该「可优化项」判断**不成立**。
本节测得的映射/解映射、缺页与清零来自 **ffmpeg 缺省口径的 `av_hwframe_transfer_data` → `av_frame_copy`/
`av_image_copy` → 我方 `vaGetImage`**（见下节 perf 调用栈），不是我方每帧重新分配或映射：
`cc_surface_alloc()` 在 backing 已有 fd 时是**空操作**、`cc_surface_prepare_write()` 仅为一次 poll，
且 MJPEG 全程 `JPEG_IOVA get=1 free=1 hits=299 free_errors=0` 证明映射在复用。
改用 `-hwaccel_output_format vaapi` 后这些内核符号与缺页整体消失（缺页 167,531 → 19,423）。

##### MJPEG 解码"−31.8% 差距"是测量口径造成的：保持硬件帧时已达文档基线（2026-12-08）

perf（dwarf 调用栈）显示：默认口径（`-c:v wrapped_avframe -f null`、不带 `-hwaccel_output_format`）
下，**48.96% 的 CPU 采样位于 `av_hwframe_transfer_data` → `av_frame_copy`/`av_image_copy`**——
即 ffmpeg **每帧都把 VA 帧转回系统内存再拷贝一次**（≈8 ms/帧），这正是此前归因的"ffmpeg 侧 ≈8.1 ms/帧"。
它不是软件熵解码，也不是我方驱动开销（我方 `.so` 仅占 2.68% CPU）。

同 boot、驱动 `76a73733f94056c4`、文档样片、5 轮交错：

| 口径 | 中位 fps | 最慢 fps |
| --- | --- | --- |
| 软件解码 | 116.054 | 115.163 |
| VA 默认（无 `-hwaccel_output_format`，实际每帧转移） | 60.533 | 60.144 |
| **VA `-hwaccel_output_format vaapi`（保持硬件帧）** | **90.226** | 68.151 |
| VA `-hwaccel_output_format nv12`（读回） | 61.075 | 59.512 |

**结论**
- **保持硬件帧时当前驱动 MJPEG 解码 90.226 fps（中位），已达并略超文档基线 88.028／87.527（+2.5%）**。
- 此前记录的 −31.8%（60.060 fps）与"VA 比软件慢 1.9×"都是**转移口径**的产物；文档基线对应的
  是**不转移**口径。
- 读回口径（`-hwaccel_output_format nv12`）仍然可用（本会话实现并验证了 `vaGetImage` 读回），
  但它包含 ffmpeg 的 hw→sw 转移与拷贝成本，**不能用于与文档吞吐基线比较**。
- 推论：此前用转移口径测得的 AVC／VP8／HEVC 吞吐同样被低估，应以
  `-hwaccel_output_format vaapi` 口径重测后再与文档基线比较。

##### 解码吞吐矩阵重测（文档口径＝`-hwaccel_output_format vaapi` 保持硬件帧，2026-12-08，驱动 `76a73733f94056c4`）

**口径更正（重要）**：文档吞吐基线的运行器 `.qa/avc-1080p60-dmabuf-export/run-decode-throughput.sh`
用的是 `-hwaccel vaapi -hwaccel_device /dev/dri/renderD128 -hwaccel_output_format vaapi -i … -c:v
wrapped_avframe -f null -`（本文件 7232–7234 行）。本会话此前的解码吞吐测量（3 轮与 7 轮交错 A/B）
**没有**加 `-hwaccel_output_format`；在该缺省下原版 FFmpeg 7.1.5 每帧执行
`av_hwframe_transfer_data` → `av_frame_copy`/`av_image_copy`（调用我方 `vaGetImage`）把 VA 帧转回
系统内存再拷贝一次，因此**那些绝对值不能与文档基线比较**（前文 8877 行把 88.028 标为「读回（文档口径）」
属误标，此处更正）。

**perf 决定性证据（MJPEG 100 帧，dwarf 调用栈；驱动 `76a73733f94056c4`）**

| 口径 | `av_hwframe_transfer_data` / `av_frame_copy` / `av_image_copy` / `vaGetImage` | 缺页 | task-clock | 墙钟 |
| --- | --- | ---: | ---: | ---: |
| `-hwaccel_output_format vaapi` | **无任何命中** | 19,423 | 546.87 ms | 1.277 s |
| 缺省（每帧转移） | **39.73% children 位于其下** | 167,531 | 1,103.51 ms | 1.850 s |

AVC（150 帧样片，100 帧）同向：`vaapi` 口径缺页 21,923／task-clock 657.39 ms／1.328 s；
缺省 181,031／1,323.72 ms／1.713 s。

**7 轮交错矩阵（同 boot `0cf6b325…`、每轮干扰标记干净：`sudo60s=0`、sessions=3 恒定、boot 未变）**

| codec / 样片 | 帧 | 中位 fps | 最慢 fps | 离群(>25%) | rc | IRQ/轮 | 文档基线（同口径） | 对比 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| AVC High 1080p60（`samples/a733/avc-high-1080p60.mp4` `e0df96e1…`） | 150 | **90.634** | 90.144 | 0 | 0 | 150 | 85.2（86.157／85.034／84.270） | **+6.4%** |
| AVC High 1080p60（BBB `3aa2d894…` 前 360 帧） | 360 | **99.338** | 98.226 | 0 | 0 | 371 | —（本会话转移口径为 70.5） | — |
| VP8 v0 1080p60（`74024c8e…` 600 帧） | 600 | **117.073** | 70.406（r1 离群） | 1 | 0 | 1200 | GstVA `vavp8dec` 77.793／77.717（**不同客户端**，不可直接比） | — |
| MJPEG Baseline 1080p60（`10e1327e…` 300 帧） | 300 | **88.548** | 84.483 | 0 | 0 | 300 | 88.028／87.527 | **+0.6%／最慢 −3.5%** |
| HEVC Main8 UHD60（`9156b193…` 300 帧） | 300 | **53.381** | 52.669 | 0 | 0 | 309 | —（文档 HEVC 行为转移口径，见 8741 行） | — |

全部 35 次运行 `rc=0`，IRQ 与帧数成比例（真走 VE）；各轮无 `failed/error/unsupported/not implemented`。

**结论**
- **MJPEG「−31.8%／比软件慢 1.9×」的结论作废**：那是缺省转移口径的产物。文档口径下
  当前驱动 **88.548／84.483 fps**，对文档 88.028／87.527 为 **+0.6%／−3.5%**，即**已复现文档基线**。
  与软件解码（115.652 fps）相比，硬件帧口径的差距由 1.9× 缩小到 **1.31×**。
- **AVC 文档基线 85.2 在当前驱动上复现并超过**（90.634／90.144，+6.4%）。
- 本会话 3 轮与 7 轮交错 A/B 的**相对**结论（AVC +0.8%、VP8 +1.0%、MJPEG +0.9%，无回归）仍然有效，
  因为两臂使用同一口径；但其绝对值须按本节口径重新解读。
- 读回口径（`-hwaccel_output_format nv12`）仍用于**像素验收**（本会话实现并验证），
  **不再用于与文档吞吐基线比较**。
- 唯一离群为 VP8 r1（70.406 fps，标记干净），其余 6 轮 115.274–118.624 fps。
- 与原厂 OMX 的差距**已可量化**（见下节「OMX 对照打通」：私有配置下 13 个 OMX 元素注册，7 轮交错实测
  VA 落后 OMX **4.3%–11.3%**）；文档历史 OMX 行是 GstOMX `fakesink` 口径，与 FFmpeg 硬件帧口径
  **不是同一客户端**，比较时须注明。

##### OMX 对照打通：元素从未缺失，只是配置文件名不匹配（2026-12-08，boot `0cf6b325…`）

**根因**：`libgstomx.so`（alternatives → `libgstomx-allwinner.so`，SHA `f3fa63a0fdeed85f`）在注册时按
`GST_OMX_CONFIG_DIR`（默认 `/etc/xdg`）查找 **`gstomx.conf`**，而板上厂商配置文件名为
`/etc/xdg/gstomx-allwinner.conf` ⇒ 默认查找得到 **0 features**（不是插件缺失，也不是黑名单损坏）。
`libgstva.so`／`libgstvaapi.so`（GStreamer 1.26.2）当时观察到 0 features。
该结论已于 2026-12-08 校正：GstVA 会按厂商字符串筛选驱动；设置进程私有
`GST_VA_ALL_DRIVERS=1` 并隔离插件注册后，发行版插件注册 9 features，AVC／MJPEG／VP8／
HEVC Main8 均有自然 EOS 实板证据。最新记录见「GstVA 标准客户端打通」。

**打通方式（纯进程私有，不改系统配置）**

```sh
priv=/dev/shm/<dir>; mkdir -p "$priv"
cp /etc/xdg/gstomx-allwinner.conf "$priv/gstomx.conf"      # 板端配置原字节，SHA 65c665ca6b3e645d…
GST_OMX_CONFIG_DIR="$priv" GST_REGISTRY_1_0="$priv/reg.bin" gst-inspect-1.0 --plugin omx
```

结果：**13 features / 13 elements**——`omxh264dec`、`omxhevcvideodec`、`omxmjpegvideodec`、
`omxvp8videodec`、`omxvp9videodec`、`omxmpeg2videodec`、`omxmpeg4videodec`、`omxmpeg1videodec`、
`omxh263videodec`、`omxavsvideodec`＋`omxh264videoenc`／`omxhevcvideoenc`／`omxmjpegvideoenc`。
（与历史 `.qa/omx-full-inventory` 的 13 元素一致，但这次用的是**板端自己的配置字节**、rank=127。）

**7 轮交错吞吐对照（56 次运行全部 `rc=0`；OMX 全部到达 `Got EOS from element`；IRQ 与帧数成比例；
每轮干扰标记干净：`sudo60s=0`、sessions=3 恒定、boot 未变；0 离群）**

| codec / 样片（SHA） | 帧 | VA 中位／最慢 fps | OMX 中位／最慢 fps | VA vs OMX |
| --- | ---: | ---: | ---: | ---: |
| AVC High 1080p60（`e0df96e1…`） | 150 | 90.525／89.552 | 102.041／100.806 | **−11.3%** |
| MJPEG Baseline 1080p60（`10e1327e…`） | 300 | 90.361／87.873 | 94.847／94.369 | **−4.7%** |
| VP8 v0 1080p60（`74024c8e…`） | 600 | 117.233／116.302 | 126.556／124.818 | **−7.4%** |
| HEVC Main8 UHD60（`9156b193…`） | 1797 | 61.344／60.833 | 64.126／63.346 | **−4.3%** |

口径：VA＝板上未修改 `/usr/bin/ffmpeg` `-hwaccel vaapi -hwaccel_device /dev/dri/renderD128
-hwaccel_output_format vaapi -c:v wrapped_avframe -f null`（文档吞吐口径，驱动 `76a73733f94056c4`）；
OMX＝`gst-launch-1.0 … ! <omx 元素> ! fakesink sync=false`（无读回、无显示）。计时＝进程启动到退出。

**输出与消费路径核对（`-v` 非计时探测）**
- OMX 协商 caps：`video/x-raw(memory:DMABuf), format=YV12`；AVC／MJPEG／VP8 为 **1920×1088**，
  HEVC 为 **3840×2176**——均为全尺寸（无降规格）。
- `/etc/cedarc.conf`：`enable_scaledown_while_4k = 0` ⇒ **未启用 4K 自动缩放**，UHD 结果不属降规格。
- IRQ/轮：AVC 150、MJPEG 300、VP8 1200（2/帧）、HEVC 1797，与帧数一致（真走 VE）。

**边界与说明**
- 这是**跨客户端**对照（VA=FFmpeg，OMX=GstOMX），不是文档历史矩阵的 GstVA-vs-GstOMX 同客户端口径；
  按 AGENTS「客户端／sink／计时边界不同不直接算倍速」，上表只作**差距量级**参考，不作倍速结论。
- 吞吐已量化；**帧数／可见像素／PTS 的完整性核对已于随后一轮补做并全部通过**
  （见下节「OMX 对照完整性核对」）。
- OMX 侧厂商 cedarc 日志（level 5）写 stderr，VA 侧无此开销；该差异未单独剥离。
- OMX HEVC 每轮打印 `cedarc <HevcSetNewRef:796>: h265 decoder cost request fbm buffer timeout`，
  但 `rc=0` 且到达自然 EOS、帧数与 IRQ 完整。
- HEVC Main8 用**全片 1797 帧**（本节）比前节矩阵的**前 300 帧**更快（VA 61.344 vs 53.381 fps）：
  300 帧窗口包含启动与首段开销，**跨窗口不可直接比较**；同窗口内 VA/OMX 对照仍成立。
- 当前 OMX 绝对值高于文档历史 OMX 行（AVC 79.452／77.638 与 90.172／87.391、MJPEG 88.781／88.773、
  VP8 109.203／108.105），属 boot／镜像状态差异，不作为回归依据。

##### OMX 对照完整性核对：帧数／可见像素／PTS 全部通过（2026-12-08，boot `0cf6b325…`）

**方法（两侧同一源 SHA、同一 boot、同一裁剪与范围）**
- **OMX 侧**：`gst-launch` 等价管线 ＋ fakesink 探针，逻辑沿用已验证的
  `.qa/mpeg4-asp-unpacked-omx/omx_pixels.py`：在 sink 的 ALLOCATION 查询里请求 `GstVideoMeta`
  （实测 `queries=2, added=2, meta_present=2`），校验**单个线性 DMA-BUF**（`object_size`
  3,133,440 B／12,533,760 B）与 VideoMeta 声明的平面跨度，用
  `DMA_BUF_IOCTL_SYNC(READ)` 同步后 `mmap` 只读，再调用
  `tests/a733_gst_pipeline.py::visible_hash`（可见 Y 行 ＋ 逐行交错的 U,V）得到规范摘要。
- **VA 侧**：板上未修改 `/usr/bin/ffmpeg -hwaccel vaapi -hwaccel_device /dev/dri/renderD128
  -hwaccel_output_format nv12 -i … -map 0:v:0 -pix_fmt nv12 -f rawvideo -`（驱动 `76a73733f94056c4`），
  对**可见打包 NV12 帧**取 SHA-256——与上面规范摘要字节等价；输出 PTS 取自同参数 `-f framemd5`。
- 元素与插件身份：四个元素均解析到系统插件 `/usr/lib/aarch64-linux-gnu/gstreamer-1.0/libgstomx.so`
  （SHA `f3fa63a0fdeed85f…`），factory 分别为 `omxh264dec`／`omxmjpegvideodec`／`omxvp8videodec`／`omxhevcvideodec`。

**结果（全部 `rc=0`、自然 EOS、`null_ok`、错误 0；`cedar_dev` IRQ 与帧数成比例）**

| codec / 源 SHA | 帧数（VA／OMX） | 可见像素逐帧 SHA-256 | 可见／分配 | 布局 | OMX PTS vs VA |
| --- | --- | --- | --- | --- | --- |
| AVC High 1080p60（`e0df96e1…`） | 150／150 | **150/150 一致** | 1920×1080／1920×1088 | linear YV12 DMABuf，crop `[0,0,1920,1080]` | stream PTS **150/150 ≤1 ns**（原始 buffer PTS 恒定 +1 帧） |
| MJPEG Baseline 1080p60（`10e1327e…`） | 300／300 | **300/300 一致** | 1920×1080／1920×1088 | 同上 | **300/300 完全相等**（max 0 ns） |
| VP8 v0 1080p60（`74024c8e…`） | 600／600 | **600/600 一致** | 1920×1080／1920×1088 | 同上 | **600/600 完全相等**（max 0 ns） |
| HEVC Main8 UHD60（`9156b193…`） | 1797／1797 | **1797/1797 一致** | 3840×2160／3840×2176 | linear YV12 DMABuf，crop `[0,0,3840,2160]` | **1797/1797 完全相等**（max 0 ns） |

**合计：可见像素逐帧一致 2847/2847；PTS 2847/2847 在 stream 时间基下 ≤1 ns。**

**说明**
- **AVC 的原始 buffer PTS 恒定 +1 帧**（16666666／16666667 ns，全 150 帧一致）：这是 GstOMX 管线
  SEGMENT 起点造成的**时间戳约定差异**，不是解码差异；按 `segment.to_stream_time` 归一后的
  **stream PTS 与 VA 输出 PTS 最大差 1 ns**（50/150 完全相等，其余为 1 ns）。
  该 1 ns 来自 1/60 时基量化：FFmpeg `framemd5` 取整为 16666666 ns，OMX 为 16666667 ns。
  源 PTS 首帧为 0（`ffprobe`：`time_base=1/15360`，I/B/B/P…），两侧均未丢帧、未补造 PTS。
- OMX 平面顺序为 `Y, V, U`（YV12），探针按 U 偶位、V 奇位交织成 NV12 再摘要，与 VA 的打包 NV12 等价。
- **方法学记录**：首次用 `tests/a733_gst_pipeline.py --probe` 直接跑 OMX 行时**全部帧**
  `missing GstVideoMeta; actual pitch and plane offsets are unknown`（`hashed=0`）——
  该 harness 不请求 VideoMeta；改用请求 VideoMeta 的专用探针后全部通过。这也解释了历史 OMX 像素行
  为何使用专用 hasher。
- 10-bit／split-10、VP9、MPEG‑4、MPEG‑2 的 OMX 像素对照已于随后一轮补做（见下节
  「OMX 对照扩展」）；其中 **VP9 Profile 2 UHD 10-bit 为降规格边界**。

##### OMX 对照扩展：VP9／MPEG‑4／MPEG‑2／HEVC Main10（2026-12-08，boot `0cf6b325…`）

方法同上一节（OMX 侧请求 `GstVideoMeta` 的专用探针＋单线性 DMA-BUF 校验＋`DMA_BUF_IOCTL_SYNC(READ)`＋
`visible_hash` 规范摘要；VA 侧板上未修改 `/usr/bin/ffmpeg` 读回可见 NV12 取 SHA-256、PTS 取自 `-f framemd5`）。
本轮探针额外允许**已验证的 `split10-yv12-high8` 布局**（10-bit 高 8 位）。除 VP9 P2 边界项外，
其余 OMX 运行均 `rc=0`／自然 EOS／`null_ok`／错误 0（VP9 P2 一项 `rc=75`：EOS 与 `null_ok` 为真、
观测 120 帧、`hashed=0`、错误 1 条即降规格判定）；元素均来自系统 `libgstomx.so`（SHA `f3fa63a0fdeed85f…`）。

| codec / 源 SHA | 帧数 | 可见像素逐帧 SHA-256 | OMX 布局（可见／分配） | PTS（OMX vs VA） |
| --- | ---: | --- | --- | --- |
| VP9 Profile 0（`a2245c89…`，640×360） | 96 | **96/96 一致** | linear YV12 DMABuf，640×360／640×384 | **96/96 完全相等**（max 0 ns） |
| MPEG‑4 Simple（`e3157efb…`，176×144） | 96 | **96/96 一致** | linear YV12 DMABuf，176×144／192×160 | **96/96 完全相等** |
| MPEG‑4 ASP（`06df548e…`，1920×1080） | 300 | **300/300 一致** | linear YV12 DMABuf，1920×1080／1920×1088 | **不可比**（见下） |
| MPEG‑2 Simple（`e2b351e9…`，704×576，VA 需 `LIBVA_CEDARC_MPEG2=1`） | 60 | **60/60 一致** | linear YV12 DMABuf，704×576／704×576 | max\|Δ\|=**19 ns**（1/30 时基累积量化） |
| HEVC Main10 UHD（`d5f9d80d…`，3840×2160） | 120 | **120/120 一致**（高 8 位） | `split10-yv12-high8`，`ten_bit=1`，3840×2160／3840×2176，offsets `[0, 8355840, 10444800]`、strides `[3840,1920,1920]` | **120/120 完全相等** |
| VP9 Profile 2 UHD 10-bit（`4fe3428934ea575b`） | 120 | **边界：OMX 降规格** | OMX 协商 1920×1080／1920×1088（offsets `[0,2088960,2611200]`、strides `[1920,960,960]`） | — |

**本轮像素逐帧一致 672/672；连同上一轮 2847/2847，本会话 OMX 像素对照累计 3519/3519。**

**边界与说明**
- **VP9 Profile 2 UHD 10-bit＝降规格边界**：OMX 对 3840×2160 10-bit VP9 输出 **1920×1088／crop 1920×1080**，
  探针按源分辨率拒绝（`visible size (1920, 1080) differs from source (3840, 2160)`）。对照证据：同批
  HEVC Main10 UHD 保持 3840×2176；`/etc/cedarc.conf` 的 `enable_scaledown_while_4k = 0`；
  `[omxvp9videodec]` 与 `[omxhevcvideodec]` 的 `hacks` 完全相同（仅 `component-name` 不同）⇒
  降规格来自**厂商 VP9 OMX 组件本身**。按 AGENTS「不把降规格结果计为通过」，本项**不做像素对照**。
- **MPEG‑4 ASP 的 PTS 不可比**：该 AVI 源 PTS 全缺（`ffprobe` 全部 `N/A`），两侧各自合成时间戳——
  VA 首帧 16,666,666 ns、OMX 首帧 0；OMX 在第 **53／115** 帧出现**零间隔重复 PTS**
  （1,000,000,000 与 2,016,666,626），而这两帧像素仍与 VA 逐帧一致（顺序未乱）。故本项只作**像素与帧数**证据。
- **MPEG‑2 Simple 的 PTS 差 ≤19 ns**：VA 帧间隔在 33,333,333／33,333,334 间交替（1/30 时基取整），
  OMX 恒定 33,333,333，累积到末帧差 19 ns；非解码差异。
- **VP9 P2 的 VA 读回帧数异常＝客户端口径问题（已定位，非驱动缺陷）**：
  `-f rawvideo` 默认 CFR ＋ `-nofind_stream_info` 无输入帧率时，ffmpeg 回退 **25 fps** 并丢帧
  （120→**52**，缺失索引 `[3,5,7,8,10,12,13,15,…]`，非前缀；stderr：
  `No information about the input framerate is available. Falling back to a default value of 25fps`）；
  加 `-fps_mode passthrough` 后 **120/120** 且与 `framemd5` 逐帧 MD5 **全部匹配**（`prefix=True`）；
  `-f null` 口径同样 120/120（IRQ +120）。⇒ 后续 rawvideo 口径的像素验收须加 `-fps_mode passthrough`。

##### 原厂 demo 侧证据：`vdecoderdemo`（CedarC 原生直连）vs VA 同源对照（2026-12-08，boot `0cf6b325…`）

**只读盘点（板端）**
- 包 `libcedarc-dev-2.0.0-arm64 1.0.7` 提供 **`/usr/bin/vdecoderdemo`**（SHA `6e3c3a33a6477f3851e01e7ed4eb8fbb…`，
  ELF aarch64、带 `debug_info`）与 **`/usr/bin/vencoderdemo`**（SHA `ce3235e3c99a3f3190a2778f76726a4b…`），
  以及头文件 `vdecoder.h`／`vencoder.h`／`veAdapter.h`／`veInterface.h`／`sdecoder.h`／`memoryAdapter.h`／
  `typedef.h`／`vbasetype.h`／`cdc_config.h`／`sc_interface.h`／`vencoder_platform_v1|v2.h`、
  CedarC 库（`libvdecoder`／`libvencoder`／`libvenc_codec`／`libvenc_base`／`libVE`／`libvideoengine`／
  `libcdc_base`／`libsbm`／`libfbm`／`libMemAdapter`／`libOmxCore|Vdec|Venc`／`libaw*`／`libscaledown`）
  与 `/etc/cedarc.conf`。板上**无 `/vendor`**、`/opt` 为空。
- **路径判定**（`ldd` ＋ `nm -D --undefined-only`）：`vdecoderdemo` 依赖 `libvdecoder.so`／`libVE.so`／
  `libvideoengine.so`／`libfbm.so`／`libsbm.so`／`libcdc_base.so`／`libMemAdapter.so`，未定义符号
  `CreateVideoDecoder`／`InitializeVideoDecoder`／`DestroyVideoDecoder`／`MemAdapterGetOpsS` ⇒
  **CedarC 原生直连**，既不是 VA-API 也不是 OMX；`vencoderdemo` 依赖 `libvencoder.so`／`libvenc_codec.so`／
  `libvenc_base.so`／`libVE.so`，符号 `VideoEncodeOneFrame`／`GetOneBitStreamFrame`／`AddOneInputBuffer`。
- `--help`（`refs` 0→0、IRQ 不变，确认只读）：`vdecoderdemo` 选项 `-i/--input`、`-n/--decode_frame_num`、
  `-ss/--save_frame_start`、`-sn/--save_frame_num`、`-o/--save_frame_file`、`-sha/--save_sha`、
  `-cmpsha/--compare_sha`、`-codFmat`（`1:H264 2:H265 3:AV1`）、`-outFmat`（`6:NV12`）、`-decNum`、`-cn`、`-vefreq`；
  示例 `vdecoderdemo -i /mnt/test.h264 -codFmat 1 -o /mnt/decode.out -n 30 -ss 0 -sn 30 -outFmat 1`。

**同源对照方法**
- 源：AVC 用 `samples/a733/avc-high-1080p60.mp4`（SHA `e0df96e1…`）经主机 ffmpeg
  `-c copy -bsf:v h264_mp4toannexb -f h264` 转 Annex-B（SHA `e39a3e553bbf55e2`，含 4×SPS／4×PPS／4×IDR，**不重编码**）；
  HEVC 用板上 Jellyfin 4K HEVC 8bit 前 60 帧同样转 Annex-B（SHA `c768af8bb3b253c2`）。
- demo 侧：`vdecoderdemo -i <ES> -codFmat {1,2} -n {150,60} -ss 0 -sn {150,60} -o <dump> -outFmat 6 -sha <sha>`
  （dump 写 `/dev/shm` 私有目录，测完删除；**未使用** `-vefreq`，不改 VE 频率）。
- VA 侧：板上未修改 `/usr/bin/ffmpeg -hwaccel vaapi … -hwaccel_output_format nv12 -f rawvideo`
  （`-fps_mode passthrough`）对**同一 ES** 读回可见 NV12 取 SHA-256（规范摘要同 `visible_hash` 的 NV12 分支）。
- demo 日志只打印 `Picture Size`／`Picture PixelFormat`，**没有**逐帧 `save picture to file … top/bottom/left/right` 行，
  故几何由 dump 字节数整除推断、裁剪方向由与 VA 参考的匹配度确定（候选与匹配度均已记录）。

**结果**

| 工况（同一 Annex-B 源） | 帧数 demo／VA | demo 几何 | 可见像素逐帧一致 | 差异定位 |
| --- | --- | --- | --- | --- |
| AVC High 1080p60（请求 150） | **149／150** | `Picture Size: 1920x1088`、`PixelFormat 6`(NV12)；推断裁剪 bottom=8 ⇒ 可见 1920×1080 | **148/149** | demo[0..147]=VA[0..147]；demo[148]=**VA[149]**；**缺 VA 索引 148**（源末 B 帧：147=P、148=B、149=P） |
| HEVC Main8 UHD（60 帧窗口） | **59／60** | `Picture Size: 3840x2160`、`PixelFormat 6`(NV12)，无裁剪 | **59/59** | demo[0..58]=VA[0..58]；**缺 VA 索引 59**（窗口末帧） |

- IRQ 与实际交付帧数一致：demo AVC +149、HEVC +59；`refs` 0→0；dump 已删除。
- demo 自带 `-sha` 文件两轮均 **0 字节**（日志有 `open save sha file`），故摘要由本侧按规范布局计算。
- 候选几何（AVC）：`[1920,1088]`＋bottom=8 匹配 **148/149**；`[1920,1088]`＋top=8 匹配 **0/149** ⇒ 底部 8 行为填充。

**结论**
- **「原厂 demo」一侧首次有了板测证据**：demo 走 CedarC 原生（`libvdecoder`／`libVE`），与 VA 路径在**同一 Annex-B 源**
  上逐帧可见像素一致——HEVC **59/59**、AVC **148/149**。
- 唯一差异是**帧交付数**：demo 少交付 1 帧（AVC 缺末尾 B 帧、HEVC 缺窗口末帧），**不是像素差异**；
  我方 VA 路径交付全部帧（150/150、60/60）。
- demo 侧未打印逐帧裁剪行，几何为**推断**（已列出候选与匹配度）；如需更强证据可用其 `-sha`/`-cmpsha`
  （本次该文件为空）或提高其日志级别复核。
- 编码侧 demo（`vencoderdemo`）CLI 已记录（`-i/-n/-f/-o/-s/-d/-b/-r/-gs/-profile/-level/-i_qp_min/-i_qp_max/
  -p_qp_min/-p_qp_max/-qp_init/-enc_num/-pformat/-lbc/-afbc/-crop` 等），与 VA 编码的同源对照**尚未做**
  （参数语义不同，需先对齐），列为后续候选。

##### 原厂 demo 解码吞吐对照：`vdecoderdemo` vs VA（7 轮交错，2026-12-08，boot `0cf6b325…`）

**口径**（同一 Annex-B ES；均按进程启动到退出计时；每轮干扰标记干净：`sudo60s=0`、sessions=3 恒定、boot 未变）
- demo：`vdecoderdemo -i <ES> -codFmat {1,2} -n {150,300}`——**不保存帧**（无 `-o/-ss/-sn`）、**未使用** `-vefreq`；
  帧数取其日志 `decode frame: N, display frame: N, cost T s`。
- VA：板上未修改 `/usr/bin/ffmpeg -hwaccel vaapi -vaapi_device /dev/dri/renderD128 -hwaccel_output_format vaapi
  -f {h264,hevc} -i <ES> -map 0:v:0 -frames:v N -fps_mode passthrough -c:v wrapped_avframe -f null -`
  （文档硬件帧口径，驱动 `76a73733f94056c4`）。
- 源：AVC ES `e39a3e553bbf55e2`（150 帧）；HEVC ES `9f25f90f26748bef`（Jellyfin 4K HEVC 8bit 前 300 帧）。

| 臂 | 中位 fps | 最慢 fps | 离群(>25%) | 帧数 | IRQ/轮 | rc |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| VA AVC 1080p60 | **91.296** | 90.198 | 0 | 150 | 150 | 0 |
| demo AVC 1080p60 | 56.163 | **8.074** | **3** | 149 | 149 | 0 |
| VA HEVC Main8 UHD | 54.635 | 53.591 | 0 | 300 | 300 | 0 |
| demo HEVC Main8 UHD | **58.205** | 51.067 | 0 | 299 | 299 | 0 |

**结论与边界**
- **HEVC Main8 UHD（300 帧窗口）**：demo 中位 **58.205** 对 VA **54.635**（demo 快约 **+6.5%**），两者 0 离群，可作稳定对照。
- **AVC High 1080p60（150 帧）**：VA 稳定在 90.2–92.7 fps；demo 中位 56.163 但**波动极大**
  （8.074／40.238／42.126／56.163／58.317／60.202／71.635，3/7 轮离群；首轮 18.45 s／8.074 fps），
  因此**不能给出稳定的 demo/VA 比值**——按 AGENTS「诊断采样不当正式分数」，此项只记为「demo AVC 路径不稳定」。
- demo 两侧均**少交付 1 帧**（149/150、299/300），IRQ 与实际交付一致；我方 VA 交付全部帧。
- demo HEVC 第 3 轮出现厂商告警 `RequestVideoStreamBuffer fail … 8388528 bytes valid data in SBM[0], total
  buffer size is 8388608 bytes`，但 `rc=0`、帧数与 IRQ 完整。
- 口径差异（不可直接当倍速）：demo 是 **CedarC 原生**（非 VA/OMX），带 display 线程并以 cedarc 日志 level 5
  写 stderr；VA 侧 `-loglevel error`、无读回、无显示。

##### `vencoderdemo` 参数与 VA 编码请求的对齐可行性（静态核查，2026-12-08）

**标准 VA 侧可用字段（libva 2.22）**：`VAEncSequenceParameterBufferH264`（`level_idc`、`intra_period`、
`intra_idr_period`、`ip_period`、`bits_per_second`、`max_num_ref_frames`、`picture_width/height_in_mbs`、
`frame_crop_*`、VUI `num_units_in_tick`/`time_scale`）、`VAEncPictureParameterBufferH264`（`pic_init_qp`、
`num_ref_idx_l0/l1_active_minus1`、`idr_pic_flag`、`entropy_coding_mode_flag` 等）、
`VAEncSliceParameterBufferH264`（`slice_type`、`cabac_init_idc`、`disable_deblocking_filter_idc` 等）、
`VAEncMiscParameterRateControl`（`bits_per_second`/`target_percentage`/`window_size`/`initial_qp`/`min_qp`/
`max_qp`/`basic_unit_size`/`rc_flags`/`ICQ_quality_factor`/`quality_factor`/`target_frame_size`）、
`VAEncMiscParameterFrameRate`（`framerate`）、`VAEncMiscParameterHRD`（`initial_buffer_fullness`/`buffer_size`）、
`VAEncMiscParameterBufferMaxFrameSize`／`BufferQualityLevel`／`BufferROI`／`Quantization`（trellis）。
**我方驱动 `src/va_encoder.rs::add_misc` 只接受 `FrameRate`／`RateControl`／`HRD` 三类，其余一律 `UNSUPPORTED`**
（ROI、MaxFrameSize、QualityLevel、Quantization、SkipFrame、DirtyRect、TemporalLayerStructure、AIR、RIR、MaxSliceSize…）。

| `vencoderdemo` 选项 | 标准 VA 对应 | 我方驱动 | 结论 |
| --- | --- | --- | --- |
| `-s/-d` src/dst 尺寸 | 序列 `picture_*_in_mbs` + `frame_crop_*` | 已用（`input_geometry_status()`，H.264 High 1088 行例外） | **可对齐** |
| `-r` framerate | `VAEncMiscParameterTypeFrameRate`（或 VUI 时间字段） | 已用（要求 `fps != 0`、非 JPEG 需 `num % den == 0`；已验 UHD 工况 `fps ≤ 30`） | **可对齐** |
| `-b` bitrate(kbps) | RateControl `bits_per_second` | 已用 | **可对齐** |
| `-v` vbv_size(byte) | `VAEncMiscParameterHRD.buffer_size`（＋`initial_buffer_fullness`） | 已接受并送入 `rate_control(rate, hrd, …)` | **可对齐** |
| `-gs/-kp` gop/keyframe | 序列 `intra_period`／`intra_idr_period` | 已用（要求 `intra_period != 0`、`idr_period == intra_period`、`ip_period == 1`） | **可对齐（限 IPPP）** |
| `-rm` rc_mode | `VAConfigAttribRateControl` + `rc_flags`（含 `mb_rate_control`） | 已用 | **可对齐** |
| `-qp_init/-i_qp_min/-i_qp_max/-p_qp_min/-p_qp_max` | RateControl `initial_qp`/`min_qp`/`max_qp` | 已用（`max ≤ 51`、`min < max`、`initial_qp ∈ [min,max]`；拒绝 `basic_unit_size != 0`、`window_size ∉ {0,1000}`） | **部分**：VA 只有一对 min/max，**I/P 分离 QP 范围无标准字段** |
| `-profile/-level` | VAProfile（config）+ 序列 `level_idc` | 已用 | **可对齐** |
| `-pformat` 输入像素格式 | VA RT format | 我方为线性 NV12（CMA／PRIME2） | **NV12 可对齐**；其他（含 AFBC）不可 |
| `-f` 0:h264／1:jpeg／3:h265 | VA profile + entrypoint | H.264／JPEG 已验；**HEVC 为 opt-in 实验** | H.264/JPEG **可对齐**；HEVC **边界** |
| `-qua` quality | `VAEncMiscParameterTypeQualityLevel` 或 RateControl `ICQ_quality_factor`/`quality_factor` | QualityLevel misc **UNSUPPORTED**；ICQ 随 RateControl 结构可传入 | **部分** |
| `-gm` gop_mode（如 IBBP） | `ip_period` + 逐图 `slice_type`/`num_ref_idx_l1` | 我方 H.264 只接受严格 IPPP | **边界（B 帧/GOP 模式）** |
| `-roi_wb` | `VAEncMiscParameterTypeROI`（标准） | **UNSUPPORTED** | **边界** |
| `-lbc`／`-afbc`／`-rotate`／`-hflip`／`-wb`／`-wb_ratio`／`-gdc`／`-gdc_mode`／`-overlay`／`-overlay_in`／`-vcu_auto`／`-en_vcu`／`-ext_flag`／`-ii`／`-in`／`-st`／`-mt`／`-crop`／`-virz`／`-limit_sp`／`-enc_num` | 无标准 VA 字段 | — | **边界（厂商/SDK 专有）** |
| `-q` VE frequency | 无（且 AGENTS 禁止改频率） | — | **边界** |
| `-c/-l/-t` compare/logfile/test_cycle | harness 自身 | — | 非编码参数 |

**结论**
- **demo 编码侧同源对照可行，但只限核心子集**：H.264、NV12 输入、固定尺寸、`fps ≤ 30`、bitrate + HRD vbv、
  IPPP GOP（`intra_period`）、rc 模式、`initial/min/max qp`、profile/level。
- 由于两侧编码器实例与参数映射不同，**码流不会逐字节相同**；对照应落在**严格软解有效性＋解码像素＋实测净荷码率＋fps**，
  而不是码流相等。输入需为同一份原始 NV12（可由已验证样片解码得到，保证同源）。
- **边界（记为已定论）**：I/P 分离 QP 范围、B 帧/GOP 模式、ROI、LBC、AFBC、rotate/hflip、白平衡、GDC/warp、
  overlay、VCU、传感器/场景提示、hw crop/zoom、客户端限速、VE 频率，以及 HEVC 编码（我方 opt-in）。

##### 原厂 demo 编码侧：`vencoderdemo` vs stock FFmpeg `h264_vaapi` 同源对照（2026-12-08，boot `0cf6b325…`）

**方法**
- 同源输入：`samples/a733/avc-high-1080p60.mp4`（SHA `e0df96e1…`）前 60 帧由**软件解码**（`-hwaccel none`）
  得原始 NV12（1920×1080，SHA `ea8bc8709a1ac9ad`，186,624,000 B）。
- 对齐请求集（两侧同值）：1920×1080、30 fps、60 帧、GOP 30、IPPP（无 B）、bitrate 8000 kbps、
  vbv 8,000,000 B、qp 范围 10–51、profile High、level 4.2。
  - demo：`vencoderdemo -i src -n 60 -f 0 -o out -s 1920x1080 -d 1920x1080 -r 30 -b 8000 -v 8000000
    -gs 30 -kp 30 -i_qp_min 10 -i_qp_max 51 -p_qp_min 10 -p_qp_max 51`（**未使用** `-q` 改频率）。
  - VA：板上未修改 `/usr/bin/ffmpeg -vaapi_device /dev/dri/renderD128 -f rawvideo -pix_fmt nv12 -s 1920x1080
    -r 30 -i src -vf format=nv12,hwupload -c:v h264_vaapi -profile:v high -level:v 4.2 -async_depth 1
    -rc_mode CBR -b:v 8000k -maxrate 8000k -bufsize 8000000 -g 30 -bf 0 -refs 1 -slices 1 -sei 0
    -qmin 10 -qmax 51 -frames:v 60 -f h264 out`（驱动 `76a73733f94056c4`）。
  - 说明：`bufsize == bitrate` 是有意为之——FFmpeg 7.1.5 会把 `window_size = bufsize*1000/bitrate`
    填进 `VAEncMiscParameterRateControl`，而我方驱动只接受 `window_size ∈ {0,1000}`；同时 FFmpeg 会发送
    `VAEncMiscParameterTypeHRD`（`buffer_size`＝`-bufsize`），`initial_qp` 恒为 0、`min_qp/max_qp` 取自 `-qmin/-qmax`。
- 测量（每次运行后立即执行，输出随即删除）：包数/字节、**视频包净荷平均 Mbps 与 1 秒滑窗峰值**（按媒体时基）、
  严格软解（`-xerror -err_detect explode -hwaccel none`）、与源 NV12 的 **PSNR**（avg/min）、
  `ffprobe` profile/level 与帧型统计；VE2/VE0 IRQ 增量；每轮干扰标记。

**7 轮交错结果（14 次运行全 `rc=0`；两侧 VE2 IRQ 每轮恰 60、VE0 为 0；输出逐轮完全确定）**

| 项 | demo（`vencoderdemo`） | VA（`h264_vaapi`＋我方驱动） |
| --- | --- | --- |
| 编码吞吐中位／最慢 fps | **75.377／73.082**（0 离群） | **63.291／61.665**（0 离群） |
| 帧数／帧型 | 60／I×2＋P×58 | 60／I×2＋P×58 |
| 严格软解 | rc=0 | rc=0 |
| 输出字节 | 415,066 | 1,998,892 |
| 净荷平均／1 s 峰值 | **1.660／2.423 Mbps** | **7.996／8.979 Mbps** |
| PSNR avg／min（对源） | **23.483／23.286 dB** | **47.753／44.955 dB** |
| profile／level | High／**51** | High／**42** |

**探针：demo 的 `-rm`／`-profile`／`-level` 语义（30 帧，其余请求同上）**

| 选项 | 结果 |
| --- | --- |
| `-rm` 缺省／0／2／3 | 完全相同：302,917 B、**2.423 Mbps**、PSNR 22.502/21.463、High、level 51、VE2 IRQ 30 |
| `-rm 1` | 268,011 B、**2.144 Mbps**、PSNR 22.477/21.406、High、level 51、VE2 IRQ **35** |
| `-profile 0`（及缺省） | High（与缺省一致） |
| `-profile 1`／`2` | `ffprobe` 报 profile `1`／`2`（非标准 H.264 profile_idc），字节 301,171 |
| `-level 40`／`42`／`51` | 输出 SPS level 分别 **40／42／51**（缺省 51）⇒ **`-level` 被兑现** |

**结论与已定论边界**
- **可对齐并已验证**：尺寸、fps、帧数、GOP、帧型（IPPP，I×2＋P×58）、profile（High）、**level**（`-level 40/42/51`
  均被 demo 兑现，我方 `-level 4.2` → 42）。
- **码率／RC 可对齐（更正，见下节）**：本节 7 轮对照把 demo 的 `-b` 当成 kbps，实为 **bps**；
  后续探针证实 `-b 8000000` 产出 **7.962 Mbps**（≈请求的 8 Mbps）。因此本表 demo 的 1.660 Mbps
  是**请求单位用错**所致，不是 demo 缺陷；「码率不可对齐」的旧结论**作废**。
- 吞吐差（demo 75.377 vs VA 63.291 fps）发生在**不同工作点**（demo 1.66 Mbps vs VA 8.00 Mbps），
  按 AGENTS「其余条件不同不直接算倍速」**不可解读为速度优势**；对齐后的对照**尚未完成**（见下节阻断）。
- 我方侧仍**未开放 CQP**（`src/va_encoder.rs:530`；`docs/ENCODE-TARGETS.md` 1199–1200），故固定 QP 对齐不可用。
- 两侧输出均**严格软解通过**、帧数与帧型一致、逐轮完全确定（7 轮字节数与 PSNR 完全相同），
  说明两侧编码路径在功能上均正常；差异集中在**码率/质量工作点**。
- 干扰标记：7 轮中 6 轮 `sudo60s=0`、sessions=3 恒定、boot 未变；r1 demo 轮 `sudo60s=1`，
  但两侧输出逐轮完全一致 ⇒ 无影响。
- 既有边界保持：I/P 分离 QP 范围、B 帧/GOP 模式、ROI、QualityLevel misc、LBC、AFBC、rotate/hflip、
  白平衡、GDC/warp、overlay、VCU、传感器/场景提示、hw crop/zoom、客户端限速、VE 频率、HEVC 编码（我方 opt-in）。
- **后续候选（未验证）**：探明 demo 码率生效条件（`-rm` 取值 >3、`-qua`、`-b` 单位），或我方开放 CQP 后再做质量对齐对照。

##### demo 编码侧：`-b` 单位更正 ＋ VE2 板端阻断（2026-12-08，boot `0cf6b325…`）

**更正：`-b` 的单位是 bps，不是 kbps**（30 帧探针，其余请求固定：`-s/-d 1920x1080 -r 30 -gs/-kp 30
-i_qp_min/max 10/51 -p_qp_min/max 10/51 -v 8000000`）

| `-b` | 输出字节 | 净荷平均 | PSNR avg/min | level | VE2 IRQ |
| --- | ---: | ---: | --- | ---: | ---: |
| `8000`（旧对照用的值） | 302,917 | 2.423 Mbps | 22.502／21.463 dB | 51 | 30 |
| `8000000` | 995,258 | **7.962 Mbps** | 22.490／21.352 dB | 51 | 30 |
| `80000000` | 2,008,795 | 16.070 Mbps | 22.488／21.345 dB | 51 | 30 |
| `8` | 302,917 | 2.423 Mbps | 22.502／21.463 dB | 51 | 30 |

- 即 **demo 可兑现请求码率**（`-b 8000000` → 7.962 Mbps），上一节「码率不可对齐」的结论**作废**。
- `-rm` 缺省与 0/2/3 输出完全相同（2.423 Mbps），`-rm 1` 为 2.144 Mbps 且 VE2 IRQ 35（其余 30）；
  `-rm 4..20` 未再改变输出（当时 VE2 仍可用，见下）。
- `-level 40/42/51` 被兑现；`-profile 0`/缺省＝High，`-profile 1/2` 产生非标准 profile_idc。
- **PSNR 恒为 ≈22.5 dB 且与码率无关**（2.42／7.96／16.07 Mbps 三档几乎相同）⇒ 这不是量化差异，
  而是**系统性输入格式／几何错配**（例如 demo 默认输入像素格式与 NV12 不符、或输出 1088 行未裁剪）。
  已备好首帧错配诊断（identity／chroma 交换／垂直翻转／水平翻转 MAD 对比）与 `-pformat 0..8` 扫描，
  但**未能完成**（见下）。

**VE2 编码已不可用（板端状态阻断，非参数问题）**
- 触发点：本轮探针的 **VCU 组**（`-en_vcu 1` → `rc=124` 超时且 VE2 IRQ **5453**；`-vcu_auto 0`、
  `-limit_sp` → 29 字节桩、VE2 IRQ 0）与随后 `-pformat 4` 的**段错误**；dmesg 出现
  `sunxi:VE:[INFO]: enable_cedar_hw_clk(): execute set_vcu_en_regmode_to1_to0` 与两次
  `sunxi:VE:[WARN]: 1386 _cedardev_release(): release lost-lock...`。
- 现象（同一 boot，VE0 解码**正常**：rc=0／10 帧／ve0_irq +20）：
  - demo：能 `open /dev/cedar_dev_ve2`、`ic_version = 0x3331000021320`，随后
    `ERROR : cedarc <h264EncFrame:7199>: h264 encoder wait interrupt overtime`，输出 **29 字节**、VE2 IRQ **0**。
  - 我方 VA 编码（暂存驱动 `76a73733f94056c4` **与**系统已装驱动 `4b6983aae93e5efa` **同样失败**）：
    ffmpeg `Error encoding a frame: Input/output error`（rc=251、0 字节、VE2 IRQ 0），cedarc 同一
    `h264 encoder wait interrupt overtime` ＋ `EncAdapterPrintReg` 寄存器转储（rega0–regd0 全 0）。
  - `refs=0`、`CmaFree ≈52.5 MB`（未耗尽）、无残留媒体进程。
- 结论：**VE2 硬件编码器当前不再产生中断**，与驱动版本、demo/VA 客户端无关；
  恢复需要 `rmmod/modprobe sunxi_ve` 或重启——按 AGENTS「不重启、不改内核绑定，除非用户明确授权」，
  **本会话不做该操作**，编码侧后续工作（对齐后的 7 轮对照、PSNR 错配诊断、`-pformat` 扫描）**暂停**。

##### 板端事件：`sunxi_ve` 模块重载（用户授权）后的设备权限回归（2026-12-08，boot `0cf6b325…`）

**已执行（用户明确授权「选项 1」）**：`sudo rmmod sunxi_ve`（rc=0）→ `sudo modprobe sunxi_ve`（rc=0）。
dmesg：`sunxi_cedar_remove(): remove ve1 / remove ve` → `sunxi_cedar_init(): sunxi cedar version 1.1`
→ `sunxi_cedar_probe(): probe ve / ve1 / ve2`；重载后 `refcnt=0`、VE0/VE2 runtime PM 均为 `suspended`。

**副作用（回归）**：设备节点权限变化
- 重载前：`crw-rw----+ 1 root root /dev/cedar_dev`、`crw-rw----+ 1 root root /dev/cedar_dev_ve2`（`+`＝扩展 ACL）；
- 重载后：`crw------- 1 root root`（**无 ACL、非 root 不可打开**）。

**根因**：设备为虚拟设备（`/devices/virtual/cedar_ve/cedar_dev`，`SUBSYSTEM=cedar_ve`／`cedar_ve2`），
唯一相关规则是 `/lib/udev/rules.d/99-sunxi-ve.rules`：
`ACTION=="add" SUBSYSTEM=="cedar_ve" TAG+="uaccess"`（ve2 同理）。标签已生效
（`udevadm info`：`TAGS=:uaccess:`、`CURRENT_TAGS=:uaccess:`），但 **systemd-logind 未在设备重新 add 后
重新授予 uaccess ACL**（原 ACL 来自 logind 对本地会话用户的授权）。

**后果（同一 boot 验证）**
| 项 | 结果 |
| --- | --- |
| VA 解码（10 帧） | **rc=139（segfault）**、ve0_irq 0 —— 相对重载前（rc=0／10 帧／+20）**回归** |
| VA 编码（10 帧，暂存驱动 `76a73733f94056c4`） | rc=218，`-38 Function not implemented`／`-22 Invalid argument`，0 字节 |
| demo 编码（10 帧） | **rc=139（segfault）**、0 字节 |

**恢复所需（需用户再次明确授权，AGENTS 禁止自行改设备权限）**
1. `sudo udevadm trigger --action=add --subsystem-match=cedar_ve --subsystem-match=cedar_ve2`
   ——重放既有规则，让 udev/logind 重新应用 `uaccess`（不新设权限）；
2. 若 1 无效：`sudo chmod 660 /dev/cedar_dev /dev/cedar_dev_ve2 && sudo chgrp video /dev/cedar_dev /dev/cedar_dev_ve2`
   （`radxa` 已在 `video`／`render` 组；板端无 `getfacl`，`setfacl` 可能同样缺失）。

**在恢复前不再执行任何板端媒体实验**（解码与编码当前均不可用）。

##### demo 编码侧定论：标准原始 NV12 无法与 `vencoderdemo` 同源对照（2026-12-08，boot `4cf6331c…`）

> **本节结论已作废（2026-12-08 更正，详见下节「demo 编码侧：源码核实与对齐后的对照」）**
> 「`vencoderdemo` 无法用标准原始 NV12 完成同源对照」是**错误结论**，成因为两点：
> 1. 我在矩阵里误用了 `-pformat 2`／`1`——按 Tina 源码 `libcedarc_v2.0/include/vencoder.h:354-377`，
>    `2` 是 **I420**、`1` 是 **NV21**，**NV12 必须用 `0`（缺省）**；
> 2. 表中 ≈22–24 dB 的 PSNR 是 **ffmpeg `psnr` 滤镜的色彩转换假象**——demo 输出带
>    `color_range=tv / color_space=bt709` 标记，而原始 NV12 源无标记，滤镜因此插入了色彩/范围转换。
>    直接按原始平面比较（`colour_diag.py`）时 demo 首帧对源 PSNR 为 **51.498 dB**（identity 最佳，
>    Y/U/V 线性拟合斜率 0.9999/0.9998/0.9996），即 demo 编码本身正确。
> 本节其余矩阵数据作为**历史过程证据**保留，但**不得再引用其结论**。


**板端状态变化**：板子已重启（boot `0cf6b325…` → **`4cf6331c…`**，`/dev/cedar_dev` major 235→234）；本节数据均在新 boot 上取得。
**VE2 恢复**（用户授权的同一流程）：`rmmod sunxi_ve` → `modprobe sunxi_ve` → `udevadm trigger --action=add
--subsystem-match=cedar_ve{,2}`；`cedar_dev_ve2` 仍为 `crw-------` 时按已授权选项 2 `chmod 660` + `chgrp video`。
复验：VA 编码 rc=0／ve2_irq+10／253,434 B；demo 编码 rc=0／ve2_irq+10／264,643 B。

**码率与 level 可对齐（已确认）**：`-b` 单位为 **bps**——`-b 8000000` → 7.96–8.01 Mbps；`-level 42` 被兑现
（输出 SPS level 42）；profile 缺省即 High。

**输入布局 × `-pformat 0..3` 矩阵**（30 帧；`-b 8000000 -v 8000000 -gs/-kp 30 -i/p_qp_min 10 -i/p_qp_max 51
-level 42`；输出全部 1920×1080／yuv420p／High／level 42／I×1＋P×29／严格软解 rc=0）

| 输入 | `-pformat` | 净荷平均 | PSNR avg/min | 首帧 identity MAD |
| --- | ---: | ---: | --- | ---: |
| nv12 1920×1080 | 2 | 8.725 Mbps | 11.08／10.99 dB | **1.15** |
| nv12 1920×1080 | 0（缺省） | 7.962 Mbps | 22.49／21.35 dB | 64.57 |
| nv12 1920×1088 | 0 | 7.974 Mbps | 21.54／21.41 dB | 65.04 |
| nv12 1920×1088 | 2 | 7.961 Mbps | 12.09／12.03 dB | 50.30 |
| i420 1920×1080 | 2 | 7.962 Mbps | **23.75／23.72 dB** | 64.57 |
| i420 1920×1080 | 0／1 | 8.008 Mbps | 10.98／10.97 dB | 62.66 |
| nv12 1920×1088 | 1／3 | 7.962–7.975 Mbps | 11.68–12.08 dB | 51–66 |

**诊断**：唯一「首帧与源几乎逐像素一致」的是 `nv12(1080) + pformat 2`（首帧 MAD **1.15**），但**后续帧全部错位**
（PSNR 11.08 dB）⇒ demo 的**帧步长与像素几何不一致**（按对齐/1088 行步长推进，而像素按 `-s` 解释）；
改喂 1088 行输入时首帧也不匹配（UV 平面偏移不同）。**没有任何组合能同时让首帧与后续帧正确**。

**`vencoderdemo` 的危险选项（重要）**
- `-pformat 4`：**段错误（rc=139）**，并**再次打坏 VE2**——之后 demo 与我方 VA 编码均
  `h264 encoder wait interrupt overtime`、ve2_irq=0、输出 29 字节／0 字节（**解码不受影响**），
  需重做上面的模块重载＋权限恢复才能恢复；`-pformat 5..8` 只写 29 字节桩。
- ⇒ **`-pformat ≥4` 禁止再跑**（本会话已两次触发 VE2 失能，均已按授权流程恢复）。

**定论（已定论边界）**
- 在本构建上，`vencoderdemo` **无法用标准原始 NV12 文件完成同源编码对照**（无任何「输入布局 × pformat 0..3」
  组合能产生首帧与后续帧都正确的序列；矩阵中最高 PSNR 23.75 dB，对比我方 VA 47.75 dB）。
- 因此**「同请求／同质量」的 demo 编码对照不成立**；上一轮 7 轮交错的吞吐差（demo 75.377 vs VA 63.291 fps）
  发生在不同工作点，**不可作为速度结论**。
- 我方 VA 侧不受影响且可复现：CBR 8 Mbps 精确兑现（7.996 Mbps 平均／8.979 Mbps 1 s 峰值）、PSNR 47.75／44.96 dB、
  High／level 4.2、严格软解通过、7 轮逐轮完全确定。
- 若未来要再做 demo 编码对照，需先取得厂商对**输入缓冲布局/步长**的说明（或其 SDK 头文件中的输入约定），
  本会话不猜测实现。

##### 编码侧对照（改用 Tina OMX 编码器）：`omxh264videoenc` vs stock FFmpeg `h264_vaapi`（7 轮交错，2026-12-08，boot `4cf6331c…`）

**为何改用 OMX 编码器**：`vencoderdemo` 无法消费标准原始 NV12（上一节），而厂商 **OMX 编码器**
（Tina OMX 组件 `omxh264videoenc`，来自 `libgstreamer-openmax-allwinner` ＋ `libOmxVenc.so`）可用
**标准 GStreamer 管线＋标准原始 NV12** 驱动，且属性可对齐。可用属性：`target-bitrate`(bps)、
`control-rate`（-1 default／0 disable／1 variable…）、`periodicity-idr`、`b-frames`、`quant-i/p/b-frames`、
`entropy-mode`(0 CAVLC／1 CABAC)、`ref-frames`、`interval-intraframes`、`loop-filter-mode`、
`constrained-intra-prediction`、`output-width/height`、`min-force-key-unit-interval`。
**该 gst-omx 构建没有 `profile`／`level` 属性**（输出为组件缺省 High／level 51）。

**方法**（同源 60 帧 1920×1080 NV12，SHA `ea8bc8709a1ac9ad`；对齐请求：8 Mbps、IDR/GOP 30、无 B、30 fps）
- OMX：`filesrc ! rawvideoparse format=nv12 width=1920 height=1080 framerate=30/1 ! queue
  ! omxh264videoenc target-bitrate=8000000 periodicity-idr=30 b-frames=0 control-rate=1 ! filesink`
- VA：板上未修改 `/usr/bin/ffmpeg … -c:v h264_vaapi -profile:v high -level:v 4.2 -async_depth 1
  -rc_mode CBR -b:v 8000k -maxrate 8000k -bufsize 8000000 -g 30 -bf 0 -refs 1 -slices 1 -sei 0
  -qmin 10 -qmax 51 -frames:v 60 -f h264`（驱动 `76a73733f94056c4`）
- 测量：输出帧数、进程启动到退出耗时、VE2 IRQ、字节／净荷平均 Mbps／1 秒滑窗峰值、严格软解、
  PSNR（源帧偏移 0..5 扫描取最佳）、profile/level、帧型；7 轮交错（奇偶换序），每轮干扰标记。

**结果（14 次运行全 `rc=0`；两侧 VE2 IRQ 每轮恰 60＝真硬件编码；`sudo60s=0`、sessions 恒定、boot 未变）**

| 项 | OMX `omxh264videoenc` | VA `h264_vaapi`＋我方驱动 |
| --- | --- | --- |
| 编码吞吐中位／最慢 fps | **68.639／28.015**（1 离群：r1） | **61.038／58.196**（0 离群） |
| 输出帧数 | **56–59／60**（丢 1–4 帧） | **60／60** |
| 输出字节 | 1,878,309–1,969,791（3 种） | **1,998,892（7 轮完全相同）** |
| 净荷平均／1 s 峰值 | 7.513–7.879／**9.153** Mbps | **7.996／8.979** Mbps |
| 严格软解 | rc=0 | rc=0 |
| PSNR avg／min（最佳偏移均为 0） | **37.654–43.724／25.840–28.203 dB** | **47.753／44.955 dB（7 轮完全相同）** |
| profile／level | High／**51**（组件缺省） | High／**42**（按请求） |
| 帧型 | I×2＋P×54…57 | I×2＋P×58 |
| 逐轮确定性 | **不稳定**（3 种不同输出） | **完全确定** |

**结论**
- 同为 8 Mbps 请求时，**我方 VA 路径质量更高且更贴近目标码率**（PSNR 47.75／44.96 dB、7.996 Mbps、
  1 s 峰值 8.979 Mbps），OMX 为 PSNR 37.65–43.72 dB（min 25.84–28.20）、7.513–7.879 Mbps、峰值 9.153 Mbps。
- **我方 VA 输出完全确定**（7 轮字节与 PSNR 完全相同）；**OMX 输出不稳定**（3 种输出、帧数 56–59），
  且其 PSNR 随丢帧数变化（丢帧越少质量越高：59 帧→43.72 dB，56 帧→37.65 dB）。
- **OMX 丢 1–4 帧**，我方交付全部 60 帧；level 不可对齐（该构建无 level 属性，OMX 固定 51，我方按请求 42）。
- 吞吐 OMX 中位 68.639 fps 对 VA 61.038 fps，但**输出帧数、码流与 level 均不同**，按 AGENTS
  「其余条件不同不直接算倍速」，只作实测记录，**不作倍速结论**。
- OMX 侧可见厂商噪声告警（`getDefaultParameter. UnsupportedIndex …`、输入缓冲相关），不影响 rc 与帧数核对。

**与 demo 的关系**：`vencoderdemo` 与 OMX 编码器是两条不同的厂商入口；本节用**可标准驱动的 OMX 编码器**
作为编码参考，替代无法消费标准原始 NV12 的 demo。

##### demo 编码侧：Tina 源码核实与对齐后的对照（2026-12-08，boot `49391fab…`）

**源码对应关系（已核实）**
- 板上 `/usr/bin/vencoderdemo` 与 `/work/tina/debian/packages/arm64/libcedarc/libcedarc-dev_2.0.0_arm64.deb`
  内二进制**逐字节一致**（SHA-256 `ce3235e3c99a3f3190a2778f76726a4b17ff3ce5834c1fa038f29384a6380ce1`），
  ELF 带 DWARF `DW_AT_name: EncoderTest.c` ⇒ 权威源码
  `/work/tina/platform/allwinner/multimedia/libcedarc_v2.0/demo/vencoderDemo/EncoderTest.c`；
  deb 内 `vencoder.h` 与 `libcedarc_v2.0/include/vencoder.h` md5 相同（`f7eb36e8…`）。
- **输入读取**（`EncoderTest.c:3258-3274`）：每帧按 `-s` 的**原始宽高**读 `W*H*3/2`
  （1920×1080 ⇒ 3,110,400 B，Y 2,073,600 + C 1,036,800），**不需要 1088 padding**；
  分配尺寸才做 16 对齐（`EncoderTest.c:3009-3030`），`nStride = src_width`（v2）。
  厂商自带示例即为标准 NV12（`EncoderTest.c:271`：`vencoderdemo -i /mnt/1920x1080_nv12.yuv …`）。
- **`-pformat` 是裸枚举**（`EncoderTest.c:2992` `eInputFormat = encode_param.pixel_format`，缺省 0；
  `vencoder.h:354-377`）：`0`=NV12(`YUV420SP`)、`1`=NV21、`2`=**I420**、`3`=YV12、
  **`4`=`VENC_PIXEL_YUV422_BEGIN`（区间哨兵，非法 ⇒ 段错误）**、`5–8`=422 各变体、`9–12`=packed 422、
  `13`=`YUV422_END`、`14–17`=ARGB/RGBA/ABGR/BGRA、`18–19`=tile、`20–21`=AFBC_AW/LBC_AW。
  ⇒ **`-pformat ≥4` 禁止再跑**（`4` 段错误并会打坏 VE2，需模块重载＋权限恢复）。
- **Tina OMX 编码组件**＝`libcedarc_v2.0/openmax/venc/omx_venc.c` → `libOmxVenc.so`
  （`Makefile.am:4-6`），component-name `OMX.allwinner.video.encoder.avc`（`omx_venc.c:397`），
  与板上 `gstomx-allwinner.conf` 的 `[omxh264videoenc]` 一致；输入端口仅支持 4 种 planar/semi-planar
  （`omx_venc.c:517-520`，**无 AFBC/LBC**）；外部单 fd 缓冲要求 UV 位于 `nStride*ALIGN16(H)`
  （`omx_venc_linux_adapter.c:179-184`，1080p ⇒ 2,088,960）；`OMX_VIDEO_PARAM_QUANTIZATIONTYPE` 与
  `OMX_VIDEO_CONFIG_AVCINTRAPERIOD` 在 Linux adapter **未实现**（QP 范围硬编码 6..45，
  `omx_venc.c:2809-2810`）；profile/level 缺省 High/Level51（`omx_venc.c:556-557`）。

**色彩标记差异（重要方法学）**
- demo 输出流标记为 `color_range=tv, color_space/transfer/primaries=bt709`；**我方 VA 输出与 OMX 输出均无标记**；
  原始 NV12 源亦无标记。⇒ 用 ffmpeg `psnr` 滤镜比较时，若两侧标记不同会**自动插入色彩/范围转换**，
  得到 ≈23.7 dB 的**假 PSNR**；必须用**原始平面直接比较**，或在两侧 `setparams` 强制相同标记后再比。
- 直接平面比较（`colour_diag.py`，首帧）：demo **51.498 dB**、VA **48.693 dB**、OMX **47.355 dB**，
  三者最佳候选均为 identity，线性拟合斜率 0.9995–0.9999。

**对齐后的 7 轮交错对照**（同源 60 帧 1920×1080 NV12 `ea8bc8709a1ac9ad`；请求同为 8 Mbps、GOP/IDR 30、
无 B、30 fps、level 42、qp 10–51；14 次全 `rc=0`；两侧 VE2 IRQ 每轮恰 60；`sudo60s=0`、sessions 恒定、boot 未变）

| 项 | demo `vencoderdemo`（`-pformat 0`） | VA `h264_vaapi`＋我方驱动 |
| --- | --- | --- |
| 编码吞吐中位／最慢 fps | **68.415／63.492**（0 离群） | **59.524／58.881**（0 离群） |
| 输出帧数 | **60／60** | **60／60** |
| 输出字节 | 1,999,226（7 轮完全相同） | 1,998,892（7 轮完全相同） |
| 净荷平均／1 秒峰值 | **7.997／8.907 Mbps** | **7.996／8.979 Mbps** |
| 严格软解 | rc=0 | rc=0 |
| PSNR avg／min（两侧同色彩标记，偏移 0） | **47.666／44.834 dB** | **47.753／44.955 dB** |
| profile／level | High／**42** | High／**42** |
| 帧型 | I×2＋P×58 | I×2＋P×58 |
| 逐轮确定性 | 完全确定 | 完全确定 |

**结论**
- 在**同源、同请求**下，我方 VA 编码与厂商 demo **质量与码率等价**（PSNR 47.753 vs 47.666 dB，
  差 0.087 dB；净荷 7.996 vs 7.997 Mbps），帧数、profile/level、帧型、逐轮确定性、严格软解全部一致。
- **吞吐：demo 中位 68.415 fps 对我方 59.524 fps（我方约低 13%）**，两侧均 0 离群；这是同源同请求下的
  实测差，可作为性能差距记录（我方路径含 VA 表面/上传与同步开销）。
- 与 OMX 编码器相比（上一节）：OMX 丢 1–4 帧且输出不稳定，我方与 demo 均 60/60 且确定；
  OMX 该 gst-omx 构建无 profile/level 属性（固定 High/Level51），故 level 不可对齐。
- **可记录的我方差异项**：我方编码输出**不写色彩描述（VUI 无 color description）**，而 demo 写
  `bt709/tv`；这不影响像素（原始平面比较一致），但会影响下游按标记做转换的客户端——列为后续改进候选。

##### 编码吞吐差距归因（尺寸扫描）与 `async_depth` 限制（2026-12-08，boot `49391fab…`）

**方法**：同源 60 帧 NV12，三档尺寸（320×240／1280×720／1920×1080，码率 800k／4M／8M），
VBV 已按 `demo -v = bps/8` ↔ `VA -bufsize = bps` 对齐（我方驱动只接受 `window_size ∈ {0,1000}`）；
三臂（demo `-pformat 0`、VA `-async_depth 1`、VA `-async_depth 4`），各 2 轮交错；
每次记录 rc、输出帧数、耗时、VE2 IRQ、字节／净荷／1 秒峰值、严格软解、色彩安全 PSNR。
（本节是**归因探针**，正式吞吐证据仍是上一节 7 轮交错。）

| 尺寸（每帧输入） | demo ms/帧 | VA `depth=1` | VA `depth=4` | Δ(VA1−demo) |
| --- | ---: | ---: | ---: | ---: |
| 320×240（0.115 MB） | **1.167** | 5.734 | 5.566 | **+4.567** |
| 1280×720（1.38 MB） | **5.708** | 11.425 | 11.167 | **+5.717** |
| 1920×1080（3.11 MB） | **12.492** | 21.159 | **rc=244 失败** | **+8.666** |

**结论**
- 差距可线性分解为 **固定 ≈4.4 ms/帧 ＋ ≈1.37 ms/MB 输入**（三点拟合：4.567／5.717／8.666 ms）。
- **固定部分与帧尺寸无关**：320×240 时 demo 仅 1.167 ms/帧而我方 5.734 ms/帧 ⇒ 差距主要来自
  **ffmpeg＋VA 编码管线的每帧固定开销**（`hwupload` 的 derive/map/memcpy/unmap、滤镜与编码器封装）
  与我方驱动每帧表面/缓冲处理，**不是 VE2 编码本身**（两侧 VE2 IRQ 每轮均为 60）。
- **尺寸相关部分**（≈1.37 ms/MB）与「软件上传 NV12 到 CMA（memcpy＋cache 同步）」的量级一致。
- **`async_depth 4`**：320×240／1280×720 可用但仅快 0.17–0.26 ms/帧；**1920×1080 失败**：
  `Failed to create bitstream output buffer: 11 (list argument exceeds maximum number)` → `Encode failed: -12`
  （我方驱动对编码输出缓冲返回 `VA_STATUS_ERROR_MAX_NUM_EXCEEDED`，该轮 VE2 IRQ 仅 3）
  ⇒ **1080p 下不支持 >1 帧在飞**；记为限制与后续候选。
- 质量（三档均 60/60 帧、严格软解 rc=0、High／level 42、I×2＋P×58；PSNR 为色彩安全口径）：
  320p demo 50.868／44.816 dB（0.801 Mbps）对 VA 48.320／42.358 dB（0.658 Mbps）；
  720p 47.921／44.739 对 47.143／43.749；1080p 47.666／44.834 对 47.753／44.955。
  ⇒ 小尺寸 demo 用了更多码率（0.80 对 0.66 Mbps）因而 PSNR 更高；1080p 两者等价。

**已定论边界：标准 VA-API 无编码色彩描述字段**
- libva 2.22 的 `VAEncSequenceParameterBufferH264` VUI 仅有 `aspect_ratio_info_present_flag`／`aspect_ratio_idc`／
  `timing_info_present_flag`／`num_units_in_tick`／`time_scale`／`bitstream_restriction_flag`／
  `log2_max_mv_length_horizontal|vertical`；**没有** `colour_primaries`／`transfer_characteristics`／
  `matrix_coefficients`／`video_full_range_flag`；`va.h` 亦无任何色彩相关 `VAConfigAttrib`／`VAEncMiscParameter`
  （解码侧 `va_dec_h264.h` 同样没有）。
- ⇒ demo 输出带的 `color_range=tv / color_space=bt709 / transfer=bt709 / primaries=bt709` **无法由客户端通过
  标准接口请求**，只能来自厂商编码器自身；我方保持**不写色彩描述**（未标记）为安全默认，
  按 AGENTS「无法确认所需能力…不用版本猜测或扩报能力兜底」**不硬编码、不猜测**。
  该差异只影响按标记做转换的下游客户端，不影响像素（原始平面比较一致）。

##### 编码每帧固定开销拆分（入口分账，临时探针已撤回）与 `MAX_NUM_EXCEEDED` 精确定位（2026-12-08，boot `49391fab…`）

**A) `async_depth>1` 在 1080p 返回 `VA_STATUS_ERROR_MAX_NUM_EXCEEDED` 的确切上限**
- 返回点：`create_buffer`（`src/va_driver/objects.rs:547-607`）→ `store::cc_rs_buffer_alloc`
  （`src/va_objects.rs:65-90`）中 `total = used + size*count`，**`if total > limit … return MAX_NUM_EXCEEDED`**，
  `limit = MAX_BUFFER_BYTES = 24 * 1024 * 1024`（`src/va_driver.rs:59`），`used` 为当前存活缓冲字节累计
  （`destroy_buffer` 经 `cc_rs_buffer_drop` 归还）。
  ⇒ **上限是「存活缓冲总字节 24 MiB」，不是槽位（`MAX_BUFFERS = 2*128+8 = 264`）、不是 ID（`have_ids` 基于
  `VA_INVALID_ID`）、也不是表面（`MAX_SURFACES = 64`）。**
- ffmpeg 7.1.5 每个在飞输出缓冲申请 `3*surface_width*surface_height + (1<<16)`
  （`libavcodec/vaapi_encode.c:2015-2018`；`surface_*` 为 16 对齐尺寸）：
  1080p（1920×1088）＝ **6,332,416 B/个** ⇒ 4 个＝**25,329,664 B > 25,165,824 B（超 163,840 B）** 失败，
  3 个＝18,997,248 B 可用 ⇒ **1080p 最大在飞 3 帧**；720p（1280×720）＝2,830,336 B/个 ⇒ 最多 8；
  320×240＝295,936 B/个 ⇒ 最多 85。

**B) 入口分账（临时探针 `9bbf732df3305855`，`LIBVA_CEDARC_ENC_ENTRY_TRACE=1`；测完已撤回并重建，驱动 SHA
`76a73733f94056c4` 校验一致；探针开/关两次运行耗时与输出字节完全相同＝无行为影响）**

1080p／60 帧／CBR 8 Mbps（墙钟 15.833 ms/帧）：

| 入口 | 调用数 | 总 ms | ms/帧 |
| --- | ---: | ---: | ---: |
| `end_picture`（含 `ve2_encode` 7.8345） | 60 | 656.878 | **10.9480** |
| ├ `ve2_encode`（`VideoEncodeOneFrame`，VE2 等待） | 60 | 470.073 | 7.8345 |
| └ `end_picture` 自身 | — | — | **3.1135** |
| `unmap_buffer` | 178 | 436.797 | **7.2799** |
| `map_buffer2` | 178 | 19.578 | 0.3263 |
| `derive_image` | 62 | 6.247 | 0.1041 |
| `create_buffer` | 129 | 5.875 | 0.0979 |
| `destroy_buffer` | 126 | 1.355 | 0.0226 |
| `destroy_image` | 62 | 0.710 | 0.0118 |
| `begin_picture` / `render_picture` / `sync_surface` | 60/60/60 | 0.629/0.470/0.116 | 0.0105／0.0078／0.0019 |

- **我方驱动每帧 10.98 ms**（入口合计 18.81 − 内含的 `ve2_encode` 7.83），其中
  **`unmap_buffer` 7.28 ms/帧是最大单项**，`end_picture` 自身 3.11 ms/帧，其余合计 ≈0.59 ms/帧；
  **ffmpeg 侧 ≈4.85 ms/帧**（15.833 − 10.976，含其向映射缓冲的 memcpy、滤镜与编码器封装）。
- 320×240／60 帧／800 kbps（墙钟 5.483 ms/帧）：驱动 2.18 ms/帧（`end_picture` 1.286 含 `ve2_encode` 0.516；
  `sync_surface` 0.916；`map_buffer2` 0.197；`derive_image` 0.165；`unmap_buffer` **0.119**），
  ffmpeg 侧 ≈3.31 ms/帧。
- **上传-only 交叉验证**（`hwupload`＋`wrapped_avframe -f null`，无 VE2）：1080p **6.517 ms/帧**、
  320×240 **3.417 ms/帧**。

**C) 与上一节「固定 ≈4.4 ms/帧 ＋ ≈1.37 ms/MB」的对应**
- 固定部分（≈4.4 ms）：320×240 下 ffmpeg 侧 ≈3.31 ms ＋ 我方非 VE2 ≈1.66 ms —— **以 ffmpeg 侧为主**。
- 尺寸相关部分：`unmap_buffer` 从 320×240 的 0.119 ms/帧涨到 1080p 的 **7.28 ms/帧**（≈2.3 ms/MB），
  是我方驱动在编码路径上的最大单项；但**上传-only 运行整体只有 6.517 ms/帧**（小于编码运行的
  `unmap_buffer` 单项），说明该 7.28 ms 中有**只在编码路径才发生**的成分
  （把缓冲交给 VE2 前的 cache 维护/同步，或与在飞帧相关的等待）—— **具体构成待进一步拆分**。
- `end_picture` 自身 3.11 ms/帧（1080p）／0.77 ms/帧（320×240）同样值得后续拆分。

**后续候选（未实现）**：① 编码路径 `unmap_buffer` 的每帧 cache 维护/同步范围与是否可复用映射；
② `end_picture` 自身 3.11 ms/帧；③ 把 `MAX_BUFFER_BYTES` 与在飞帧数的关系显式化
（1080p 目前最多 3 帧在飞，`async_depth=4` 会因 24 MiB 预算超限而失败）。

##### 编码路径 `unmap_buffer` / `end_picture` 子步分账（2026-12-08，boot `49391fab…`，kernel `6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511`；临时探针已撤回）

**A) 推翻上一节的假设**——上一节推测 `unmap_buffer` 的 7.28 ms/帧 主要来自 DMA-BUF cache 维护/同步或与在飞帧相关的等待。实测**两者都不是**：

- **DMA-BUF 同步可忽略**：`sync_end`（`DMA_BUF_IOCTL_SYNC` END）**0.0073–0.0096 ms/帧**（占 `unmap_buffer` 的 0.1%）；`sync_start` 0.0044–0.0061 ms/帧。
- **在飞帧等待为 0**（静态已证）：`encoder_in_flight` 只在 `submit_owned_uhd_with` 置位（`src/va_driver/submit/encode.rs:117/121`），
  而 `owned_uhd` 要求 `(*d).profile == VAProfileH264High && (width,height) == ENC_UHD && !imported && upload_state == CmaReady`
  （`encode.rs:180-184`）⇒ 1080p 走普通 `submit()`，`unmap_buffer` 里的 `wait_encoder_idle` 永不触发。
- **`munmap` 0.79–0.83 ms/帧**。
- **主项是等全局驱动互斥量**：`unmap_lock` **5.28–6.38 ms/帧，占 `unmap_buffer` 的 80–85%**；该锁由
  `end_picture → submit() → VideoEncodeOneFrame`（`sdk_encode` 7.90–8.22 ms/帧）持有——普通 `submit()` 路径**不**像
  UHD 路径那样在 VE2 编码期间释放 guard。

1080p（1920×1080，CBR 8 Mbps，GOP30，IPPP，High/4.2，`async_depth 1`），每帧 ms：

| 子步 | calls/帧 | 60 帧（探针 3 轮） | 600 帧 |
| --- | ---: | ---: | ---: |
| `unmap_gate`（`lock_upload_unmap`） | 2.97 | 0.0110–0.0337 | 0.0169 |
| **`unmap_lock`（等全局锁）** | 2.97 | **5.8810–6.3783** | **5.2806** |
| `unmap_buffer_with`（END+munmap 整体） | 2.97 | 0.6261–0.8452 | 0.8130 |
| ├ `sync_end` | 1 | 0.0073–0.0075 | 0.0096 |
| └ `munmap` | 1 | 0.6106–0.8304 | 0.7939 |
| `map_upload` / `sync_start` | 1 | 0.0545–0.0574 / 0.0048–0.0055 | 0.0575 / 0.0061 |
| `end_call`（`end_picture` 主体） | 1 | 10.9737–11.1056 | 12.1014 |
| ├ `enc_finish` | 1 | 0.0186–0.0205 | 0.0217 |
| └ `enc_submit` | 1 | 10.9525–11.0827 | 12.0761 |
| &nbsp;&nbsp;├ `hold_input`（dup+fstatfs+exporter+lseek） | 1 | 0.0812 | 0.0889 |
| &nbsp;&nbsp;├ `pre_add_input`（`submit_held` 入口→`AddOneInputBuffer` 前） | 1 | 0.4899 | 0.6146 |
| &nbsp;&nbsp;│ ├ `check_input_ready`（非阻塞 poll） | 1 | 0.0158 | 0.0181 |
| &nbsp;&nbsp;│ ├ `release_cached_inputs` | 1 | 0.0012 | 0.0011 |
| &nbsp;&nbsp;│ └ **`get_ve_iommu_addr`** | 1 | **0.4700** | **0.5920** |
| &nbsp;&nbsp;├ `sdk_add_input` | 1 | 0.0097–0.0115 | 0.0108 |
| &nbsp;&nbsp;├ **`sdk_encode`（`VideoEncodeOneFrame`）** | 1 | **7.8718–7.9107** | **8.2165** |
| &nbsp;&nbsp;├ `sdk_already_used` | 1 | 0.0028–0.0039 | 0.0036 |
| &nbsp;&nbsp;├ `sdk_get_bitstream` | 1 | 0.7368–0.7541 | 1.0174 |
| &nbsp;&nbsp;├ `sdk_copy_packet` | 1 | 0.0316–0.0401 | 0.0301 |
| &nbsp;&nbsp;├ `sdk_free_bitstream` | 1 | 0.7291–0.7389 | 1.0031 |
| &nbsp;&nbsp;├ `enc_validate` / `enc_publish` / `enc_packet_free` / `enc_commit` | 1 | 0.0428–0.0449 / 0.0149–0.0159 / 0.0032–0.0035 / 0.0023–0.0024 | 0.0576 / 0.0173 / 0.0047 / 0.0029 |
| &nbsp;&nbsp;└ **未归账（`submit()` 内未计时部分）** | — | **≈0.95** | **≈1.01** |

320×240（800 kbps，60 帧）：`unmap_lock` 0.1854、`munmap` 0.0456、`sync_end` 0.0032、`sdk_encode` 0.5297、
`sdk_get/free_bitstream` 0.2054/0.2057、`get_ve_iommu_addr` 0.0643、`pre_add_input` 0.0688、`enc_submit` 1.3926、未归账 ≈0.36。

**B) 关键新发现：1080p 每帧重新映射 IOVA**。`submit_held` 的映射缓存 key 只在
`cache_profile && (width,height) == ENC_UHD` 时构造（`src/cedar_encoder.rs`），`cache_profile` 又要求
`owned_uhd && H264 High` 或 `owned_input && JPEG Baseline` ⇒ **1080p H.264 每帧都 `release_cached_inputs`（0.001 ms）
并重新 `VideoEncoderGetVeIommuAddr`（0.47–0.59 ms/帧）**；UHD 路径已有 3 槽映射缓存。

**C) 口径修正（影响此前所有 60 帧单跑结论）**：1080p 墙钟 60 帧 **16.250 ms/帧** vs 600 帧 **12.678–13.863 ms/帧**
⇒ 60 帧口径含约 **3.5 ms/帧（≈210 ms 一次性）** 的进程启动/VA 初始化/编码器打开/表面分配摊销，**偏悲观约 25%**。
但子步每帧值在 60/600 帧下一致（`unmap_lock` 5.88 vs 5.28、`sdk_encode` 7.90 vs 8.22、`get_ve_iommu_addr` 0.47 vs 0.59）
⇒ 子步是真实每帧成本，一次性开销只体现在墙钟上。

**D) 测量条件与工具限制**
- 板端**无 strace/ltrace**；`perf` 6.12 可用但该内核**没有 `syscalls:*` 事件**（`/sys/kernel/tracing/events/syscalls` 不存在，
  `raw_syscalls` 目录为空）⇒ `perf trace` 不可用，子步分账只能用进程内探针。
- 板端系统安装的驱动是 **`0.1.0-13` / SHA `4b6983aae93e5efa`**（不是已验证基线）；本轮全部测量用进程私有
  `LIBVA_DRIVERS_PATH` 装载已验证基线 `76a73733f94056c4`。
- 同一 boot、同一基线驱动、1080p 60 帧曾出现 **1750 / 1325 ms 离群**，重复 3 轮为 **982 / 1024 / 949 ms** ⇒ 单跑不可用。
- 探针行为中性：探针驱动＋探针关闭 943 ms / **1,998,892 B**（与基线字节完全相同）；基线/探针交错 3 轮
  982/981、1024/1002、949/968 ms。

**E) 可优化性判断（标准 VA-API 语义内，均未实现）**
1. **非 UHD 路径在 `VideoEncodeOneFrame` 期间释放全局锁**：UHD 路径已有先例（`submit_owned_uhd_with` drop guard +
   `encoder_in_flight` 记账 + `vaDestroyImage` 等待在飞帧以限制 CMA 表面数）。内部互斥量，不改变 VA-API 语义。
   上限：若上传与编码完全重叠，墙钟可从 12.7–16.4 降到 `max(编码 ≈11.1, 上传-only 6.517)` ≈ **11.1 ms/帧**；
   必须实测，并保留 CMA 表面上界（1080p 每表面 3.1 MB，板端 `CmaFree` 54,168 kB）。
2. **把 IOVA 映射缓存扩展到非 UHD 几何**：省 `get_ve_iommu_addr` 0.47–0.59 ms/帧（≈4%）。
3. **`unmap_buffer` 的 `munmap` 0.79–0.83 ms/帧**：映射复用可省，但须与所有权/归还语义一致。
4. **SDK `GetOneBitstreamFrame` / `FreeOneBitStreamFrame` 合计 1.42–2.02 ms/帧**：SDK 无旋钮，按既定原则只记录。
5. `submit()` 内**未归账 ≈0.95–1.01 ms/帧**（`cc_encode_validate_input` 内部的 `hold_input`、`input_geometry_status`、
   表面/缓冲查找等）**待后续拆分**。

**纪律**：本轮探针为 `src/enc_probe.rs`（28 个子步计数器，env `LIBVA_CEDARC_ENC_ENTRY_TRACE=1`）＋6 个文件插桩
（`lib.rs`/`surface.rs`/`va_driver/objects.rs`/`va_driver/submit.rs`/`va_driver/submit/encode.rs`/`cedar_encoder.rs`），
测完已**逐字节还原**、`enc_probe.rs` 已删除、`src/` 下零残留引用，重建后**驱动 SHA `76a73733f94056c4` 校验一致**；
`git diff --check` 干净；工作区 53 个文件未提交未推送。板测全程在 `flock -x /tmp/opencode/remote-192.168.2.163` ＋板端
`~/.cedar-hil.lock` 内执行，结束于 `BOARD_LOCK_FREE_END`、`refcnt_end=0`。

##### 非 UHD「释放全局锁」与「IOVA 映射缓存」候选的 1080p 实测（2026-12-08，boot `49391fab…`；实验补丁已撤回）

**实验实现（env 门控，测完已撤回）**
- **A** `LIBVA_CEDARC_EXP_LOCK_RELEASE=1`：非 UHD 自有 CMA 输入改走与 UHD 同构的隔离路径
  `submit_owned_uhd_with`（新增 `prepare_owned_input` / `submit_owned_input`，以 `owned_uhd=false, owned_input=true`
  调 `submit_held`），并把 `destroy_image` 的在飞节流条件由「仅 `ENC_UHD`」扩到「任意非只读图像」，
  以保留 UHD 路径原有的 CMA 表面上界。
- **B** `LIBVA_CEDARC_EXP_IOMMU_CACHE=1`：`submit_held` 的 `cache_profile` 增加 `owned_input && gate`，
  缓存 key 条件改为 `gate || UHD 形状`（key 仍由 `input_identity(fd)` ＋ 实际 width/height/pitch/y_offset/uv_offset 构造，
  3 槽上限与 `retire_owned_input` 拆除回收不变）。

**测量口径**：1080p 1920×1080、CBR 8 Mbps、GOP30、IPPP、High/4.2、`async_depth 1`、**600 帧**
（`-stream_loop 9` 复用 60 帧源）、5 配置 × **轮转 6 轮**（每轮内配置顺序轮转，消除「每轮首跑系统性偏慢」的位置效应）。

| 配置 | 6 轮 ms/帧 | 中位 | 最慢 |
| --- | --- | ---: | ---: |
| `base`（已验证基线驱动 `76a73733f94056c4`） | 13.588 / 13.282 / 13.482 / 14.237 / 13.460 / 13.298 | 13.471 | 14.237 |
| `off`（实验驱动，门控全关） | 13.178 / 12.695 / 13.093 / 14.193 / 12.657 / 13.035 | 13.064 | 14.193 |
| **A**（释放全局锁） | 12.908 / 12.835 / 12.665 / 13.227 / 13.290 / 13.305 | **13.068** | 13.305 |
| **B**（IOVA 映射缓存） | 11.470 / 11.580 / 11.543 / 11.732 / 11.517 / 11.377 | **11.530** | 11.732 |
| **AB** | 11.513 / 11.747 / 11.642 / 11.598 / 11.693 / 12.243 | **11.668** | 12.243 |

**结论**
1. **A 无收益**：中位 13.068 vs `off` 13.064（Δ≈0）。它确实消除了上一节 `unmap_lock` 5.28–6.38 ms/帧的等待，
   但墙钟不变 ⇒ **该锁等待不在关键路径上**（此工作点下 ffmpeg 并未让 hwupload 与 VE2 编码真正重叠）。
   按既定原则**记录并停止推进 A**。
2. **B 有明确收益**：中位 11.530 vs `off` 13.064 ⇒ **−1.534 ms/帧（−11.7%）**；最慢轮 11.732 vs 14.193（−17.3%）。
   与上一节 `get_ve_iommu_addr` 0.47–0.59 ms/帧同量级且更大（同时省掉每帧 `release_cached_inputs` 与 dup fd 释放）。
3. **AB ≈ B**：A 叠加在 B 之上无额外收益（11.668 vs 11.530，在噪声内）。
4. **正确性**：30 次运行全部 `rc=0` / 600 帧 / `ve2=600`，输出 **md5 全部相同 `b50b78458381`**（19,999,368 B），
   与基线逐字节一致；AB 输出严格软解 `rc=0`、0 错误行；`CmaFree` 全程 54.0–54.3 MB 无增长；`refcnt_end=0`。
5. **对照有效性**：门控全关的实验驱动（`off` 13.064）与基线驱动（`base` 13.471）差 3%，在噪声内。

**环境噪声（必须多轮）**：同一 boot 内 600 帧单跑出现过 **48.4 / 31.1 / 25.9 ms/帧** 的整轮离群——离群时**所有配置同时变慢**，
且每轮首个运行系统性偏慢；单跑或固定顺序比较会得出错误结论。

**后续（未实现）**
- **B 值得正式化**：去掉 env 门控、限定到已验证组合（H.264 High、非 UHD 几何、`upload_owned && !imported`）、
  保留 3 槽上限与 `retire_owned_input` 拆除回收，并补 `rust-check-encode` / `rust-check-submit` 离线回归。
  本次按纪律**未保留**实验补丁（正式化属独立步骤）。
- **`submit()` 内未归账 ≈0.95–1.01 ms/帧仍未拆分**：已排除 `cc_va_enc_coded_reset`（仅写 `Coded::EMPTY` 小结构体）
  与 `hold_input`（0.08–0.09 ms/帧，另一调用点已测）；剩余候选为 `cc_encode_validate_input` 内部**未计时**的
  `hold_input`（`submit()` 中 `owned_uhd` 为假时每帧调用一次）以及 `input_geometry_status` / 表面与缓冲查找，仍需探针。

**纪律**：实验补丁（`cedar_encoder.rs` +71 行、`va_driver/submit/encode.rs` +25 行、`va_driver/upload.rs` +2 行）
测完已**逐字节还原**、零残留引用，重建后**驱动 SHA `76a73733f94056c4` 校验一致**；`git diff --check` 干净；
工作区 53 个文件未提交未推送。板测全程在 `flock -x /tmp/opencode/remote-192.168.2.163` ＋板端 `~/.cedar-hil.lock` 内，
结束于 `BOARD_LOCK_FREE_END`、`refcnt=0`。

##### 候选 B 正式化：非 UHD H.264 High 的 IOVA 映射缓存（2026-12-08，boot `49391fab…`；改动**已保留**在工作区）

**代码改动**
- `src/cedar_encoder.rs` `submit_held`：新增局部量 `h264_high` 与 `uhd_shape`；`cache_profile` 由
  `owned_uhd && H.264 High || owned_input && JPEG Baseline` 扩为
  `owned_uhd && h264_high || owned_input && (h264_high || JPEG Baseline)`；
  key 条件由 `cache_profile && uhd_shape` 扩为 `cache_profile && (uhd_shape || owned_input && h264_high)`。
  key 仍由 `input_identity(fd)`（`fstat64` 的 dev/ino/size）＋实际 width/height/pitch/y_offset/uv_offset 构造；
  **3 槽上限、`retire_owned_input` 拆除回收、`release_cached_inputs` 行为不变**；
  非 UHD JPEG 与所有非自有（imported／非 CMA）输入仍走每帧 map/release。
- 新增 `#[cfg(feature = "encode-test-hooks")] #[no_mangle] cc_test_submit_owned`
  （等价 `cc_encode_submit_owned(..., owned_input=true)`）。
- `tests/test_cedar_encode.c`：伪造 SDK 的缓存分支参数化
  （`cache_w/h/stride/uv/y_offset/level/bitrate/uhd`），新增用例 `owned_non_uhd_iova_cache()`：
  同一 backing 连续两帧只映射一次（`gets==1`）、不同 backing 再映射、拆除只回收对应 mapping、
  非自有输入丢弃缓存并每帧 map/release。

**离线回归（通过）**
- `make rust-check-encode HOST_VA_CFLAGS=-I/usr/include` **rc=0**：`VA encode parameter/packet tests passed`、
  `owned UHD IOVA cache: PASS`、**`owned non-UHD IOVA cache: PASS`**、`cedar encoder software contract: PASS`。
- submit 通道 `cargo test --lib --features 'driver surface h264 hevc jpeg mpeg2 mpeg4 vpx h263'
  -- va_driver:: stream_codec::checks::tests --test-threads=1` **23 passed / 0 failed**。
- 当时并行测试会争用全局驱动锁，需加 `--test-threads=1`。v57 的
  `make rust-check-submit` 已串行执行完整测试集，并保留各测试内部的并发线程。
  宿主生成的 `va-abi.rs.d` 带有绝对路径，在开发容器中复用可能导致
  `No rule to make target`。不同环境使用独立的 `BUILD` 产物目录。
  当时缺少 `libva.pc`，需显式传 `HOST_VA_CFLAGS=-I/usr/include`。
  v57 在该目录有 VA 头时已可自动选择。

**包**：`make deb` → `0.1.0-16~b1`，**驱动 SHA `27b0908172886ec0`**（此前已验证基线为 `76a73733f94056c4`）。

**板测复验（同一 boot，私有 `LIBVA_DRIVERS_PATH`；1080p 600 帧，基线 vs 正式B 轮转 12 轮）**

| 配置 | 12 轮 ms/帧 | 中位 | 最慢 |
| --- | --- | ---: | ---: |
| 基线 `76a73733f94056c4` | 12.633 / 13.025 / 12.835 / 12.823 / 13.160 / 13.220 / 25.442 / 11.803 / 11.485 / 12.467 / 12.272 / 13.123 | **12.829** | 25.442（离群） |
| 正式B `27b0908172886ec0` | 12.572 / 22.763 / 12.017 / 12.552 / 11.660 / 11.813 / 11.890 / 11.450 / 10.873 / 11.345 / 10.973 / 12.315 | **11.852** | 22.763（离群） |

- **24 次运行全部 rc=0 / 600 帧 / ve2=600，md5 全部 `b50b78458381`（19,999,368 B）** ⇒ 与基线逐字节一致；
  正式B 600 帧输出严格软解 rc=0、0 错误行。
- 中位 **−0.977 ms/帧（−7.6%）**；剔除两个整轮离群后 **10/10 有效配对轮次均由正式B 更快**
  （均值 −0.825 ms/帧，范围 −0.061…−1.500）。此前带门控实验在较低负载下测得中位 −11.7%，
  幅度随环境负载变化但方向一致。
- 1080p 60 帧 15.183 ms/帧（md5 `94a6bfbc9959`）；320×240 60 帧 5.100 ms/帧（md5 `5e4fb07d0878`）。
- **UHD 3840×2160 L5.1（文档配方：紧密 NV12 输入、`-init_hw_device/-filter_hw_device`、`-b:v 8M -maxrate 8M -bufsize 8M`）**：
  基线 2159 ms / 27.791 fps 与正式B 2166 ms / 27.701 fps，**字节与 md5 完全一致（1,996,527 B，`e69ee5394ab9`）**，
  严格软解 rc=0，`ffprobe` 读出 `h264 / High / 3840×2160 / level 51` ⇒ **UHD 路径未受影响**。
  （此前一次用 `-vf scale=3840:2160` 造输入的 UHD 尝试在**两个驱动上同样**返回
  `end picture encode issue: 18 (invalid parameter)`，属命令口径问题而非回归。）
- `CmaFree` 全程 53.5–54.5 MB 无增长；`refcnt_end=0`；`/dev/shm` 输入已清理。

**口径提醒**：60 帧单跑含约 3.5 ms/帧 一次性启动摊销；须用 600 帧轮转多轮取中位/最慢；
整轮离群时**所有配置同时变慢**，单跑或固定顺序比较会得出错误结论。

**状态**：改动保留在工作区（**未提交未推送**），`git diff --check` 干净，工作区 53 个文件
（`src/cedar_encoder.rs` 与 `tests/test_cedar_encode.c` 本就在既有未提交改动集中）。
候选 A（非 UHD 释放全局锁）仍记录为**无收益**，不推进。

**后续**：`submit()` 内未归账 ≈0.95–1.01 ms/帧仍未拆分；`make rust-check-submit` 的并行挂起建议单独修
（加 `--test-threads=1`）；容器缺 `libva.pc` 的离线回归前置也建议单独补齐。

##### `vaDeriveImage` 读回缺口核查（VP9 P0／MPEG‑2 Simple）：标准客户端路径不可触达，只记录（2026-12-08，boot `49391fab…`）

**A) 未修改 ffmpeg 7.1.5 的读回入口（源码事实，`libavutil/hwcontext_vaapi.c`）**
- `derive_works` 由 frames-context 初始化时用一个**测试表面**调 `vaDeriveImage` 决定：成功且派生 fourcc 与期望 fourcc 一致才置 1。
- `vaapi_map_frame` 的 derive 分支条件是
  `ctx->derive_works && dst->format == hwfc->sw_format && ((flags & AV_HWFRAME_MAP_DIRECT) || !(flags & AV_HWFRAME_MAP_READ))`；
  否则走 `vaCreateImage` ＋ `vaGetImage`。
- `vaapi_transfer_data_from`（即 `hwdownload` / `av_hwframe_transfer_data` 的 CPU 读回）以 **`AV_HWFRAME_MAP_READ`（无 DIRECT）** 调用
  `vaapi_map_frame` ⇒ **恒走 `vaGetImage`**。
- 因此 `vaDeriveImage` 只在三类路径被调用：① `AV_HWFRAME_MAP_DIRECT` 直接映射（`av_hwframe_map`／`vf_hwmap mode=direct`）；
  ② 只写传输（`vaapi_transfer_data_to`，即 hwupload／编码上传路径）；③ `vaapi_map_to_drm_abh`。

**B) 板端实测（当前驱动 `27b0908172886ec0`，`LIBVA_TRACE` 逐线程 trace）**

| 用例 | `vaDeriveImage` | `vaGetImage` | ffmpeg debug |
| --- | ---: | ---: | --- |
| H.264 High 1080p（`hwdownload,format=nv12`，10 帧） | 1（探针，`ret = VA_STATUS_SUCCESS`） | 8 | `Direct mapping possible.` |
| VP9 P0 夹具（6 帧） | 1（探针，`ret = VA_STATUS_SUCCESS`） | 6 | `Direct mapping possible.` |
| MPEG‑2 Simple I/P 夹具（`LIBVA_CEDARC_MPEG2=1`） | 1（探针成功） | 0（解码失败） | — |

⇒ **更正既有记录**：「我方 `derive()` 要求 `(*s).bound`，使 ffmpeg 的 `derive_works` 探测恒为 0」**不成立**——
探针在我方驱动上**成功**（trace 显示 `vaDeriveImage ret = VA_STATUS_SUCCESS`，ffmpeg 打 `Direct mapping possible.`），
即 `derive_works=1`；ffmpeg 之所以不用 derive 做 CPU 读回，纯粹是它对 `MAP_READ`（无 DIRECT）传输的策略，与 `bound` 前置条件无关。

**C) VP9 P0 读回像素验收（走 `vaGetImage`）**
`-vf hwdownload,format=nv12 -f framehash` 的 **6/6 帧 SHA256 与软件参考
`.qa/ve0-fixtures/vp9-p0-ip.ivf.framehash` 完全一致**（参考格式确认为 NV12：本机软件解 `-pix_fmt nv12` 与存储哈希一致，
`-pix_fmt yuv420p` 不一致）。

**D) MPEG‑2 Simple**
I/P 夹具 `mpeg2-ip.mkv`（Simple 320×256）在 `LIBVA_CEDARC_MPEG2=1` 下**解码失败**
（`Failed to end picture decode issue: 18 (invalid parameter)`），与 CAPABILITIES「主线只开放小图逐行 Simple I」一致；
本树内没有文档提到的 704×576 全 I 样片，故本轮未能复验 MPEG‑2 Simple 读回——属**解码子集限制**，不是 derive 缺口。

**E) 处置（2026-12-08 历史结论，2026-12-09 已更新）**
- VP9 P0／MPEG‑2 Simple 的 `vaDeriveImage` 只读读回缺口**无法用本镜像未修改 `/usr/bin/ffmpeg` 的标准 CPU 读回路径触达**
  （该路径恒用 `vaGetImage`，且 VP9 P0 已 bit-exact）。因此**不纳入未验证上报、不改代码**。
- 若将来要用标准客户端验证 derive 读回，只能走 `AV_HWFRAME_MAP_DIRECT`（`hwmap=mode=direct`）或只写传输路径；
  但那会把读回入口从 `vaGetImage` 切到 `vaDeriveImage`，**必须同时重新验证所有 profile 的读回**，不能只补两个 profile。
- 纪律：本轮**无源码改动**；板测全程在 `flock -x /tmp/opencode/remote-192.168.2.163` ＋板端 `~/.cedar-hil.lock` 内，
  结束于 `BOARD_LOCK_FREE_END`、`refcnt=0`。

2026-12-09 已补上 VP9 P0／MPEG‑2 Simple 的只读 `vaDeriveImage` 准入，并纳入
`completed_decode_derives_and_maps_its_own_backing_read_only` 固定回归。该改动只对
显式 `AV_HWFRAME_MAP_DIRECT`／derive 客户端提供同对象只读映射；`make rust-check`
通过，AArch64 候选包为 `derive-vp9-mpeg2.deb`。板端原版 FFmpeg 的初始化探测已见
`vaDeriveImage` 成功，但 `hwmap=derive_device=drm:mode=read+direct` 在同设备
`ENOSYS` 失败，`hwmap=mode=direct` 也不可达；发行版 GstVA 无可协商的 CPU sink／
postproc 路径，因此逐帧标准客户端验收当前不可执行。证据在
`.qa/derive-vp9-p0-direct-hil-2/`。
另行用原版 FFmpeg 的 `vaCreateImage`／`vaGetImage` 路径复验 MPEG-2 Simple
1/1 帧与 PTS，Y/UV 最大绝对差均 1，VE0 `+3`、VE2 不变，末状态
`refcnt=0`、两引擎 `suspended`。证据在 `.qa/derive-mpeg2-getimage-hil/`。

##### `submit()` 未归账部分的拆分（2026-12-08，boot `49391fab…`；临时探针已撤回）

上一节记为「`submit()` 内未归账 ≈0.95–1.01 ms/帧」。用 8 个计数器的临时探针（`src/enc_probe.rs`，env
`LIBVA_CEDARC_ENC_ENTRY_TRACE=1`）把 SDK 调用之前的整段单独计时后，**该缺口已解释**：

| 计数器（每帧 ms） | 1080p 600 帧 | 1080p 60 帧 | 320×240 60 帧 |
| --- | ---: | ---: | ---: |
| `sub_submit_total`（整个 `submit()`） | 9.9072 | 9.3697 | 1.9165 |
| **`sub_pre_sdk`（SDK 调用前整段）** | **0.2897** | **0.5878** | **0.3644** |
| ├ `sub_geometry`（`input_geometry_status`） | 0.0009 | 0.0008 | 0.0005 |
| ├ `sub_recon`（`find_surface`＋`recon_matches`＋参考表面检查） | 0.0030 | 0.0019 | 0.0019 |
| ├ `sub_coded`（`find_buffer`＋`cc_va_enc_coded_reset`） | 0.0006 | 0.0006 | 0.0005 |
| ├ **`sub_validate_input`（`cc_encode_validate_input`）** | **0.2518** | **0.2568** | **0.1779** |
| │ └ **`hold_input_validate`（其内部 `hold_input`）** | **0.2481** | **0.2531** | **0.1754** |
| └ `sub_open`（`cc_encode_open`，仅首帧 1 次） | 0.0288（共 17.300 ms） | 0.3230（共 19.381 ms） | 0.1799（共 10.794 ms） |

**结论**
1. 未计时部分就是 SDK 调用之前的 `sub_pre_sdk`：**600 帧口径仅 0.2897 ms/帧**；60 帧口径 0.5878 ms/帧里
   0.32 ms 是一次性 `cc_encode_open`（17–19 ms）摊销到 60 帧。**`submit()` 内不再有大的未归账成本**；
   此前 0.95–1.01 的口径包含该一次性摊销与跨轮环境差异。
2. `sub_pre_sdk` 内最大项是 **`cc_encode_validate_input` 里的 `hold_input`（0.2481 ms/帧 @1080p）**，
   即每帧第二次 `fcntl(F_DUPFD_CLOEXEC)` ＋ `fstatfs64` ＋ `contiguous_exporter`（读 `/proc/self/fdinfo`）＋ `lseek64`；
   几何/recon/coded 查找合计仅 ≈0.005 ms/帧，可忽略。
3. 该轮 600 帧墙钟为 41.3 ms/帧（外部争用），但驱动侧计数自洽（`sub_pre_sdk` 各分项之和 ≈ 总值）。

**后续候选（未实现）**：`submit()` 在 `owned_uhd` 为假时先调 `cc_encode_validate_input`（内部一次 `hold_input`），
随后 `cc_encode_submit_owned` 又对**同一 fd、同一帧**做一次 `hold_input`——重复的身份/布局/exporter/fence 校验，
可省 ≈0.25 ms/帧（1080p，约占 600 帧墙钟 11.85 ms/帧的 2%）。但删除或复用会改变错误返回顺序
（非法输入几何目前会在打开编码器之前返回），需先确认 `rust-check-encode` / `rust-check-submit` 中依赖该顺序的用例，
并保持 `cc_encode_validate_input` 作为公开 ABI 的语义不变。

**纪律**：探针（`src/enc_probe.rs` 8 计数器 ＋ `lib.rs`/`va_driver/submit.rs`/`va_driver/submit/encode.rs`/`cedar_encoder.rs`
插桩）测完已**逐字节还原**、探针模块删除、`src/` 零残留引用，重建后**驱动 SHA `27b0908172886ec0`**
（与候选 B 正式化后的已验证值一致）；`git diff --check` 干净；工作区 53 个文件未提交未推送。

##### 剩余能力缺口的标准客户端可验证性核查（2026-12-08，boot `49391fab…`；无源码改动）

- **HEVC Main 编码**：`validate_hevc`（`src/va_encode.rs`）对 7 项差异中的 6 项（`seq_opts`／`amp`／`sao`／`td`／`lf_slices`／`pic_opts`）
  以及 `pic_qp != 26` 一并返回 `ATTR_NOT_SUPPORTED`；仅 `pic_qp` 有 SDK 候选旋钮，但按 2026-12-08 用户指示**不作为推进项**，
  其余 6 项 SDK 无旋钮 ⇒ **维持 opt-in 不上报**，本轮无改动。
- **`vaPutSurface` / subpicture / display attrs / image palette**：板端可用客户端为 `ffmpeg`／`ffplay`／`mpv`／`vainfo`／`gst-*`；
  GstVA 解码元素在设置 `GST_VA_ALL_DRIVERS=1` 后已可用；驱动仍没有 `vaPutSurface` 所需的 window-system surface；
  验收规则排除 ffplay／上屏／独立 DRM 消费，当前也没有已验证的 VA drawable 路径
  ⇒ **这些显示入口没有可验收的标准客户端路径** ⇒ 只记录，不改代码。

##### `submit()` 重复 `hold_input` 的省除（每帧一次校验）：已实现并复验（2026-12-08，boot `49391fab…`）

**评估（为何不能直接删除预校验）**
- `cc_encode_open` 已调用 `cc_encode_validate_config`，删掉预校验不会丢 config 校验；
  但预校验的错误映射是 `-22 → PARAM`，普通路径只有 `encode_error(r)`（`-22 → ENCODE`）⇒ 直接删除会改变 EINVAL 输入的状态码；
- 删除还会让编码器在输入校验之前被打开（无 VE2 时 `ENODEV` 会掩盖输入错误）⇒ 不可接受；
- 离线用例未断言该顺序（`tests/test_va_encode.c` 覆盖 `cc_va_enc_*`；`submit/tests.rs` 覆盖 `input_geometry_status` 与
  `submit_owned_uhd_with`；`tests/test_cedar_encode.c` 直接测 `cc_encode_validate_input` 公开 ABI）。
⇒ 采用**复用**方案：顺序、状态映射、exporter/连续性安全门与公开 ABI 全部不变，只是不再对同一 fd 同一帧校验两次。

**实现**
- `src/cedar_encoder.rs`：新增 `prepare_owned_input`（`validate_config` ＋ 一次 `hold_input`）、`submit_owned_input`
  （`submit_held(..., owned_uhd=false, owned_input=true)`）与测试钩子 `cc_test_prepare_submit_owned`。
- `src/va_driver/submit/encode.rs` `submit()`：对**自有非 UHD 输入**改为「`prepare_owned_input` → 编码器打开 → `submit_owned_input`」；
  UHD 隔离路径（`submit_owned_uhd_with`）与非自有输入路径（`cc_encode_validate_input` ＋ `cc_encode_submit_owned`）完全不变。
- `tests/test_cedar_encode.c`：新增 `owned_prepared_submit_holds_once()`——断言每帧只 1 次 `fstatfs64` ＋ 1 次 fdinfo 读、
  IOVA 映射缓存仍命中、非法布局在触碰 SDK 之前被拒、拆除后关闭编码器。

**离线回归**：`make rust-check-encode HOST_VA_CFLAGS=-I/usr/include` **rc=0**
（`VA encode parameter/packet tests passed`、`owned UHD IOVA cache: PASS`、`owned non-UHD IOVA cache: PASS`、
**`owned prepared submit holds once: PASS`**、`cedar encoder software contract: PASS`）；submit 通道 `--test-threads=1`
**23 passed / 0 failed**。

**板测复验**（正式B `27b0908172886ec0` vs h1 `258550a31e7c4b31`，1080p 600 帧轮转 6 轮）

| 配置 | 6 轮 ms/帧 | 中位（剔除离群） |
| --- | --- | ---: |
| 正式B | 29.115（离群）/ 11.823 / 11.552 / 13.238 / 11.773 / 12.793 | 11.823 |
| h1（每帧一次 `hold_input`） | 12.047 / 11.652 / 12.047 / 11.305 / 11.463 / 11.397 | **11.558** |

- 12 次运行全部 rc=0 / 600 帧 / ve2=600 / **md5 全同 `b50b78458381`**（19,999,368 B）；60 帧 `94a6bfbc9959`、
  320×240 `5e4fb07d0878`、**UHD 3840×2160 L5.1 `e69ee5394ab9`（27.410 fps，严格软解 rc=0）** 全部与此前一致。
- 中位 **−0.265 ms/帧（−2.2%）**，与探针测得的重复 `hold_input` 0.2481 ms/帧吻合；5 个有效配对中 4 个由 h1 更快
  （均值 −0.663，含一次 +0.495 的反向）。
- `refcnt_end=0`、`CmaFree` 54.5 MB。

**状态**：改动保留在工作区（**未提交未推送**），`git diff --check` 干净，工作区 53 个文件；
当前树构建的驱动 SHA 为 **`258550a31e7c4b31`**（前一已验证值 `27b0908172886ec0` 的包仍在 `/tmp/opencode/formalB.deb`）。

##### Imported PRIME2 prepared submit 与 surface 生命周期缓存（2026-12-10）

2026-12-08 的 prepared-input 路径最初只覆盖驱动自有非 UHD 输入。当前主树把同一
机制扩展到外部 imported PRIME2 输入，并在已有 profile 门控内缓存其 IOVA 映射。

- `prepare_input()` 先校验 config、布局、CMA exporter、对象大小和 fence，只执行
  一次 `hold_input()`。`submit_prepared_input()` 随后复用该 fd 和已验证范围，
  不再由 `submit()` 做第二次 `fcntl`／`fstatfs64`／fdinfo／`lseek64`。
- imported surface 的 `CcBacking` 持有外部对象的 dup fd，因此缓存映射可以存活到
  `vaDestroySurfaces`。`retire_surface_input()` 在 surface 销毁时按 fd 或
  `(dev, ino)` 退休对应缓存，encoder close 仍统一释放全部剩余映射。
- 非 H.264 High／JPEG Baseline 或不满足 key 条件的输入保持逐帧 map/free。
  直接调用公开 `cc_encode_submit()` 的临时输入也继续逐帧释放，不获得 surface
  生命周期缓存。
- `destroy_surfaces()` 在 VE2 编码在飞时等待，避免 imported 输入映射在编码完成前
  被退休。

**离线门禁**：开发容器内 `make rust-check` 退出 0，Rust **47 passed / 0 failed**，
编码 C 用例新增 `external prepared submit holds once` 与
`imported prepared submit reuses surface mapping`，全部 H.264／HEVC／JPEG／
MPEG‑2／MPEG‑4／VPx／H.263 离线检查通过。证据在
`.qa/encode-prepared-imported-20261210/`。本批没有板端 fps 对照，不能把删除的
syscall 或 IOVA 操作直接换算成正式吞吐收益。随后 AArch64 主包构建成功，
`make deb-audit` 通过驱动和七个 anchor 检查。包为
`libva-cedarc_0.1.0-16_arm64.deb`，SHA-256 `858daad1…`，包内驱动
`a41449f0…`、Build ID `86e2d248…`。同 boot 的 stock FFmpeg 软件上传回归在
AVC High 720p、AVC High 1080p 与 JPEG Baseline 720p 各 60 帧上均 rc=0，
两个包的输出逐用例字节相同、全帧严格软解通过。批末 `refcnt=0`、VE0/VE2
suspended、无设备持有者和媒体进程。该批只证明提交路径无回归，软件上传
不经过 external PRIME2 缓存，单轮值不作性能结论。

##### 当前树解码回归（候选 B ＋ `hold_input` 省除之后）与 MPEG‑2 Simple 全 I 复验（2026-12-08，boot `49391fab…`）

**A) 解码回归**：当前树驱动 `258550a31e7c4b31` vs 上一已验证值 `27b0908172886ec0`；未修改 `/usr/bin/ffmpeg`，
`-hwaccel vaapi -hwaccel_output_format vaapi -vf hwdownload,format=nv12 -f framehash`：

| 样片 | 帧数 | 两驱动逐帧哈希 | 与软件参考 |
| --- | ---: | --- | --- |
| VP8 1080p60 `vp8.ivf` | 600/600 | ✅ 一致 | ✅ 600 帧（参考＝软件 `-pix_fmt nv12`） |
| AVC High 1080p60 | 150/150 | ✅ 一致 | ✅ 150 帧 |
| MJPEG 1080p60 `mjpeg.avi` | 300/300 | ✅ 一致 | —（参考非 nv12 口径，本轮只做两驱动一致） |
| HEVC Main10 3840×2160 | 120/120 | ✅ 一致 | —（10-bit 参考为 `>>2` 口径） |
| VP9 P2 3840×2160（`-nofind_stream_info -threads:v 1`） | 120/120 | ✅ 一致 | —（同上） |
| VP9 P0 320×240 | 6/6 | ✅ 一致 | ✅ 6 帧 |

全部 rc=0、自然 EOF；VE0 中断与帧数相符（VP8 1200／AVC 150／MJPEG 300／HEVC 120／VP9 P2 120／VP9 P0 6）。
⇒ **候选 B（IOVA 映射缓存）与 `hold_input` 省除均未影响解码路径**。

**B) MPEG‑2 Simple 全 I（本轮自造样片）**：`testsrc2=704x576:rate=25` → `mpeg2video -profile:v simple -g 1 -bf 0`
（`ffprobe` 读出 `mpeg2video / Simple / 704×576`）；`LIBVA_CEDARC_MPEG2=1` 下 **rc=0 / 60 帧 / VE0 IRQ +180**。
读回与软件 NV12 **非 bit-exact**，首帧量化：**Y `max_abs_diff=1`（811/405,504 字节不同）、UV `max_abs_diff=1`（490/202,752 字节不同）**
⇒ 与文档既有的「max_abs_diff=1」一致，属**已验舍入差**，不是新缺口（按规范报逐平面上限，不写成 bit-exact）。

**2026-12-10 后续：MPEG‑2 Simple 连续 I/P。** 上一独立-I 门禁已扩展为同一
context 的连续 I/P：保留上一参考 surface，校验 P 的 token/结果/backing，
当时每个完整 AU 以 `DecodeVideoStream(eos=1)` 同步完成。默认包不再需要
`LIBVA_CEDARC_MPEG2=1`。原版 FFmpeg 对 704×576、5 I＋55 P、60 帧为
rc=0／60/60，VE0 `+125`、VE2 0、`CmaFree` 回差 0；原始 NV12 的 Y/UV
对软件参考最大绝对差均为 2。`vainfo` 默认列出
`VAProfileMPEG2Simple: VAEntrypointVLD`。证据在
`.qa/mpeg2-simple-ip-20261210/`。B 帧 Main 的接口级负结果不变。

**v57 的 MPEG‑2 Simple 改用 `eos=0`。** 对实载 `libawmpeg2.so`
（SHA-256 前缀 `f93ffabbb28c3147`）核对 `Mpeg2JudgeNextStartCode`。
静态检查显示入口剩余字节数不超过 64 或定位后余量小于 64 时可返回
`NO_BITSTREAM`。两处判断在 ELF 偏移 `0x3478` 和 `0x353c`，
本地静态分析记录为 `ev_611f9529be8c61161b86582b4ffcfd10004c0e4039fdbb1590ef3f9f39d2ee10`。
单独提供 4 字节 picture 起始码的实板试验中，首图绑定成功但 SDK 返回 5，
输出 0/60。改用已验证序列头及扩展的 150 字节重复段后，连续 I/P 60 帧、
全 I 96 帧与 v56 各自逐字节相同。另验连续 600 帧，详见
[主树对照与边界条件](HIL-MATRIX.md#mpeg-2-simple-单帧完成)。
重复段只适用于本次验证的 Simple I/P，不能据此上报通用 MPEG-2 Main。

**C) H.264 High10**：CAPABILITIES 已定论「本 SDK 在本板上对 High10 的解码输出本身无效」（OMX 路径取样 0/3,540 与软件 `>>2` 不符），
split‑10／高 8 位布局不可推进 ⇒ **标准 VA-API 内不可闭合，只记录**。

**D) 解码侧落后 OMX 4.3%–11.3% 的杠杆盘点（均未实现）**
- **结构性、不可压缩**：VE 等待（如每 AU 8.36 ms 中 7.229 ms 为 VE `wait`；合同要求 `vaEndPicture` 同步到当前 AU 的真实完成，无法跨帧流水）。
- **已收敛**：空轮询（250 µs×8，+11%～+20%）；四字节 NAL 长度前缀；HEVC Main10 的 IOVA 复用（GET/FREE 118/118→7/7，54.188→57.567 fps）。
- **旧审计为负，P0 UHD 后续重开并已成功**：原通用路径（H.264／MPEG‑2／MPEG‑4／VP8／VP9 P0）审计轮只交付 1 帧。VP9 P0 UHD 后来补齐 FBM 池、bind、完成、SDK 返回和显示返回证据，600 帧默认复用达到 `77.533／77.084 fps`。H.264／MPEG‑2／MPEG‑4／VP8 的未验场景仍不据此外推。
- **未试的候选**：解码期间释放全局 `LOCK`（当前整个 SDK 提交＋VE 等待都持锁，多线程客户端无法重叠；编码侧已有 `encoder_in_flight` 先例）。
  注意：单线程 FFmpeg 客户端可能无收益，且必须保持 `vaEndPicture` 同步合同。
- **口径提醒**：加 `-hwaccel_output_format vaapi` 后读回开销整体消失，VA 落后 OMX 仅 4.3%–11.3%；「客户端开销」是口径选择而非固有成本。

**纪律**：本轮无源码改动；板测全程在 `flock -x /tmp/opencode/remote-192.168.2.163` ＋板端 `~/.cedar-hil.lock` 内，
结束于 `BOARD_LOCK_FREE_END`、`refcnt=0`；暂存已清理。

##### OMX 对照矩阵复跑（当前树 `258550a31e7c4b31`）＋ 逐帧分账 ＋ 解码 LOCK 杠杆评估（2026-12-08，boot `49391fab…`，kernel `6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511`）

**A) 矩阵复跑**（3 轮交错；VA＝未修改 `/usr/bin/ffmpeg -hwaccel vaapi -hwaccel_device /dev/dri/renderD128
-hwaccel_output_format vaapi -c:v wrapped_avframe -f null`；OMX＝`gst-launch-1.0 … ! <omx 元素> ! fakesink sync=false`，
私有 `GST_OMX_CONFIG_DIR` ＋ 板端 `gstomx.conf`（SHA `65c665ca6b3e645d`）；计时＝进程启动到退出）

| codec / 样片（SHA） | 帧 | VA 中位 fps | OMX 中位 fps | VA vs OMX | 文档值（旧 boot） |
| --- | ---: | ---: | ---: | ---: | ---: |
| AVC High 1080p60（`e0df96e1`） | 150 | 85.324 | 97.150 | **−12.2%** | −11.3% |
| MJPEG Baseline 1080p60（`10e1327e`） | 300 | 61.932 | 88.574 | **−30.1%** | −4.7% |
| VP8 v0 1080p60（`74024c8e`） | 600 | 105.393 | 116.122 | **−9.2%** | −7.4% |
| HEVC Main8 UHD60（`9156b193`） | 1797 | 51.415 | 54.570 | **−5.8%** | −4.3% |

- 全部 rc=0；OMX 侧 `chain` 计数与帧数一致且 `Got EOS`；VE0 中断与帧数成比例（AVC 150／MJPEG 300／VP8 1200／HEVC 1797）。
- **三个 codec 的差距仍成立**（−5.8%～−12.2%，与文档 −4.3%～−11.3% 同量级）；**MJPEG 在本 boot 上例外**（−30.1%）。
- **MJPEG 归因（已排除本会话改动）**：同一 boot、同一命令下，**旧已验证驱动 `76a73733f94056c4` 与当前树等价**——
  MJPEG 中位 62.893 vs 61.792 fps、AVC 85.616 vs 85.714 fps（交错 3／2 轮）⇒ 差距来自当前 boot/内核与文档基线
  （boot `0cf6b325…`）的差异，**不是候选 B 或 `hold_input` 改动**。

**B) 逐帧分账（`perf`，零源码改动；`task-clock` 999 Hz）**

| 项 | MJPEG 300 帧 | AVC 150 帧 |
| --- | ---: | ---: |
| 墙钟 | 5036 ms（**16.787 ms/帧**） | 1847 ms（**12.313 ms/帧**） |
| CPU（task-clock） | 2710 ms（9.03 ms/帧，0.554 CPU） | 875 ms（5.83 ms/帧，0.496 CPU） |
| **阻塞（墙钟−CPU）** | **2326 ms（7.75 ms/帧，46%）** | **972 ms（6.48 ms/帧，53%）** |
| DSO 占比 | libavcodec 39.4%／kernel 22.2%／**我方驱动 16.3%**／libc 10.4% | kernel 54.3%／ld 15.5%／libavcodec 8.1%／libc 7.1%／**我方驱动 3.3%** |
| 关键内核符号 | `__pi_dcache_inval_poc_nosync` 3.97% | `__pi_dcache_inval_poc_nosync` 11.05%、`__pi_dcache_clean_poc_nosync` 5.17%、`try_to_wake_up` 4.47%、`sunxi_iommu_unmap` 3.17%、`remap_pfn_range_internal` 2.23% |

- 阻塞部分即 **VE 等待＋休眠**（合同要求 `vaEndPicture` 同步到当前 AU 的真实完成）——结构性、不可压缩。
- AVC 的 CPU 中 **cache 维护（inval＋clean ≈16.2%，≈0.95 ms/帧）＋ `sunxi_iommu_unmap`（3.2%）** 是每帧映射操作的主要成本，
  与文档既有「map 1.00 ms／每帧映射操作 1.864 ms」一致。
- 我方驱动自身 CPU 占比仅 **3.3%（AVC）／16.3%（MJPEG）**。

**C) 「解码期间释放全局 LOCK」评估结论：不推进**
- 依据：① 我方驱动自身 CPU 占比很小（AVC 3.3%）；② 阻塞时间是合同边界（VE 等待）；③ 文档已实测**锁争用不在关键路径上**
  （`create_buffer` 争用 2.7–3.6 ms 但墙钟完全相同 14.29 vs 14.27 ms）——解除争用不改变墙钟。
- 释放 LOCK 只能让**其它线程**的工作与 VE 等待重叠；文档吞吐口径（单线程 FFmpeg）下没有可重叠的关键路径工作，
  而实现需要在 derive／map／unmap／destroy／sync 全部入口新增「解码在飞」的表面所有权保护（编码侧 `encoder_in_flight` 的解码版），
  风险与收益不成比例 ⇒ **按既定原则记录为不推进**。
- 若将来要评估，须换成**多线程／多实例客户端**口径，并同时保持 `vaEndPicture` 同步合同。

**纪律**：本轮无源码改动；板测全程在 `flock -x /tmp/opencode/remote-192.168.2.163` ＋板端 `~/.cedar-hil.lock` 内，
结束于 `BOARD_LOCK_FREE_END`、`refcnt=0`；暂存已清理。

##### 能力缺口固化清单（已确认不可在标准 VA-API 内闭合，停止重复核查）（2026-12-08）

| 缺口 | 定论依据 | 处置 |
| --- | --- | --- |
| **HEVC Main 编码** | `validate_hevc`（`src/va_encode.rs`）对 6 项 SDK 无旋钮差异（`seq_opts`／`amp`／`sao`／`td`／`lf_slices`／`pic_opts`）与 `pic_qp != 26` 一并返回 `ATTR_NOT_SUPPORTED`；唯一有候选旋钮的 `pic_qp` 按 2026-12-08 用户指示不推进 | 维持 opt-in、不上报；**不再核查** |
| **`vaPutSurface` / subpicture / display attrs / image palette** | GstVA 解码已在 `GST_VA_ALL_DRIVERS=1` 下打通，但驱动仍无 `vaPutSurface` 所需 window-system surface；验收规则排除 ffplay／上屏／独立 DRM 消费 | 维持 UNIMPLEMENTED；**不再核查** |
| **H.264 High10** | 本 SDK 在本板上对 High10 的解码输出本身无效（OMX 路径取样 0/3,540 与软件 `>>2` 不符），split‑10／高 8 位布局不可推进 | 不开放 VLD；**不再核查** |
| **MPEG‑2 Main** | `VAPictureParameterBufferMPEG2` 无 `temporal_reference`、FFmpeg 只传 slice、含 B 帧时锚点显示位置不可知 | 已定论负结果；**不再核查** |
| ~~VP9 P0／MPEG‑2 Simple 的 `vaDeriveImage` 只读读回~~ | 2026-12-09 已加入只读派生准入 | **已关闭**；离线门禁通过，板端 derive／map 像素验收待运行 |

##### MJPEG VA 落后 OMX −30.1% 的跨 boot 归因状态（2026-12-08，boot `49391fab…`）

- **已排除本会话改动**：同 boot 同命令下，旧已验证驱动 `76a73733f94056c4` 与当前树等价（MJPEG 中位 62.893 vs 61.792 fps）。
- **已排除客户端线程假设**：MJPEG 默认线程 vs `-threads 1` 交错 3 轮为 61.767/61.665、61.640/61.513、61.551/63.291 fps（无差异）。
- **环境差异事实（当前 boot vs 文档基线 boot `0cf6b325…`）**：
  内核 `6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511`（文档为 `6.6.98-21+gpudf3-aw2511`）；cmdline 含
  `coherent_pool=2M cgroup_enable=cpuset cgroup_memory=1 cgroup_enable=memory swapaccount=1 kasan=off`；
  governor `schedutil`、policy0/policy6 均 1,404,000 kHz；`CmaTotal` 65,536 kB／`CmaFree` ≈54 MB；
  `/etc/cedarc.conf` 的 `vdecoder_save_*` 全 0。
- **未做受控跨 boot 对照**：需要重启到文档基线内核，属**未授权操作**（规范：除明确授权外不重启）。
  因此当前只能给出「环境差异 + 已排除项」，不能给出因果结论。

##### 每帧 cache 维护／IOMMU 成本的调用方归属（AVC，`perf -g`，零源码改动）

900 个 `task-clock` 样本中，目标叶子为 `__pi_dcache_inval_poc_nosync` 78、`__pi_dcache_clean_poc_nosync` 49、`sunxi_iommu_unmap` 36（共 163）。用户态 DSO 链：

| 叶子 | 样本 | 用户态调用链 |
| --- | ---: | --- |
| `__pi_dcache_inval_poc_nosync` | 42 | `libc.so.6 ← libMemAdapter.so ← libvdecoder.so ← cedarc_rs_drv_video.so` |
| `__pi_dcache_clean_poc_nosync` | 1 | `drm_shmem_helper ← libc ← libMemAdapter ← libsbm ← libvdecoder ← cedarc_rs_drv_video.so` |
| `__pi_dcache_clean_poc_nosync` | 1 | `libc ← libMemAdapter ← libawh264 ← libvideoengine ← libvdecoder ← cedarc_rs_drv_video.so` |
| `sunxi_iommu_unmap` | 3 | `libc ← libMemAdapter ← libfbm ← libawh264 ← libvideoengine ← libvdecoder` |
| `sunxi_iommu_unmap` | 1 | `libc ← libMemAdapter ← libawh264 ← libvideoengine ← libvdecoder ← cedarc_rs_drv_video.so` |
| `sunxi_iommu_unmap` | **2** | `libc ← cedarc_rs_drv_video.so ← libavcodec ← libc ← ffmpeg`（**我方驱动直接发起**） |
| 其余（inval 36／clean 47／iommu 30） | 113 | 用户栈在 `libc.so.6` 处截断，**无法归属** |

`dma_buf_ioctl` 样本的完整栈为 `cedarc_rs_drv_video.so → libvdecoder.so（SubmitVideoStreamData → FlushSbmData → CdcMemFlushCache）→ libMemAdapter.so（ion_alloc_flush_cache）→ ioctl`
⇒ **每帧的 DMA-BUF cache flush 由厂商 SDK 发起**；可归属的样本中我方驱动直接发起的仅 **2/163**。
- **结论**：该成本由 SDK 的每帧 `CdcMemFlushCache`／IOVA get-free 产生，可减少 SDK 映射次数的杠杆是
  **映射/IOVA 复用**。HEVC Main10 I/P、VP8 和精确 VP9 P0 UHD 已按各自双归还证据启用；
  H.264／MPEG‑2／MPEG‑4 的未验场景仍保留旧审计边界，不外推。

**纪律**：本轮无源码改动；板测全程在 `flock -x /tmp/opencode/remote-192.168.2.163` ＋板端 `~/.cedar-hil.lock` 内，
结束于 `BOARD_LOCK_FREE_END`、`refcnt=0`；暂存已清理。

##### 离线回归阻塞修复（2026-12-08）：`rust-check-submit` 串行化 ＋ `HOST_VA_CFLAGS` 回退 ＋ `rust-check-codecs` 的 ffmpeg 预检

> 本节取代此前「需 `--test-threads=1`／需 `HOST_VA_CFLAGS=-I/usr/include`」的临时口径——两项已在 `mk/check-codecs.mk` 内固定。

**A) `rust-check-submit` 固定 `--test-threads=1`**
- 原因：驱动测试共享同一把全局 VA 锁以及 upload/encoder 空闲等待者，并行 libtest worker 会死锁或超时
  （基线即 `make rust-check-submit` 超时：1 个 FAILED ＋ 1 个测试挂起 >60 s）。
- 改动：配方末尾加 `--test-threads=1` 并加注释说明原因。
- 证据：`make rust-check-submit`（**无任何覆盖**）**rc=0**，`test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 31 filtered out`。

**B) `HOST_VA_CFLAGS` 可复现回退**
- 原因：容器未装 `libva-dev`（无 `libva.pc`），`pkg-config --cflags libva` 失败且每次 make 都向 stderr 报错。
- 改动：`pkg-config` 调用加 `2>/dev/null`；当结果为空**且**调用方未显式提供（`$(origin HOST_VA_CFLAGS)` 不是
  command/environment/command line）时回退为 `$(if $(wildcard /usr/include/va/va.h),-I/usr/include,)`；
  显式传入 `HOST_VA_CFLAGS`／`VA_CFLAGS` 的既有语义不变。
- 证据：`make rust-check-encode`（**无任何覆盖**）**rc=0**，编译行含 `-I/usr/include`，
  `Package 'libva', required by ...` 噪声 **0 次**；四组用例 PASS（`VA encode parameter/packet tests passed`、
  `owned UHD IOVA cache: PASS`、`owned non-UHD IOVA cache: PASS`、`owned prepared submit holds once: PASS`、
  `cedar encoder software contract: PASS`）。

**C) 第三项既有阻塞：`rust-check-codecs` 需要宿主 `ffmpeg`（未声明依赖）**
- 现状：容器内无 `ffmpeg`；`debian/control` 的 Build-Depends **未声明** ffmpeg；此前表现为 Python `FileNotFoundError: 'ffmpeg'`。
- 改动：新增 `host-ffmpeg-check` 预检并作为 `rust-check-codecs` 的首个依赖，缺失时给出可执行提示
  （needs host ffmpeg … not declared in debian/control Build-Depends; add it there and re-run make devcontainer_setup
  (an unmet Build-Depends also stops make deb)）。
- **未单方面把 ffmpeg 加进 Build-Depends**：`make deb` 走 `debuild`（会校验 Build-Depends），在当前容器中会直接失败、
  破坏已验证的打包路径；是否声明并重新 provisioning 容器**留给用户决定**。
- 证据：`make rust-check-codecs` rc=2 且输出上述提示（不再有 Python traceback）。

**D) 产物未受影响**：`make deb` rc=0，**驱动 SHA `258550a31e7c4b31` ✅ MATCH**（与已验证值一致）；
`git diff --check` 干净；工作区 53 个文件（`mk/check-codecs.mk` 本就在既有未提交改动集中）。

**E) 仍需注意**：若 `build/rust-check/va-abi.rs.d` 由**主机**（Nix clang）生成，会含主机绝对路径，
在容器内 make 会报 `No rule to make target …`；删除 `build/rust-check` 后在容器内重建即可（干净克隆不受影响）。

##### 离线回归第三项阻塞已闭合：`ffmpeg:amd64` 声明 ＋ 容器 provisioning（2026-12-08，用户批准）

> 取代上一节 C)「`rust-check-codecs` 需要宿主 ffmpeg、未声明、留给用户决定」的临时状态。

**改动（`debian/control`）**：Build-Depends 增加 `ffmpeg:amd64`，并在字段外注释说明原因。
- 不能用无限定名：`apt-get build-dep --host-architecture=arm64` 会装 **arm64** 变体（与容器内 `libva-dev:arm64` 同理），
  而宿主 codec 回归需要能在 amd64 容器里运行的二进制。
- 不能用 `ffmpeg:native`：**实测两种解析不一致**——`apt-get build-dep --host-architecture=arm64` 把 `:native` 解析为
  构建架构（amd64，已装成功），而 `dpkg-checkbuilddeps -aarm64`（`make deb` 走 `debuild` 时调用）把它解析为宿主架构
  （arm64），报 `unmet build dependencies: ffmpeg:native` 并使 `make deb` 失败。
  显式 `ffmpeg:amd64` 是唯一对两者都无歧义的写法（`dpkg-checkbuilddeps -aarm64 debian/control` rc=0）。
- Debian control **字段续行内不允许注释**（首次尝试把注释写在 `Build-Depends` 内导致 `Problem parsing dependency:
  Build-Depends`），注释必须放在字段之外。

**验证**
- `make devcontainer_setup`（`sudo dpkg --add-architecture arm64` ＋ `apt-get update` ＋ `apt-get build-dep -y
  --no-install-recommends --host-architecture=arm64 .`）**rc=0**；容器内 `ffmpeg 7:7.1.6-0+deb13u1 amd64`
  （`file` 确认 x86-64 ELF）；再次执行 provisioning 为 `0 upgraded, 0 newly installed`，ffmpeg 架构仍为 amd64。
- `make rust-check-codecs`（**无覆盖**）**rc=0**（h264／hevc／mpeg-jpeg／mpeg4／vpx／h263 六通道，含 VPx 表面检查与
  H.263 逐帧显示序比对）。
- **`make rust-check` 聚合（submit ＋ encode ＋ codecs，无任何覆盖）rc=0**：submit `23 passed; 0 failed`；
  encode 四组 PASS（VA encode parameter/packet、owned UHD IOVA cache、owned non-UHD IOVA cache、
  owned prepared submit holds once、cedar encoder software contract）。
- `make deb` **rc=0**，**驱动 SHA `258550a31e7c4b31` ✅ MATCH**（与已验证值一致）——`debian/control` 变更未影响产物。
- `git diff --check` 干净；工作区 **54 个文件**未提交未推送（新增 `debian/control` 改动；`mk/check-codecs.mk` 本就在既有改动集中）。

**保留项**：`mk/check-codecs.mk` 的 `host-ffmpeg-check` 预检仍在（其他未 provisioning 的环境会得到可执行提示而非
Python traceback）；`HOST_VA_CFLAGS` 回退与 `rust-check-submit --test-threads=1` 仍在。

##### MJPEG 解码固定休眠的量化：现有 `LIBVA_CEDARC_DEC_FINE_POLL` 门控 A/B（2026-12-08，boot `49391fab…`；**零源码改动**）

**背景**：上一轮实测 VA MJPEG 每帧墙钟 16.4 ms 中**阻塞 7.5 ms**（OMX 仅 4.0 ms）；流路径等待循环为
`FAST_EMPTY_POLLS=80 × 25 µs`（2 ms）→ `fine_poll()` 门控 `FINE_EMPTY_POLLS=60 × 200 µs`（12 ms）→ 否则 `sleep_ms(2)`，
其注释明写「硬件时间超过 2 ms 的 codec（MJPEG、VP8）否则每 AU 最多付一个 2 ms 步长」。
本次用既有 env 门控做 A/B（文档吞吐口径 `-hwaccel vaapi -hwaccel_device /dev/dri/renderD128
-hwaccel_output_format vaapi -c:v wrapped_avframe -f null`，驱动 `258550a31e7c4b31`）。

| 样片 | 默认 ms（fps） | `FINE_POLL=1` ms（fps） | 结论 |
| --- | --- | --- | --- |
| MJPEG 300 帧（交错 4 轮） | 4339(69.140) / 4896(61.275) / 4876(61.526) / 4375(68.571) | 4884(61.425) / 4824(62.189) / 4879(61.488) / 4895(61.287) | **无收益**（默认中位 4625.5 ms≈64.9 fps；fine 中位 4881.5 ms≈61.5 fps） |
| VP8 600 帧（交错 3 轮） | 5728(104.749) / 5713(105.024) / 5692(105.411) | 5779(103.824) / 5773(103.932) / 5613(106.895) | 无差异 |
| AVC 150 帧（交错 2 轮，对照） | 1734(86.505) / 1766(84.938) | 1728(86.806) / 1736(86.406) | 无差异 |

- **像素一致性**：MJPEG `hwdownload,format=nv12 -f framehash` 默认 vs `FINE_POLL=1` **300/300 帧哈希完全一致**
  （hashmd5 均为 `f2eee09f234c`）⇒ 该门控只改等待节奏，不改输出。
- **结论**：**固定休眠/等待节奏不是 MJPEG 阻塞时间（7.5 ms/帧）的可减省来源**——更细的 200 µs 节奏反而没有达到默认路径
  偶尔出现的 4.34 s（69 fps）档位。既有 AVC 侧结论（空轮询 250 µs×8 已收敛、再细化无收益）在此得到跨 codec 印证。
  ⇒ 该门控**维持默认关闭、不推进**；按既定原则记录为无可验证收益。
- **附带观察**：MJPEG 默认路径在本 boot 上呈**双峰**（4.34 s / 4.88 s 两档），说明其吞吐受时序对齐影响，
  这解释了此前不同批次 MJPEG VA 吞吐（61.9～69.1 fps）的波动；跨批次比较 MJPEG 吞吐须多轮并报中位/最慢。

**纪律**：本轮**无源码改动**（仅使用既有 env 门控）；板测全程在 `flock -x /tmp/opencode/remote-192.168.2.163` ＋板端
`~/.cedar-hil.lock` 内，结束于 `BOARD_LOCK_FREE_END`、`refcnt=0`；暂存已清理。

##### MJPEG 默认路径「双峰」的复现性核查：不可复现，停止该方向（2026-12-08，boot `49391fab…`；零源码改动）

**背景**：上一轮 `FINE_POLL` A/B 中，默认路径出现两次 4.34 s（69 fps）快档与两次 4.88 s（61.5 fps）慢档。

**本轮采样**（同一 boot、同一驱动 `258550a31e7c4b31`、文档吞吐口径 `-hwaccel vaapi -hwaccel_device /dev/dri/renderD128
-hwaccel_output_format vaapi -c:v wrapped_avframe -f null`）

| 批次 | 轮次 | 墙钟 ms（fps） | 快档次数 |
| --- | ---: | --- | ---: |
| A) 间隔 3 s | 12 | 4808(62.396) / 4882(61.450) / 4845(61.920) / 4851(61.843) / 4907(61.137) / 4917(61.013) / 4872(61.576) / 4771(62.880) / 4883(61.438) / 4834(62.060) / 4867(61.640) / 4872(61.576) | **0** |
| B) 带 `perf stat` | 6 | wall 4929–5023、cpu 2661–2749、**blocked 2260–2311**（稳定） | **0** |
| C) 无间隔连续 | 8 | 4862(61.703) / 4821(62.228) / 4849(61.868) / 4835(62.048) / 4771(62.880) / 4890(61.350) / 4859(61.741) / 4877(61.513) | **0** |
| D) 无间隔交错（默认/FINE） | 4 对 | def 4885/4854/4885/4849；fine 4892/4867/4863/4849 | **0** |

**关联因素全部排除**：`CmaFree` 恒 54,144 kB（无变化）；VE0 中断恒 300（1/帧）；CPU 频率 416 kHz–1.404 GHz 与墙钟无相关；
loadavg 0.94–1.41 无相关；`LIBVA_CEDARC_DEC_FINE_POLL` 门控无影响。

**结论**：快档在本轮 **24 轮纯运行 ＋ 8 轮 FINE 运行中一次未复现**，属偶发/时序对齐，**不是可修的驱动侧时序问题**
⇒ **停止该方向**。MJPEG VA 在本 boot 的可用口径为 **61.0–62.9 fps（中位约 61.8）**，与 OMX 的 −30.1% 差距维持不变；
**不得**用那两次 69 fps 观测作基线。

**纪律**：本轮无源码改动（未重建，驱动 SHA 仍为 `258550a31e7c4b31`）；板测全程在 `flock -x /tmp/opencode/remote-192.168.2.163`
＋点分锁＋板端 `~/.cedar-hil.lock` 内，结束于 `BOARD_LOCK_FREE_END`、`refcnt=0`；暂存已清理。

##### MJPEG −30.1% 剩余未归因部分的逐项对照 ＋ 驱动侧热点验证（2026-12-08，boot `49391fab…`；尝试已撤回）

**A) 两臂 `perf` DSO/符号分账对照**（同一 boot、同一 MJPEG 样片、文档吞吐口径）

| 项 | VA（未修改 ffmpeg ＋ 我方驱动） | OMX（GstOMX） |
| --- | --- | --- |
| 每帧 墙钟 / CPU / 阻塞 | 16.4 / 8.8 / **7.5** ms | 11.4 / 7.3 / **4.0** ms |
| DSO 占比 | libavcodec 39.8%、kernel 22.7%、**我方驱动 15.4%**、libc 9.8%、ld 5.7% | kernel 40.0%、ld 15.8%、libgstcodecparsers 11.7% |
| 顶层符号 | libavcodec 未命名地址簇（0x5dbc–0x5dbd，合计 ≈32%）、`__pi_dcache_inval_poc_nosync` 3.6% | **`__pi_dcache_inval_poc_nosync` 23.1%**、`gst_jpeg_parse` 11.7% |

- OMX 侧 cache 维护占比**远高于** VA（23.1% vs 3.6%）⇒ **SDK cache 维护不是 VA 落后的原因**。
- VA 侧客户端（libavcodec ≈3.5 ms/帧）约为 OMX 侧解析器（`gst_jpeg_parse` ≈0.85 ms/帧）的 4 倍 ⇒ **跨客户端口径差异**
  （按 AGENTS「客户端／sink／计时边界不同不直接算倍速」）。
- 阻塞时间差（7.5 vs 4.0 ms/帧）是最大单项，属 VE 等待（`vaEndPicture` 同步到当前 AU 真实完成的合同边界）。

**B) 我方驱动热点定位与优化尝试（已撤回）**
- `perf` 叶子样本 418/2709（15.4%）集中在我方驱动 **0x2dd4c–0x2dd60**；反汇编确认为 `src/jpeg.rs::scan_size()` 的
  **逐字节扫描 `0xFF` 标记 ＋ RST0–RST7/EOI 校验**循环（每帧 ≈122 KB 熵数据）。
- 尝试：外层逐字节循环换成 8 字节字宽的 has-zero 搜索（`find_ff`），**校验语义逐条保持**；`make rust-check` rc=0；
  板测像素 **MJPEG／AVC／VP9‑P0 旧新逐帧哈希全部一致**。
- 结果：热点确实移走（旧 0xdd4c–0x2dd60 约 406 样本 → 新分散于 0xde54–0xdef4 等），但
  **我方驱动叶子占比仅 16.1%→14.1%、CPU 仅 2708→2632 ms（−2.8%）、配对 4 轮墙钟中位 4839.5→4826.5 ms（−0.3%，噪声内）**；
  MJPEG VA vs OMX 重算仍为 **−29.8%**（原 −30.1%）。
- ⇒ **该扫描不是墙钟瓶颈**；按纪律**已撤回**：`src/jpeg.rs` 还原、重建后**驱动 SHA `258550a31e7c4b31` ✅ MATCH**、
  `make rust-check` rc=0、工作区回到 54 项。

**C) 结论：MJPEG 的 −30.1% 无可修的驱动侧成分 —— 解码性能方向就此结束**
- 差距构成：阻塞（VE 等待，合同边界）7.5 vs 4.0 ms/帧 ＋ 客户端 CPU（libavcodec vs GstOMX 跨客户端口径）＋ SDK cache 维护（OMX 侧更高）。
- 我方驱动 CPU 占比小（AVC 3.3%、MJPEG 14–16%），且针对其最大热点（标记扫描）的定向优化**不改变墙钟**。
- 已排除／不推进：等待节奏（`FINE_POLL` 无收益）、解码期间释放全局 LOCK（争用不在关键路径）、每帧 cache 维护
  （SDK 发起，我方 2/163 样本）、MJPEG 双峰（24＋8 轮未复现）、标记扫描优化（CPU −2.8% 但墙钟不变）。
- 后续若要推进，需换口径（多线程／多实例客户端）或厂商 SDK 侧改动。

**纪律**：本轮源码改动**已撤回并重建校验**；板测全程在 `flock -x /tmp/opencode/remote-192.168.2.163` ＋板端 `~/.cedar-hil.lock` 内，
结束于 `BOARD_LOCK_FREE_END`、`refcnt=0`；暂存已清理。

##### 编码侧对照复核（当前树驱动 `258550a31e7c4b31`，本会话编码改动之后）（2026-12-08，boot `49391fab…`）

**A) 1080p AVC High vs Tina OMX 编码器 `omxh264videoenc`（3 轮交错，同源 60 帧 1920×1080 NV12、8 Mbps、GOP30、无 B、30 fps）**

| 臂 | 轮次 fps | 中位／最慢 | 帧 | 字节 | 净荷均值／1s 峰值 Mbps | PSNR avg／min | profile/level |
| --- | --- | --- | ---: | ---: | --- | --- | --- |
| VA `h264_vaapi`＋我方驱动 | 65.502 / 64.378 / 66.007 | **65.502／64.378**（0 离群） | **60/60** | **1,998,892**（三轮同） | 7.995568／8.979376 | **47.753299／44.955416** | High/**42** |
| OMX `omxh264videoenc` | 1.790（离群）/ 71.429 / 79.886 | 71.429／1.790（1 离群） | 56／57／56 | 1,878,309–1,907,858 | 7.513–7.631／9.153416 | 37.654–39.008／25.840–25.876 | High/**51** |

- VA 侧**输出与文档逐项一致**（字节、净荷、PSNR、level、帧型 I×2+P×58、严格软解 rc=0、三轮完全确定）；
  **吞吐中位 65.502 fps，文档为 61.038（+7.3%）**，与本会话编码侧改动（候选 B、重复 `hold_input` 省除）一致。
- OMX 侧行为与文档一致：丢 3–4 帧、level 51、PSNR 低且逐轮不稳、1 个离群。⇒ 文档结论（同 8 Mbps 下我方质量更高、
  更贴近目标码率、确定且不丢帧；OMX 吞吐因帧数/码流/level 不同不可直接算倍速）**继续成立**。

**B) 1080p AVC High vs 原厂 `vencoderdemo`（3 轮交错，同源同参数）**

| 臂 | 轮次 fps | 中位／最慢 | 帧 | 字节 | 净荷均值／1s 峰值 | PSNR（色彩安全）avg／min |
| --- | --- | --- | ---: | ---: | --- | --- |
| VA | 65.646 / 64.586 / 66.741 | **65.646／64.586** | 60/60 | 1,998,892 | 7.995568／8.979376 | **47.753299／44.955416** |
| demo | 73.983 / 73.710 / 68.886 | 73.710／68.886 | 60/60 | 1,999,226 | 7.996904／8.906928 | 47.666376／44.833708 |

- 两侧均 60/60、High/42、I×2+P×58、逐轮确定、严格软解 rc=0；**VA 输出与文档逐字节一致**。
- VA 吞吐中位 **65.646 fps，文档 59.524（+10.3%）**；VA 相对 demo 的差距由文档的 **13.0% 收窄到 10.9%**。

**C) UHD AVC High 3840×2160 L5.1（文档配方：紧密 NV12 输入、`-init_hw_device/-filter_hw_device`、`-b:v 8M -maxrate 8M -bufsize 8M`）**

| 臂 | 轮次 fps | 中位 | 帧 | 字节 | md5 | 净荷均值 Mbps | stream |
| --- | --- | ---: | ---: | ---: | --- | ---: | --- |
| VA | 27.868 / 27.574 / 27.360 | **27.574** | **60/60** | 1,996,527 | `e69ee5394ab9`（三轮同） | 7.986108 | h264/High/3840×2160/**51** |
| demo | 20.562 / 20.884 / 20.311 | 20.562 | 60/60 | 1,996,569 | `d62eed5781ce`（三轮同） | 7.986276 | h264/High/3840×2160/51 |
| OMX（1 次尝试） | 18.072 | 18.072 | **56/60（丢 4）** | 1,863,509 | `56526b2d4d3e` | 7.454036 | h264/High/3840×2160/51 |

- 三者严格软解均 rc=0、0 错误行；VE2 中断均为 60/轮。
- **UHD 下我方 VA 反而最快**（27.574 fps 对 demo 20.562、OMX 18.072），且 60/60 不丢帧；文档 VA 基线为 23.344／23.141 fps
  （`0.1.0-16` 默认包），本轮 **+18%**。OMX 在 UHD 同样丢帧（56/60）。
- 说明：VA 与 demo 的 UHD 输出**总字节差 42 B**（1,996,527 vs 1,996,569）、md5 不同；文档历史结论是「VCL 与同图案原生 CedarC 的
  60 个包、逐帧软解 SHA 一致」——那是**逐包/逐帧**口径，本轮**未复验**该逐包等价性（仅核了总字节/md5/严格软解/帧数）。

**D) 结论**：本会话编码侧改动（候选 B ＋ 重复 `hold_input` 省除）**未改变任何编码对照的输出结论**（1080p 逐字节一致、
UHD md5 与本会话早前 h1 一致），并把 VA 编码吞吐提高到文档基线之上（1080p +7.3%～+10.3%，UHD +18%）。

**纪律**：本轮无源码改动；板测全程在 `flock -x /tmp/opencode/remote-192.168.2.163` ＋板端 `~/.cedar-hil.lock` 内，
结束于 `BOARD_LOCK_FREE_END`、`refcnt=0`；暂存已清理。

##### UHD 编码逐包/逐帧等价性复验（当前树驱动 `258550a31e7c4b31`）：**成立**（2026-12-08，boot `49391fab…`）

**方法**：用历史回包内的生成器 `.qa/avc-high-stock-uhd.bh6JhIl3/hil/fixture.py`（SHA `350c8f1603a271c8`）的 `make_input()`
在板端 `/dev/shm` 复现历史输入，并按文档配方（3840×2160p30、High L5.1、CBR 8 Mbps、GOP30、无 B、单片、`-async_depth 1`）编码。

| 项 | 结果 |
| --- | --- |
| 输入 SHA-256 | `a905e42fe9110f1664d50a74e6477e81ab6d6c3e5fcc4cfea8166e3256ae5ab6` **MATCH**（746,496,000 B／60 帧／3840×2160 NV12） |
| 整段 Annex B SHA-256（3 轮） | `593744fb73cf9a69871717e23737cadf4795ad401634973e9040dac43ec96e7b` **3/3 轮 MATCH**（与历史码流逐字节一致） |
| 净荷平均 | **11.517528 Mbps**（与文档一致；字节 2,879,382） |
| 帧数／严格软解 | 60/60，`rc=0`、0 错误行；`h264 / High / 3840×2160 / level 51` |
| 吞吐（3 轮） | 27.473／27.149／27.223 fps（中位 **27.223**；文档 `0.1.0-16` 默认包 23.344／23.141，**+16.6%**） |
| VE2 中断 | 60/轮 |

**结论**：当前树产出的 UHD 码流与历史码流**逐字节相同**，而历史码流已核过「VCL 与同图案原生 CedarC 的 60 个包、逐帧软解 SHA 一致」
⇒ 该逐包/逐帧等价性**在当前树上传递成立**。

**更正上一节 C) 的说明**：上一节报告的「VA 与 `vencoderdemo` 的 UHD 输出 0/60 VCL md5、0/60 软解 SHA 一致」是在
**不同输入**（1080p 放大得到的 UHD，净荷 7.986108 Mbps）与**不同参照**（`vencoderdemo`，而非历史同图案原生 CedarC）上测得的，
**不构成对文档结论的反驳**——独立码控在不同输入上本就产生不同码流（1080p 对照同样字节不同）。
⇒ 文档结论应按「绑定 `a905e42f…` 输入 ＋ 整段 SHA `593744fb…`」理解；**不得**把该逐包等价性外推到其它输入。

**纪律**：本轮无源码改动；板测全程在 `flock -x /tmp/opencode/remote-192.168.2.163` ＋板端 `~/.cedar-hil.lock` 内，
结束于 `BOARD_LOCK_FREE_END`、`refcnt=0`；暂存与 `/dev/shm` 输入已清理。

##### OMX 对照矩阵补齐：MPEG‑4（压力／576p25）、VP9 P2、H.263 CIF、MPEG‑2 Main（当前树 `258550a31e7c4b31`，boot `49391fab…`）（2026-12-08）

**口径**：VA＝板上未修改 `/usr/bin/ffmpeg`，`-hwaccel vaapi -hwaccel_device /dev/dri/renderD128 -hwaccel_output_format vaapi … -c:v wrapped_avframe -f null`
（无读回、无 trace、不限速，进程启动到退出计）；OMX＝`tests/omx-manifests/a733-full.json` 管线＋`fakesink sync=false enable-last-sample=false`，
进程私有 `GST_OMX_CONFIG_DIR`／`GST_REGISTRY_1_0`。3 轮交错（奇数轮 VA→OMX，偶数轮 OMX→VA）。
样片 SHA 与 manifest 核对：`mpeg4-stress` `8ff456aa…` **MATCH**、`vp9-p2` `62fe454e…` **MATCH**；MPEG‑2 用 1080p30 **control** 行
（`275eae1b…`，180 帧），**不是** manifest 的 300 帧 `mpeg2-stress` 压力片（`662c2575…`），两者不混用。

| 行（样片 SHA） | 帧 | VA 中位／最慢 fps | OMX 中位／最慢 fps | VA vs OMX | 文档值（旧 boot） |
| --- | ---: | ---: | ---: | ---: | --- |
| MPEG‑4 Simple 压力流 1080p60（`8ff456aa`） | 300 | **80.343／79.323** | **107.991／106.195** | **−25.6%** | VA 108.448／OMX 114.125（−5.0%） |
| 同上（合本会话上一批 3 轮，共 6 轮） | 300 | 80.267／78.431 | 107.489／77.200（1 离群） | **−25.3%** | 同上 |
| MPEG‑4 Simple 576p25（`2e86d029`） | 150 | **238.095／232.919** | **283.554／280.374** | **−16.0%** | VA 329.192／OMX 255.835（**VA +28.7%**） |
| VP9 P2 UHD60（`62fe454e`） | 120 | 57.389／57.252 | 43.088／42.614 | **不可直接比较** | GstVA `vavp9dec` 60.975 vs OMX 全尺寸 AFBC 60.959 |
| H.263 Baseline CIF（`4baebff0`） | 180 | **VA 硬件路径未建立**（`ve0=0`） | 462.725（单次） | — | OMX 348.980；VA `vaapih263dec` caps 协商失败 |
| MPEG‑2 Main 1080p30 control（`275eae1b`） | 180 | **VA 硬件路径未建立**（`ve0=0`） | 60.831（单次） | — | OMX 72.820；VA 未注册 |

**OMX 协商输出 caps（本轮实测）**：MPEG‑4 压力 `1920×1088 YV12`、MPEG‑4 576p25 `736×576 YV12`、MPEG‑2 `1920×1088 YV12`、
H.263 CIF `352×288 YV12`、**VP9 P2 `1920×1088 YV12`（输入 3840×2160 ⇒ 被 4K 自动缩放，降规格）**。

**要点**
- **MPEG‑4 压力流**：两侧均 300/300（OMX `chain=300`＋`Got EOS`），VA 可见像素与参考 **300/300 逐帧一致**。
  相对旧 boot，OMX 仅 −5.4%～−5.8%，而 **VA −25.9%～−26.0%** ⇒ VA vs OMX 由文档 −5.0% 扩大到 **−25.6%**。
  这与本 boot 上 MJPEG 的 VA 侧大幅落后同型（−30.1% vs 文档 −4.7%），属**当前 boot/kernel 的 VA 侧整体现象**，非 MPEG‑4 特有。
- **MPEG‑4 576p25**：两侧 150/150，VA 像素 **150/150**。本 boot 上**关系反转**：文档 VA 快 OMX +28.7%，本轮 VA 慢 **−16.0%**
  （VA 329.192→238.095，OMX 255.835→283.554）。
- **VP9 P2**：VA 120/120、像素 **120/120**；OMX `chain=120`＋EOS。**但 OMX 臂协商为 1920×1088（降规格），VA 臂为 3840×2160 NV12 全尺寸**
  ⇒ 按验收规则**不得计为通过、也不得算倍速**，此处仅记录实测值。可比口径仍是文档的「OMX 全尺寸 AFBC 60.959 vs `vavp9dec` 60.975」。
- **H.263 CIF**：VA 报 `No support for codec h263 profile -99` → `Failed setup for format vaapi: hwaccel initialisation returned error.`，
  **`ve0=0`（无任何 VE0 中断）**⇒ 未走 VA/VE；ffmpeg 随后以软件路径结束（rc=0），该 711 fps **不代表 VA 吞吐**。维持文档「标准 VA-API 内不可实现」定论。
- **MPEG‑2 Main 1080p30**：默认报 `No support for codec mpeg2video profile 4`；置 `LIBVA_CEDARC_MPEG2=1`
  （`src/va_driver.rs:332`，需 `loaded(CC_CODEC_MPEG2)`）后该提示消失（profile 已上报），但 hwaccel 初始化仍失败、**`ve0=0`、0 帧**
  ⇒ opt-in 亦无法解码含 B 帧的 Main。维持文档负结果，**不再核查**。

**纪律**：本轮无源码改动；板测全程在 `flock -x /tmp/opencode/remote-192.168.2.163` ＋板端 `~/.cedar-hil.lock` 内，
结束于 `BOARD_LOCK_FREE_END`、`refcnt=0`、`CmaFree 54,528 kB`；板端暂存与 `/dev/shm` 私有目录已清理。
像素逐帧哈希由本会话上一批（同 boot、同驱动 SHA）生成，本轮以 `cmp` 复算一致；计时行因首轮 stdout 截断已重跑取数。

##### MPEG‑4 驱动侧成分的同 boot 三臂 A/B（**排除**）＋ H.263／MPEG‑2 OMX 补足 3 轮 ＋ VP9 P2 全尺寸可比口径（boot `49391fab…`）（2026-12-08）

**A) 三臂定义（同 boot、同一 ffmpeg 口径、顺序轮转 A→B→C / C→A→B / B→C→A）**

| 臂 | 包 | 驱动 SHA | 含义 |
| --- | --- | --- | --- |
| A | `budget2.deb`（`0.1.0-16~budget2`） | `76a73733f94056c4` | 本会话**之前**的已验证驱动 |
| B | `js2.deb`（`0.1.0-16~js2`） | `258550a31e7c4b31` | **当前树** |
| C | `hevcget1.deb`（`0.1.0-16~hevcget1`） | `30e70cb13d176f97` | 更早基线（文档多处引用的 baseline） |

| 行 | A 中位／最慢 | B 中位／最慢 | C 中位／最慢 | 合并 9 轮中位 | 单轮范围 | 臂间中位差 |
| --- | ---: | ---: | ---: | ---: | --- | ---: |
| MPEG‑4 压力 1080p60（300 帧） | 80.863／80.214 | 80.171／79.576 | 80.754／79.554 | **80.754** | 79.554–82.305（±1.7%） | **0.86%** |
| MPEG‑4 576p25（150 帧） | 240.385／236.593 | 234.009／231.125 | 236.593／222.883 | **236.593** | 222.883–248.756（±5.5%） | **2.69%** |

- 三臂全部 `rc=0`、`ve0=300`／`ve0=150`（帧数完整）。
- **像素等价性**：三臂各读回一次，逐帧哈希**完全相同**（压力流 300 帧 `7d0039a65239628f`；576p25 150 帧 `a1924cd51f148bc7`）
  ⇒ 吞吐差异不可能来自工作负载差异。
- **结论：MPEG‑4 两行的 VA 侧落后不含驱动侧成分。** 臂间中位差 0.86%／2.69%，均小于单轮噪声（±1.7%／±5.5%）；
  且更早基线 C 与当前树 B 表现一致。上一节记录的「本 boot VA 相对旧 boot −26%／−27.7%」因此**不是**本会话或此前任何已测驱动改动造成，
  与 MJPEG 的旧驱动 A/B 结论一致。**跨 boot 的受控归因仍需重启到文档基线内核（用户未授权），维持为未闭合项。**

**B) H.263 CIF 与 MPEG‑2 Main 的 OMX 臂补足 3 轮（VA 侧仍为负结果，见上一节）**

| 行 | 3 轮 fps | 中位／最慢 | 帧／EOS | 备注 |
| --- | --- | ---: | --- | --- |
| H.263 Baseline CIF（180 帧） | 115.090／501.393／456.853 | **456.853／115.090** | `chain=180`＋EOS ×3 | 首轮 1564 ms 明显离群；文档旧 boot 348.980 |
| MPEG‑2 Main 1080p30 control（180 帧） | 62.827／61.686／60.996 | **61.686／60.996** | `chain=180`＋EOS ×3 | 文档旧 boot 72.820；`ve0` 612／654／687（随轮次变化） |

**C) VP9 P2 UHD60：取得全尺寸可比口径（更正上一节「4K 自动缩放」的表述）**

- 侦察（只读）：`/etc/cedarc.conf` 的 **`enable_scaledown_while_4k = 0`（SDK 级 4K 缩放本就关闭）**；
  `gstomx.conf [omxvp9videodec]` 无缩放相关项；元素属性有 `scale`（0=原尺寸，默认 0）与 `afbc`。
- 属性探查（各 1 次）：

| 属性 | 协商输出 | 帧 |
| --- | --- | --- |
| `scale=0` | **1920×1088** YV12（无变化） | `chain=120` |
| `afbc=true` | **3840×2160**，`afbc=(int)1, 10bit=(int)1` | `chain=119` |
| `afbc=true scale=0` | 3840×2160，`afbc=1, 10bit=1` | `chain=119` |
| `afbc=true scale=0 disable-dma-feature=true` | 3840×2160（非 DMABuf） | `chain=119` |

  ⇒ 缩放来自 **OMX VP9 组件在非 AFBC 路径下的默认行为**，`scale` 属性无效；**`afbc=true` 可得全尺寸**（与文档「OMX 全尺寸 AFBC」行一致）。
  更正上一节措辞：不是 `/etc/cedarc.conf` 的 4K 自动缩放。

- 配对 3 轮（同为可见 3840×2160）：

| 臂 | 3 轮 fps（按实际输出帧计） | 中位／最慢 | 输出帧 | 表面格式 |
| --- | --- | ---: | ---: | --- |
| VA（当前树 B，`-nofind_stream_info -threads:v 1`） | 57.748／57.831／58.168 | **57.831／57.748** | **120/120** | 线性 NV12（高 8 位） |
| OMX `omxvp9videodec afbc=true` | 33.990／48.751／49.625 | **48.751／33.990** | **119/120** | AFBC 10-bit |

  **口径说明（不得当作同格式倍速结论）**：两侧可见尺寸同为 3840×2160，但 OMX 为 **AFBC 压缩 10-bit 表面**、VA 为**线性 NV12**；
  OMX 每轮少输出 1 帧（119/120），首轮 3501 ms 为离群。可比口径仍以文档「OMX 全尺寸 AFBC 60.959 vs `vavp9dec` 60.975（GstVA）」为准，
  本表是**原版 ffmpeg VA 臂**在该全尺寸口径下的新增数据点。

**纪律**：本轮无源码改动；全部板测在 `flock -x /tmp/opencode/remote-192.168.2.163` ＋板端 `~/.cedar-hil.lock` 内，
三批均结束于 `BOARD_LOCK_FREE_END`、`refcnt=0`（`CmaFree` 53,884–54,528 kB）；板端暂存与 `/dev/shm` 私有目录均已清理。

##### AVC／VP8／HEVC Main8 三行的同 boot 三臂 A/B（**排除驱动侧成分**）＋ 六行汇总（boot `49391fab…`）（2026-12-08）

**三臂**（同上一节）：A=`budget2` `76a73733f94056c4`（本会话前已验证）／B=`js2` `258550a31e7c4b31`（当前树）／C=`hevcget1` `30e70cb13d176f97`（更早基线）；
同一 ffmpeg 口径、顺序轮转（A→B→C／C→A→B／B→C→A）、各 3 轮。

| 行（样片 SHA） | 帧 | A 中位／最慢 | B 中位／最慢 | C 中位／最慢 | 合并 9 轮中位 | 单轮范围 | 臂间中位差 |
| --- | ---: | ---: | ---: | ---: | ---: | --- | ---: |
| AVC High 1080p60（`e0df96e1d0462793`） | 150 | 86.406／86.356 | 86.505／85.960 | 86.655／85.616 | **86.505** | 85.616–88.391 | **0.29%** |
| VP8 v0 1080p60（`74024c8e3a474844`） | 600 | 104.131／103.573 | 104.420／103.093 | 104.749／104.439 | **104.420** | 103.093–104.822 | **0.59%** |
| HEVC Main8 UHD60（`9156b1936fef2aad`） | 1797 | 51.012／50.683 | 50.980／50.922 | 50.881／50.826 | **50.958** | 50.683–51.217 | **0.26%** |

- 全部 `rc=0`；`ve0` 与文档比例一致（AVC 150／VP8 1200／HEVC 1797）。
- **样片核对**：AVC `e0df96e1d0462793`、VP8 `74024c8e3a474844`（与 manifest／文档行一致）；
  HEVC Main8 为**板端本地** `$HOME/Test Jellyfin 4K HEVC 8bit 40M.mp4`，SHA `9156b1936fef2aad`、`hevc/Main/3840×2160/1797 帧`、141 MB
  （与文档矩阵行 `9156b193` 一致；该文件未被本轮改动或删除）。
- **像素等价性**：三臂逐帧哈希**完全相同**（AVC 150 帧 `aa62b61154e1d465`、VP8 600 帧 `09a68fc60900f372`、HEVC 1797 帧 `82f7a50f1f079472`）。

**六行驱动侧成分汇总（本 boot）**

| 行 | 本 boot VA vs OMX | 三臂臂间中位差 | 驱动侧成分 |
| --- | ---: | ---: | --- |
| AVC High 1080p60 | −12.2% | **0.29%** | **排除** |
| VP8 v0 1080p60 | −9.2% | **0.59%** | **排除** |
| HEVC Main8 UHD60 | −5.8% | **0.26%** | **排除** |
| MJPEG Baseline 1080p60 | −30.1% | 旧驱动 A/B（62.893 vs 61.792） | **排除**（前节） |
| MPEG‑4 压力 1080p60 | −25.6% | **0.86%** | **排除**（前节） |
| MPEG‑4 576p25 | −16.0% | **2.69%** | **排除**（前节） |

**结论**：本 boot 上 VA 解码相对 OMX 的全部落后（−5.8%～−30.1%）**均不含驱动侧成分**——三个驱动（含本会话之前的基线 C）
在同一 boot、同一口径下吞吐一致（臂间中位差 0.26%–2.69%，均小于单轮噪声），且逐帧输出完全相同。
剩余归因只能来自 **boot／内核**（当前 `6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511` vs 文档基线 `6.6.98-21+gpudf3-aw2511`）
与客户端口径差异；要做受控跨 boot 归因必须重启到文档基线内核（**用户未授权**）⇒ 该项维持未闭合。

**纪律**：本轮无源码改动；两批板测均在 `flock -x /tmp/opencode/remote-192.168.2.163` ＋板端 `~/.cedar-hil.lock` 内，
结束于 `BOARD_LOCK_FREE_END`、`refcnt=0`（`CmaFree` 53,884–54,472 kB）；暂存与 `/dev/shm` 私有目录已清理，板端样片保留。

**跨 boot 受控归因：用户决定暂不重启（2026-12-08）**

- 现状：本 boot（`49391fab…`，内核 `6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511`）上 VA 解码相对 OMX 的六行落后
  （AVC −12.2%／VP8 −9.2%／HEVC Main8 −5.8%／MJPEG −30.1%／MPEG‑4 压力 −25.6%／576p25 −16.0%）**已全部排除驱动侧成分**；
  剩余归因只能来自 boot／内核与客户端口径。
- **用户决定（2026-12-08）：暂不重启**，本项**维持未闭合**，不再重复请求授权。
- 只读盘点（备未来使用）：文档基线内核 `6.6.98-21+gpudf3-aw2511` **仍在板上**——`/boot/vmlinuz-*` 与 `/boot/config-*` 存在，
  `/boot/extlinux/extlinux.conf` 第 96／104 行有对应条目，`linux-headers-6.6.98-21+gpudf3` 已装；切换需改引导默认项并重启（均需授权）。
- 连带未闭合项：MJPEG（−30.1%）与 MPEG‑4 两行（−25.6%／−16.0%）相对旧 boot 的 VA 侧大幅落后，其跨 boot 归因与本项同属未闭合。

##### 内核侧差异的静态归因：唯一差异是 uclamp；用户决定放弃该路径（2026-12-08）

**起因**：不做跨 boot 重启，改为把文档基线内核 `6.6.98-21+gpudf3-aw2511` 的内核侧修改移植到 `../linux-aw2511` 主树。

**核验（逐字节 `cmp` / `diff -q`；gpudf3 构建树 `.qa/a733-dma-batch/kernel/gpudf3.cc01/linux-aw2511` vs 主树）**
- `bsp`：`pvr_devfreq.c/.h`、`sunxi-iommu-v2.c`、`cedar-ve/platforms/ve_plat_common.c` **SAME**
- `src`：`arch/arm64/mm/cache.S`、`arch/arm64/mm/dma-mapping.c`、`arch/arm64/include/asm/cache.h`、`arch/arm64/include/asm/cacheflush.h`、
  `kernel/dma/direct.c`、`kernel/dma/direct.h`、`drivers/iommu/dma-iommu.c`、`include/linux/dma-map-ops.h` **SAME**
- ⇒ 主树的 dmabatch2 提交、sunxi IOMMU、devfreq 与基线**完全一致**；主树多出的 apm1／implicit1／syncdedup1／schedwq1
  全部在 PowerVR GPU 侧，且默认关闭或行为等价。**回退它们是净损失。**

**板端独立佐证**：`/boot/config-6.6.98-21+gpudf3-aw2511` vs `/boot/config-6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511`
**仅 4 行差异，全部是 UCLAMP_TASK**（基线 `CONFIG_UCLAMP_TASK=y`＋`CONFIG_UCLAMP_BUCKETS_COUNT=5`；当前 `# CONFIG_UCLAMP_TASK is not set`）。

**主树唯一缺口**：`src/arch/arm64/configs/uclamp.config`（内容仅 `CONFIG_UCLAMP_TASK=y`）与 `KERNEL_DEFCONFIG` 未包含它
（7 个历史构建树 apm1／cpuqos1／fw-hwperf／fw-hwperf2／gpudf3／implicit1／pvr-devfreq **全部**含它）。曾按 gpudf3 树逐字节移植并校验 SAME。

**用户决定（2026-12-08）：若差异仅是 uclamp 就放弃该路径** ⇒ 不构建、不部署、不重启；主树两处改动**已回滚**
（主仓库 85 项／`src` 117 项，与本轮前一致；`.github/local/Makefile.local` 与 HEAD 无差异）。

**结论**：本 boot 的 VA 解码落后在**内核侧只剩 uclamp 这一个静态差异**，且该路径已按用户决定终止；
驱动侧成分已由三臂 A/B 排除，**跨 boot 归因维持未闭合**。

##### 未覆盖矩阵行复测 ＋ boot 变化与同内核跨 boot 复测 ＋ ASP IOVA 复用缺口（当前树 `258550a31e7c4b31`）（2026-12-08）

**A) 本会话未覆盖的矩阵行（新 boot `277e4375…`，内核 `6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511`）**

| 行（样片 SHA） | 帧 | VA 中位／最慢 fps | OMX 中位／最慢 fps | 备注 |
| --- | ---: | ---: | ---: | --- |
| 通用 MPEG‑4 ASP 1080p60（`06df548e`） | 300 | **66.050／26.413**（26.413 离群） | **100.637／8.567**（8.567 离群） | OMX 用 `omxmpeg4videodec`（**非 XVID 专用元素行**）；VA 像素 **300/300 与参考一致**；OMX caps `1920×1088 YV12`；首轮两臂均冷启动离群 |
| H.263 4CIF60（`313722bc`） | 120 | **未走 VA**（`No support for codec h263 profile -99`，`ve0=0`） | **221.402／218.182** | `chain=120`＋EOS ×3；文档旧值 211.873 |
| H.263 16CIF30（`9dd256d0`） | 30 | **未走 VA**（同上，`ve0=0`） | **63.559／51.370** | `chain=30`＋EOS ×3；文档旧值 52.987 |
| MPEG‑1 压力 1080p60（`8a679981`） | 300 | **未走 VA**（ffmpeg 未启用 vaapi hwaccel，无错误输出，`ve0=0`） | **75.245／74.757** | `chain=300`＋EOS ×3；文档旧值 89.015 |
| AVS1 JiZhun 1080p30（`0a58431e`） | 180 | **未走 VA**（cavs 软件解码告警，`ve0=0`） | **不跑** | manifest `skip_reason`：本机无 `avsparse`，「不让 filesrc 的任意块直送 OMX」 |

- **按 manifest `skip_reason` 未测**：XVID 专用元素行（`omxxvidvideodec` 未注册，且明确「不使用 `omxmpeg4videodec` 冒充别名」）；
  `xvid-asp-l5-576p25-control`（「不用于严格 CFR 测速」）。
- H.263／MPEG‑1／AVS1 的 VA 负结果与文档既有定论一致（标准 VA-API 内无对应 profile／取不到所需头字节）。

**B) 板端 boot 变化与同内核跨 boot 复测（本会话未重启）**

- boot 由 `49391fab…` 变为 **`277e4375-45fa-4232-a45f-014d48b32bf8`**，内核**相同**；设备节点 `crw-rw----+`、`refcnt=0`、无媒体进程。
- 4 行复测（3 轮交错，同口径）：

| 行 | 新 boot VA 中位（旧 boot，Δ） | 新 boot OMX 中位（旧 boot，Δ） | 新 VA vs OMX |
| --- | ---: | ---: | ---: |
| MPEG‑4 压力 1080p60 | 81.323（80.343，**+1.2%**） | 106.686（107.991，−1.2%） | −23.8% |
| MPEG‑4 576p25 | 236.220（238.095，**−0.8%**） | 304.260（283.554，+7.3%） | −22.4% |
| MJPEG 1080p60 | 61.728（61.932，**−0.3%**） | 90.307（88.574，+2.0%） | −31.6% |
| AVC High 1080p60 | 85.470（85.324，**+0.2%**） | 97.720（97.150，+0.6%） | −12.5% |

- **结论：同内核跨 boot 的 VA 臂差异 ≤1.2% ⇒ boot 随机性不解释 VA 落后**；落后只能来自内核版本差异
  （静态差异仅 `CONFIG_UCLAMP_TASK`，已按用户决定放弃）。前六行的三臂 A/B 结论不受影响。

**C) ASP IOVA 复用缺口：当前树缺失该能力（同 boot 决定性 A/B）**

- 门控：`LIBVA_CEDARC_MPEG4_ASP_IOVA_REUSE=1`（可选 `..._PREDICT=1`）。当前树的 `LIBVA_CEDARC_*` 门控清单**不含**任何
  `MPEG4_ASP_IOVA_*`，`src/` 也**没有** `cedar_decoder_asp.rs`；该能力只存在于隔离包 `0.1.0-16~asp-iova1/2/3`
  （源码 `.qa/mpeg4-asp-iova{,-predict}/driver/src`，预编译 deb 在同目录）。

| 臂（3 轮轮转） | 3 轮 fps | 中位 | IOVA 计数（`reuse/get/free/hits`） |
| --- | --- | ---: | --- |
| 当前树 · 默认线程 | 65.674／66.785／70.192 | **66.785** | 无该能力 |
| `asp-iova2` + REUSE · 默认 | 70.439／70.274／70.555 | **70.439**（+5.5%） | `1/193/193/107` |
| `asp-iova2` + REUSE + PREDICT · 默认 | 71.040／70.621／71.805 | **71.040**（+6.4%） | `1/171/171/129` |
| 当前树 · 单输入线程 | 72.798／68.776／68.540 | **68.776** | 无该能力 |
| `asp-iova2` + REUSE + PREDICT · 单输入线程 | 82.124／80.021／80.472 | **80.472**（**+17.0%**） | `1/**4/4/296**` |

- **关闭复用时**（前一批同 boot）当前树与 `asp-iova2` **完全一致**（67–69 fps，`reuse=0 get=300 free=300 hits=0`）
  ⇒ 差异确实来自该能力本身，而非驱动版本的其它改动。全部轮次 `rc=0`、`ve0=300`、`get_errors=free_errors=0`。
- 文档旧 boot／内核的对应值（默认 104.029／预测 104.103／单线程 117.037）在本 boot／内核**不可复现**（70.4／71.0／80.5），
  与其它行的内核效应同量级。
- **结论：ASP IOVA 复用＋四槽历史间隔预测是当前树缺失、且已在隔离包验证过的驱动侧能力；同 boot 相对当前树
  +6.4%（默认线程）／+17.0%（单输入线程）。** 移植需适配已分叉的 `cedar_decoder_stream.rs`（与隔离树差 871 行）。

**纪律**：本轮无源码改动；全部板测在 `flock -x /tmp/opencode/remote-192.168.2.163` ＋板端 `~/.cedar-hil.lock` 内，
各批均以 `BOARD_LOCK_FREE_END`、`refcnt=0` 结束，暂存已清理（板端本地样片 `Test Jellyfin 4K HEVC 8bit 40M.mp4` 保留未动）。

##### 隔离产物审计：3 项已验证能力的后续迁移状态（2026-12-08 审计）

2026-12-25 复核时，ASP 四槽预测、Main8 延后绑定和 Main10 A1 重排均在
主树源码和生产调用链中。下列数量和缺失项描述的是当时的快照。

**背景**：ASP 缺口暴露「验证完没回主树」的问题，遂对 `.qa/` 全部隔离产物做有界审计（98 个 `libva-cedarc_*_arm64.deb`、95 个 dbgsym、4 个完整仓库副本、80 个 `src` 快照树）。审计基线是**当前工作树**（非 HEAD）。

**规模与结构（已验证）**
- 80 个 `src` 快照中 **79 个是主树文件子集**，唯一差集是缺 `cedar_decoder_reordered.rs`；主树 `src` 的 mtime（2026-12-08 15:02）晚于所有隔离树。
- 6 个「与主树文件集完全一致」的树多出的门控（`ENCODE`／`AVC_UHD`／`HEVC_MAIN8`／`JPEG`／`JPEG_UHD`／`MPEG4`／`MPEG4_ASP`／`VP8`／`VP9`／`VP9_P2_UHD`／`A1_*`）是**已毕业的旧 opt‑in 开关**，主树按 `debian/changelog` 0.1.0-12 改为 caps／运行库检查，属毕业而非缺失。

**审计时主树缺失的已验证能力及后续状态**

| 优先级 | 能力 | 隔离来源 | 主树现状 | 难度／风险 |
| --- | --- | --- | --- | --- |
| **P0（已完成）** | MPEG‑4 ASP 已归还 IOVA 映射复用＋四槽历史间隔预测 | `asp-iova1/2/3` | **已移植并默认开启**，主树已有 `asp_iova_policy.rs`／`cedar_decoder_asp.rs` 和 `MPEG4_ASP_IOVA_*` 门控 | 同 boot 实测 **+6.4%／+17.0%**，像素与审计通过 |
| **P1（已完成）** | HEVC Main8 第二个独立 IDR 忙碌目标的「延后绑定」（同 AU 内同 DMA‑BUF 交接） | `~main8-idr1`（功能证据取自 `hil-idr2`：120/120、`equal_sdk=true`） | **已移植到主树**，当前正式包 `af91b44e…` 复验 120/120、`69.342 fps`、IRQ `+120/+0`、IOVA `4/4/116`，像素 SHA-256 120/120 一致 | `.qa/hevc-main8-p1-current-20261210/` |
| **P2（已跳过）** | HEVC Main8 初始化 `VConfig.bDispErrorFrame=1`（对齐厂商 OMX） | `~main8-disperror1` | 主树保持零初始化；正常路径与 OMX 已逐帧一致，负向缺参考路径该位无效 | 用户已决定记录并跳过 |

**明确不移植**：Main8 读映射复用（`functional-gate.json ok=false`）、render‑pin（候选更慢 52.5 对 57.9）、
first‑read／SBM profile／submit 时间戳（纯诊断）、Main10 唤醒 v2 身份校验（未板验）、H.264 High10 VLD（首图无完成、0 帧）、
MPEG‑2 Main 首图／SBM（0 帧、251）、VP9 P2 lifetime 探针。
**已在主树**：HEVC Main10 A1 重排＋延后绑定＋IDR reset＋切片借用、Main8 SBM spans／PS cache、只读 derive、JPEG 复用、125 µs 首调等待。

**后续处置**见上表。P0、P1 已完成，P2 保持关闭。后续工作在主树中进行。
**无法确定**：`.qa/avc-high-uhd-*` 8 个编码诊断目录无 changelog 能力声明（主树编码路径正被未提交改动重写，需按工作树而非 HEAD 单独对照）；
`hevc-main10-early-reentry`／`-render-pin`／`-startup`（0.1.0-14 谱系）回包未解析；`pure-rust-cedar-decoder` 树无 changelog。

##### ASP IOVA 复用＋四槽历史间隔预测：主树移植与板端验证（驱动 `229f3d5a33a72f61`）（2026-12-08）

**移植（主树，fixer 实施；门禁由我独立复核）**
- 新增 `src/asp_iova_policy.rs`（99 行：四槽空闲上限＋历史绑定间隔预测）与 `src/cedar_decoder_asp.rs`（447 行：租约账本＋FBM 钩子＋审计），与隔离树 `cmp` 逐字节一致。
- `src/cedar_decoder_stream.rs` 11 组 hunk（G1–G11）、`src/va_driver/objects.rs:302-303` 的 `VAProfileMPEG4AdvancedSimple` 分派、4 项新单测（`asp_iova_policy_*`）、`mk/check-codecs.mk:171` 精确测试过滤器。
- 合并保留主树能力：HEVC reorder（`break` 与 reorder 失败判定、`MappedAllocation`／`owned`）、`map_target` 的 `(jpeg_reuse || hevc_reordered)` 身份校验、
  `cc_stream_close` **追加**而非替换 `h264_iova_reuse`、400 步快/细轮询、Main8 length4、H.264/VP8 复用。
- 门控 `LIBVA_CEDARC_MPEG4_ASP_IOVA_{REUSE,PREDICT,AUDIT}`，**本阶段默认全关**。
- 门禁（我独立复核）：`devcontainer exec --workspace-folder . make rust-check` **rc=0**（submit 27 项通过；4 项新单测执行并通过）；
  `make deb` rc=0；包版本 `0.1.0-16`、驱动 SHA `229f3d5a33a72f61`、AArch64、唯一导出 `__vaDriverInit_1_22`；包构建时间晚于最后一次源码改动。

**板测（boot `1008da70…`，内核 `6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511`；P＝移植后 vs B＝基线 `258550a31e7c4b31`，3 轮轮转）**

| 臂 | 中位／最慢 fps | 相对基线 | IOVA 计数 |
| --- | ---: | ---: | --- |
| **P_prod（REUSE+PREDICT，AUDIT=0，生产组合）** | **71.378／71.276** | **+7.8%** | `reuse=1 get=170/171 hits=129/130` |
| P_audit（同＋AUDIT=1） | 69.045／68.415 | +4.3% | 同上 |
| P_off（强制关闭） | 67.416／66.430 | +1.8% | `reuse=0 get=300 hits=0` |
| P_def（默认＝关） | 66.357／66.298 | +0.2% | `reuse=0 get=300 hits=0` |
| **P_s1（REUSE+PREDICT，单输入线程）** | **80.192／79.407** | **+15.5%** | `reuse=1 get=4 hits=296` |
| B_def（基线） | 66.211／66.138 | — | 无该能力 |
| B_s1（基线，单输入线程） | 69.444／68.415 | — | 无该能力 |

- 全部 `rc=0`、`ve0=300`；`get_errors=free_errors=0`；`ASP_POLICY requested=1 active=1 fallback=none history=11/4 capacity=32`；
  **异常事件 0 条**（含 `ambiguous`／`display_generation`／`failed`）。
- **像素**：生产组合、强制关闭、基线三态均 **300/300 与参考逐帧一致**。
- **R5 覆盖**：`REUSE=1,PREDICT=1,AUDIT=0`（tombstone 不填充的生产组合）已实测——无歧义事件、像素一致、错误计数 0。

**六行回归（VA only，各 3 轮，移植后 P vs 基线 B）**：MPEG‑4 压力 81.301／80.950（+0.4%）、576p25 235.479／240.000（−1.9%）、
AVC 86.705／85.714（+1.2%）、VP8 105.079／104.131（+0.9%）、MJPEG 62.513／61.920（+1.0%）、HEVC Main8 51.233／51.533（−0.6%）⇒ **无回归**。

**结论**：移植成立，且生产组合已实测。按 AGENTS「已验证的路径由驱动按可用接口自动选择，不要求客户端设置功能开关」，
下一步把 `REUSE`／`PREDICT` 对**已验证 ASP 配置**（1920×1080 ASP、单线性 NV12、运行库就绪、跨度校验通过）改为默认开启（保留 `=0` 退出），
`AUDIT` 保持默认关；改完重跑门禁与板测。

**纪律**：本轮未触碰 `../linux-aw2511`；板测在IP 锁与板端锁内，结束 `BOARD_BATCH_END`、`refcnt=0`、暂存已清理、板端样片保留。
**锁纪律教训（本轮实际发生）**：用独立 SSH 会话 `flock -x ~/.cedar-hil.lock -c '... exec sleep 3600'` 持锁时，
仅关闭本地 fd（`exec 3<&-`）**不会**释放板端锁——远程 `sleep` 仍持有，导致下一批阻塞在等锁、板端看似「没动静」。
必须显式终止板端 holder PID 及其子进程（已写入 runner）。另：不得就地改写正在执行的脚本。

##### 板端重启归因与协调风险（非本会话操作）（2026-12-08）

**现象**：本会话期间板端 boot id 多次变化：`49391fab…` → `277e4375…` → `1008da70…` → `5826e2a6…`（内核始终为
`6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511`）。

**归因（journal 证据，非本会话）**：上一 boot 的关机是**另一个会话**以 `radxa` 身份执行：

```
09:45:59 sudo[6815]: radxa : COMMAND=/usr/bin/bash -ec '… echo "options powervr pvr_hwperf_probe=1" > /etc/modprobe.d/pvr-perf744-shot1.conf'
09:46:00 sudo[6845]: radxa : COMMAND=/usr/bin/systemctl reboot --no-block
```

- 来源 IP `192.168.2.237`＝本控制机，即**同机另一个会话**（PowerVR hwperf／GPU 性能计数器那条线）；
  其脚本族 `/tmp/opencode/{hwperfon*,hwperfoff*,boot-switch*,bootl5*,r44run}.sh` 确实含 `systemctl reboot`。
- 本会话创建的 20 个板端脚本**全部 0 条**重启命令；本会话的板测批次在该重启之前已 `BOARD_BATCH_END` 正常结束。

**风险与处置**
- 该会话的 `systemctl reboot` **不取板端锁** ⇒ 我方批次可能被随时打断。处置：批次缩短（本轮改为 3 次解码＋1 次像素），
  被断即重跑；每批记录 boot id，**结论只用同 boot 配对 A/B**，跨 boot 绝对值不混用。
- 板端已**持久化** `/etc/modprobe.d/pvr-perf744-shot1.conf`（`options powervr pvr_hwperf_probe=1`），
  与历史基线的系统配置不再完全一致（GPU 侧；VE 解码影响应很小，但需记住）。
- **锁纪律（补充）**：除我方自身泄漏外，还存在「其它会话不遵守板端锁」的可能；因此板测前应检查
  `uptime`／boot id／在线会话，并在批次内以同 boot 配对保证结论有效。

##### ASP IOVA 复用改为默认开启（驱动 `0cfa827fa3d25f3d`）＋ 短验证（2026-12-08）

**改动**（`src/cedar_decoder_stream.rs`，两处门控由「显式 `=1` 开启」改为「**默认开启、`=0` 关闭**」）
- `:996-1000` `LIBVA_CEDARC_MPEG4_ASP_IOVA_PREDICT`；`:1088-1093` `LIBVA_CEDARC_MPEG4_ASP_IOVA_REUSE`
- `:995` `LIBVA_CEDARC_MPEG4_ASP_IOVA_AUDIT` 保持**默认关闭**（诊断）
- 其余守卫不变：`asp_context`＝ASP＋1920×1080＋单线性 NV12＋运行库就绪；`plane_end != SPAN` 失败关闭；`asp_bind` 全校验；四槽预算；`asp_waiting_display` 不占额度。
- 依据 AGENTS「已验证的路径由驱动按可用接口自动选择，不要求客户端设置功能开关」。

**门禁**：`make rust-check` rc=0（submit 27 项通过，含 4 项 `asp_iova_policy_*`）；`make deb` rc=0；
包 `0.1.0-16`、驱动 SHA `0cfa827fa3d25f3d`、AArch64、唯一导出 `__vaDriverInit_1_22`。

**短验证（3 次解码 ＋ 1 次像素读回，boot `f9c02ffc…`）**

| 检查 | 结果 |
| --- | --- |
| 无 env（默认） | `reuse=1 get=171 free=171 hits=129`、`requested=1 active=1 fallback=none history=11 capacity=32`、错误 0 ✅ |
| `REUSE=0 PREDICT=0` | `reuse=0 get=300 free=300 hits=0`、`requested=0 active=0` ✅ |
| 像素（默认开启） | **300/300 与参考逐帧一致**，ASP 异常 0 ✅ |

**计时被污染（本轮吞吐不可用）**：该批在 **uptime 22 s** 的刚重启板子上进行（另一个会话又重启了一次），
`d1_Pdef` 19.98 s、`d2_Pdef` 38.7 s 属冷启动＋KDE 会话启动（`plasmashell` 20.8% CPU、loadavg 2.92）＋其它会话并发所致，
**不构成回归证据**；启用／关闭／像素三项正确性不受影响。吞吐沿用上一轮同代码路径实测（默认线程 **+7.8%**、单输入线程 **+15.5%**），
待板子稳定（uptime>300 s、无重负载、无其它会话活动）后重跑同一短批次确认。

##### P1 HEVC Main8 忙碌 IDR 延后绑定：主树移植与板测验证（驱动 `8513be08ed8f3a07`）（2026-12-08）

**移植**（fixer 实施；10 个 hunk，无功能性偏差，**无 ABI 改动**）
- `src/cedar_decoder_stream.rs`：独立 `main8_deferred` 字段（`:113`）；`bind_picture` 的「SDK 归还后验收并复用原映射」块（`:380` 起）；
  `reset_bindings` 清理（`:825` 起）；`main8_live_mapping()`（`:1240` 起）；`main8_defer_busy_idr()`（`:1462` 起）；
  入场门放宽为**仅允许 length4 的 Main8 独立 IDR**（`:1933`，**保留主树 `hevc_prefix` 例外**，不误伤 Main8 P spans）；
  调用点（`:2016` 起）；pending 记账（`:2080`）；AU 收尾清理（`:2326`）。
- `src/va_driver/submit.rs:985-989`：Main8 `pn == 0 && length4` 的 IDR 路由。
- 单测：`main8_test_picture`（`cedar_decoder_tests.rs:320`）＋ `hevc_main8_deferred_idr_requires_sdk_return_and_reuses_mapping`（`:462`）＋ `mk/check-codecs.mk:172` 过滤器。
- 门禁：`make rust-check` **rc=0**（submit **28** 项通过，含新单测与 4 项 `asp_iova_policy_*`）、`make deb` **rc=0**；
  驱动 `8513be08ed8f3a07`、AArch64、唯一导出 `__vaDriverInit_1_22`。
- 未移植：隔离快照的 `upload.rs`（无 Main8 derive，比主树旧）、`va_caps.rs`／`mpeg4*`／`vpx.rs`／`objects.rs` 旧门、docs／changelog。

**板测（boot `60fda01d…`，load1 2.23；3 次运行）**

| 检查 | 结果 |
| --- | --- |
| P1 移植后 · 审计口径（`-threads:v 1 -extra_hw_frames 1`） | `rc=0`、`ve0=+120`、`120 packets read; 120 frames decoded; 0 decode errors` ✅ |
| 同片**基线**（`258550a31e7c4b31`） | `rc=251`、`ve0=60`、`Failed to end picture decode issue: 23 (internal decoding error)` ⇒ **该场景确由 P1 覆盖** ✅ |
| P1 移植后 · 像素门（derive 只读读回 vs 本地软件参考） | `rc=0`、120 帧、**120/120 与软件参考一致** ✅ |

- 与隔离证据一致（`hil-idr2`：120/120、`equal_sdk=true`、IRQ `[120,0]`）；样片 `.qa/hevc-main8-ip-uhd60.CdpTVYBv/candidate1.mp4`
  （sha `4d1d5870e8f42d49`，hevc/Main/3840×2160/120 包）；本地软件参考 120 帧、首帧 `f9876ad7915b4e5d…`（与隔离树 `main8.sha` 记录一致）。
- **未做**：交接证据（`LD_AUDIT` 观测）与性能对照；隔离参考 VA 中位 50.89 fps vs OMX 36.34 fps、`meets_60_fps=false` ⇒ **不宣称 60 fps**。

**纪律**：未触碰 `../linux-aw2511`；板测在IP 锁与板端锁内，`BOARD_BATCH_END`、`refcnt=0`、暂存清理。

**ASP 默认开启的吞吐确认（当前包 `8513be08ed8f3a07`，boot `60fda01d…`）**

| 臂 | ms | fps | IOVA 计数 |
| --- | ---: | ---: | --- |
| 默认（无 env）第 1 次 | 12628 | 23.757（**被并发负载污染，不作结论**） | `reuse=1 get=171 free=171 hits=129`、`requested=1 active=1 fallback=none history=11`、错误 0 |
| `REUSE=0 PREDICT=0` | 4510 | 66.519 | `reuse=0 get=300 free=300 hits=0`、`requested=0 active=0` |
| 默认（无 env）第 2 次 | 4247 | **70.638** | `reuse=1 get=171 free=171 hits=129`、`fallback=none`、错误 0 |
| 像素（默认） | — | — | **300/300 与参考逐帧一致**、ASP 异常 0 |

- 第 2 次默认臂 **70.638 fps** 与上一轮同 boot A/B 的 `P_prod` **71.378 fps** 同量级；关闭臂 66.519 与基线 66.211 一致
  ⇒ **默认开启的吞吐确认成立**（同一代码路径，70.6 vs 关闭 66.5，≈ +6%）。
- 第 1 次默认臂 23.757 fps **不作结论**：该批期间板端 loadavg 由 2.02 升至 **4.86**、其它 ssh 会话由 3 增至 4
  （另一个 PowerVR hwperf 会话在并发跑）。
- 结论：ASP IOVA 复用＋四槽预测**已默认启用且吞吐已确认**；`=0` 仍可关闭；像素与异常事件均干净。

2026-12-09 boot `59db682d…` 用最终包补做自然 EOF 门禁。`vainfo` 仍列出
`VAProfileMPEG4AdvancedSimple`；标准 FFmpeg 的 300 帧源完成 300/300、0 解码错误，
`ASP_IOVA reuse=1 get=4/free=4/hits=296`、`fallback=none`、错误 0。该结果确认
该批次正式包实际进入四槽预测路径；4/6/8/11 槽尾速探针没有稳定差异，保留四槽。
证据在 `.qa/mpeg4-asp-profile-20261209/`。

##### P2（HEVC Main8 `VConfig.bDispErrorFrame=1`）：**记录并跳过**（2026-12-08，用户决定）

**它是什么**：CedarC `VConfig` 的一个配置位。隔离树在 Main8 初始化时设 `cfg.bDispErrorFrame = 1`
（`.qa/hevc-main8-disperror/source/src/cedar_decoder_stream.rs:777`，仅 `if main8`）；主树 `let mut cfg: VConfig = zeroed();`
⇒ 该位恒为 **0**。P2 即把该位对齐成厂商 OMX 的取值。

**证据（`docs` 「Main8 bDispErrorFrame=1 的同片功能与 0x23」一节）**
- **正常臂无回归**：SDK 读回配置 218 次全为 1；完整流 **120/120 帧**可见 NV12 像素 SHA 与源 PTS 与原装 OMX 匹配、自然 EOF；
  120 张图双侧归还、10 个 backing 上 110 次重用均在双侧归还后；IRQ `+120/+0`。
- **不修复错误场景**：反汇编显示 `HevcAddCandidateRef()` 两轮 DPB 查找均未命中时进入 `0xac00`，非 IRAP 缺参考路径在 `0xac50`
  直接返回 `0x23`，**全程绕过 `0xaba4` 对 `bDispErrorFrame` 的读取**（该读取只在「已找到参考图后检查错误标志」路径）；
  负向臂注入 `0x23` 后仍是 `vaEndPicture`=23、FFmpeg 退出 **251**。
- **不提升性能**：文档明确「暂缓同管线性能 A/B」；**不涉及能力上报**，不影响任何已测吞吐。

**跳过理由**：正常臂我们本就与 OMX 逐帧一致（不依赖该位）；负向缺参考路径它无效；性能与能力均无可量化收益；
唯一价值是「理论上与 OMX 配置一致」的整洁性对齐，而代价是改动 Main8 的 SDK 配置语义（错误帧是否输出）。
**处置**：不改代码，仅记录；后续若需严格对齐 OMX 错误路径再评估。

**默认开启吞吐的第二次短批次（boot `60fda01d…`，起始 load1 0.47）**

| 臂 | ms | fps | 计数 |
| --- | ---: | ---: | --- |
| 默认（无 env）第 1 次 | 11244 | 26.681（**批次前段偏慢**） | `reuse=1 get=171 hits=129`、`fallback=none`、错误 0 |
| `REUSE=0 PREDICT=0` | 9452 | 31.739（同上） | `reuse=0 get=300 hits=0` |
| 默认（无 env）第 2 次 | 4186 | **71.667** | `reuse=1 get=171 hits=129`、错误 0 |
| 像素（默认） | — | — | **300/300**、异常 0 |

- 与上一批（23.757／66.519／**70.638**）一致：**最后一个默认臂稳定在 70.6–71.7 fps**，与同 boot A/B 的 `P_prod` **71.378** 同量级
  ⇒ 默认开启吞吐确认成立。
- **新观察（方法学）**：每批的**前一到两次运行系统性偏慢**，即使起始 `load1` 仅 0.47；批次期间 loadavg 仍升到 4.18、其它 ssh 会话增至 5
  ⇒ 另一个会话（PowerVR hwperf）的活动与我方批次**同步出现**。后续短批次应先做一次**预热运行并丢弃**再取数。

**极短回归抽查（同一包 `8513be08ed8f3a07`，各 1 次）**：HEVC Main8 1797 帧 `rc=0`／`ve0=1797`、MPEG‑4 压力 300 帧 `rc=0`／`ve0=300`、
AVC 150 帧 `rc=0`／`ve0=150` ⇒ P1 放宽 Main8 入场门后，文档 Main8 行与其余行**无回归**。

**最终包在六行上的覆盖（`8513be08ed8f3a07`，boot `60fda01d…`，各 1 次）**

| 行 | 帧 | 结果 |
| --- | ---: | --- |
| AVC High 1080p60 | 150 | `rc=0`、`ve0=150` ✅ |
| MJPEG Baseline 1080p60 | 300 | `rc=0`、`ve0=300` ✅ |
| VP8 v0 1080p60 | 600 | `rc=0`、`ve0=1200` ✅ |
| HEVC Main8 UHD60 | 1797 | `rc=0`、`ve0=1797` ✅ |
| MPEG‑4 压力 1080p60 | 300 | `rc=0`、`ve0=300` ✅ |
| MPEG‑4 576p25 | 150 | `rc=0`、`ve0=150` ✅ |

⇒ 含 **ASP 默认开启＋P1** 的最终包在六行上全部 `rc=0`，VE0 中断数与既有比例一致（VP8 为 2×帧数），**无回归**。
（单次运行，仅作正确性／帧数覆盖；吞吐结论仍以同 boot 配对 A/B 为准。）
文档一致性检查：`docs/CAPABILITIES.md` 未出现与「Main8 独立 IDR」或「ASP IOVA 复用」相关的过期表述。

##### ASP 1080p60 移植后的同 boot 配对测量：仍剩 **−29.5%**（2026-12-08，boot `60fda01d…`，load1 0.60→0.86）

**口径**：样片 `xvid-generic-asp.avi`（`06df548e…`，300 帧）；VA＝未修改 ffmpeg `wrapped_avframe -f null`；
OMX＝`omxmpeg4videodec`＋`fakesink`（**非 XVID 专用元素**，manifest 明确不得冒充）；**先各预热一次并丢弃**，再 3 轮交错（P→B→O／O→P→B／B→O→P）。

| 臂 | 3 轮 fps | 中位／最慢 | 帧／EOS | 备注 |
| --- | --- | ---: | --- | --- |
| **P 最终包 `8513be08ed8f3a07`（ASP 默认开启）** | 71.412／71.310／71.073 | **71.310／71.073** | `ve0=300` ×3 | `reuse=1 get=171 free=171 hits=129`、错误 0 |
| B 基线 `258550a31e7c4b31`（无 ASP 杠杆） | 66.563／66.284／68.997 | 66.563／66.284 | `ve0=300` ×3 | 无该能力 |
| O OMX `omxmpeg4videodec` | 101.146／100.806／102.249 | **101.146／100.806** | `chain=300`＋EOS ×3 | — |
| 预热（已丢弃） | VA 70.922／OMX 41.339 | — | — | OMX 冷启动明显 |

- **P vs OMX：−29.5%**（71.310／101.146）；**B vs OMX：−34.2%**（66.563／101.146）；**P vs B：+7.1%**（ASP 杠杆）。
  按最慢轮：P −29.7%、B −34.3%。
- 与前几轮一致：默认线程下 ASP 杠杆 +6%～+8%（本批 **+7.1%**）；单输入线程 +15.5%（前批）。
- **是否还有驱动侧可做成分**：本批内唯一的驱动版本差异（B vs P）**恰为已移植的 ASP IOVA 复用＋四槽预测**，且该杠杆已用尽
  （`reuse=1`、hits=129/300、GET 171、错误 0、`fallback=none`）。剩余 −29.5% 与同族 MPEG‑4 行（SP 压力 −25.6%、576p25 −16.0%）同型，
  而这些行已由同 boot 三臂 A/B（臂间中位差 0.86%／2.69%、三臂逐帧哈希相同）排除驱动版本成分
  ⇒ **本轮未发现新的可归因于驱动版本的成分**；剩余差距仍是既有的结构性成分（VE 等待＋客户端口径＋内核）。
- 边界：两侧 PTS 不可比（源 PTS 全缺）；本表只作吞吐与帧数证据。

**纪律**：IP 锁与板端锁内（IP 锁＋板端 `~/.cedar-hil.lock`），结束 `BOARD_BATCH_END`、`refcnt=0`、暂存与 `/dev/shm` 私有目录已清理；
中途一次脚本语法错误（caps 未加引号）导致批次在预热前中止，其遗留暂存已由我方显式清理后才重跑。

##### 六行差距的定稿归因（2026-12-08，最终包 `8513be08ed8f3a07`，boot `60fda01d…`）

**测量**（576p25 三臂预热丢弃；廉价行 3 轮、HEVC Main8 2 轮；臂序按轮轮转；批次起始 `load1=5.43`，预热吸收了初始污染）
P＝最终包（含 ASP 默认开启＋P1）／B＝基线 `258550a31e7c4b31`／O＝OMX（管线与此前 4 行矩阵复跑完全一致）。

| 行（帧） | P 中位 | B 中位 | O 中位 | P vs O | B vs O | **P vs B** | 文档值 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| AVC High 1080p60（150） | 86.009 | 87.617 | 97.466 | **−11.8%** | −10.1% | **−1.8%** | −12.2% |
| MJPEG Baseline 1080p60（300） | 62.617 | 62.630 | 89.206 | **−29.8%** | −29.8% | **−0.0%** | −30.1% |
| VP8 v0 1080p60（600） | 104.621 | 104.840 | 109.210 | **−4.2%** | −4.0% | **−0.2%** | −9.2% |
| MPEG‑4 压力 1080p60（300） | 81.633 | 81.147 | 107.028 | **−23.7%** | −24.2% | **+0.6%** | −25.6% |
| MPEG‑4 576p25（150） | 249.169 | 246.305 | 290.135 | **−14.1%** | −15.1% | **+1.2%** | −16.0% |
| HEVC Main8 UHD60（1797） | 51.483 | 51.571 | 54.826 | **−6.1%** | −5.9% | **−0.2%** | −5.8% |

- 全部 `rc=0`；`ve0` 与帧数一致（VP8 为 2×帧数＝1200）；OMX `chain`＝帧数、`eos=1`。
- **驱动版本成分：无。** P vs B 在六行上为 −1.8%／−0.0%／−0.2%／+0.6%／+1.2%／−0.2%（全部 |Δ|≤2%），
  与此前同 boot 三臂 A/B（臂间中位差 0.26%–2.69%、三臂逐帧哈希相同）一致 ⇒ 最终包**既未扩大也未缩小**六行差距。
- **差距未扩大**：P vs O 与文档值同量级（VP8 本轮 OMX 臂偏慢：109.210 vs 文档 116.122，故 −4.2% vs −9.2%）。

**剩余差距的定稿归因（2026-12-08 口径）**
1. **驱动版本成分已收口**：ASP 专用杠杆（IOVA 复用＋四槽预测）已用尽并默认启用；P1 属鲁棒性修复；
   六行的 P vs B 与三臂 A/B 均排除驱动版本成分。
2. **结构性成分（既有归因）**：① `vaEndPicture` 强制的 VE 等待（合同边界）；② 客户端口径（未修改 ffmpeg `wrapped_avframe -f null` vs `gst-launch fakesink`）；
   ③ 内核侧（当前 `6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511` vs 文档基线 `6.6.98-21+gpudf3-aw2511`，静态差异仅 `CONFIG_UCLAMP_TASK`，用户已判定放弃）。
3. **跨 boot 受控归因**需重启到文档基线内核（用户未授权）⇒ 维持未闭合。

2026-12-09 的长期 native-memory 采样补充了当时未见的 CPU 叶子：
MJPEG `jpeg::scan_size` 已改写为 `memchr`，`vaEndPicture` 线程 CPU 降
42.6%。HEVC 的 DSO 分账为驱动 11.4%、CedarC SDK 约 15.6%、
GStreamer/Glib 约 30%、libc 26%；驱动首要叶子仍是
`hevc::has_start_prefix` 2.08%，`memmem` 替换使 instructions 增加，已否决。
因此“无可做成分”只适用于 2026-12-08 的已测候选，不是永久结论。

**纪律**：IP 锁与板端锁内；结束 `BOARD_BATCH_END`、`refcnt=0`、暂存与 `/dev/shm` 私有目录清理、板端样片保留；未触碰 `../linux-aw2511`。

##### ASP 行与六行一并定稿（2026-12-08，boot `60fda01d…`，最终包 `8513be08ed8f3a07`）

**ASP 1080p60（300 帧，`06df548e…`）同 boot 三臂配对**（预热丢弃、3 轮轮转；本会话 `aspgap` 批次，原始输出 `/tmp/opencode/aspgap.out`）

| 臂 | 中位／最慢 fps | 备注 |
| --- | ---: | --- |
| **P 最终包（ASP 默认开启）** | **71.310／71.073** | `reuse=1 get=171 free=171 hits=129`、`fallback=none`、错误 0 |
| B 基线 `258550a31e7c4b31`（无 ASP 杠杆） | 66.563／66.284 | 无该能力 |
| O OMX `omxmpeg4videodec` | 101.146／100.806 | `chain=300`＋EOS ×3 |
| 预热（已丢弃） | VA 70.922／OMX 41.339 | OMX 冷启动 |

⇒ **P vs O −29.5%**（最慢轮 −29.5%）、**B vs O −34.2%**、**P vs B +7.1%**。

**合并定稿（ASP ＋ 六行，同 boot、同最终包）**
- **驱动版本成分**：六行 P vs B 全部 |Δ|≤2%（−1.8／−0.0／−0.2／+0.6／+1.2／−0.2%）；
  ASP 行 P vs B **+7.1% 恰为已移植并默认启用的 ASP IOVA 复用＋四槽预测**，且该杠杆**已用尽**
  （`reuse=1`、hits=129/300、GET 171、错误 0、`fallback=none`）。⇒ **驱动侧无可做成分**。
- **剩余差距统一归因于既有结构性成分**：① `vaEndPicture` 强制的 VE 等待（合同边界）；
  ② 客户端口径（未修改 ffmpeg `wrapped_avframe -f null` vs `gst-launch fakesink`）；
  ③ 内核侧（当前 `6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511` vs 文档基线 `6.6.98-21+gpudf3-aw2511`，静态差异仅 `CONFIG_UCLAMP_TASK`，用户已判定放弃）。
  覆盖范围：六行 −4.2%～−29.8%、ASP −29.5%。
- **跨 boot 受控归因**需重启到文档基线内核（用户未授权）⇒ 维持未闭合。
- 边界：ASP 的 OMX 臂用通用 `omxmpeg4videodec`（XVID 专用元素未注册，manifest 明确不得冒充）；两侧 PTS 不可比（源 PTS 全缺）。

**用户决定确认（2026-12-08）**：**跨 boot 受控归因维持「不重启、记为未闭合」**，不再重复请求重启授权。
驱动侧已收口（六行 P vs B |Δ|≤2%、ASP 的 P vs B +7.1% 恰为已默认启用的 ASP 杠杆且已用尽）；
剩余差距归因于 VE 等待（合同边界）＋客户端口径＋内核侧（静态差异仅 `CONFIG_UCLAMP_TASK`，已判定放弃）。

##### 能力缺口的影响说明（2026-12-08）

| 缺口 | 现在被挡住什么（实际影响） | 为何不能闭合（定论依据） | 若闭合能得到什么 |
| --- | --- | --- | --- |
| **HEVC Main 编码参数兑现**（能力已默认开放） | v56 起默认上报 `EncSlice`，stock FFmpeg 1080p60 帧可生成可播放 HEVC，严格软解 60/60 | SDK 固定替换 strong-intra 0→1、picture QP 30→26、CU-QP-depth 2→1。直接改 PPS QP/depth 会使 VCL `cu_qp_delta` CABAC 失步，因此以可播放门限发布并保留 warning | 标准客户端可编 H.265并播放；参数合同仍有已知偏差。完全兑现需 SDK 旋钮或编码器/客户端改造 |
| **`vaPutSurface` / subpicture / display attrs / image palette**（UNIMPLEMENTED） | **不能用 VA‑API 做显示输出**（解码/编码不受影响）。GstVA 已可解码到 `filesink`／`fakesink`，但 VA 上屏入口仍缺失 | 驱动没有 `vaPutSurface` 所需的窗口系统表面路径；项目验收规则排除 ffplay／上屏／独立 DRM 消费。需要确定 Wayland/X11 surface 所有权、同步和颜色属性后再做完整板验 | VA 可直接上屏（省一次拷贝、可用 VA 显示属性）。代价：需窗口系统环境＋标准显示客户端，属新能力面 |
| **H.264 High10**（不开放 VLD） | **10‑bit H.264 片源无法硬解**（回退软件或失败） | 本 SDK 在本板上对 High10 的**解码输出本身无效**（OMX 路径取样 0/3,540 与软件 `>>2` 不符）⇒ 厂商 SDK 侧即坏，split‑10／高 8 位布局不可推进 | 能硬解 10‑bit H.264（较少见；主流 10‑bit 是 HEVC Main10，**已支持**）。代价：需厂商修 SDK |
| **MPEG‑2 Main**（负结果） | **真实 MPEG‑2 连续 GOP（含 B 帧）无法硬解**（DVD／广播／相机）。主线只开放小图逐行 Simple I，且需 opt‑in `LIBVA_CEDARC_MPEG2=1`；1080p30 Main 私有候选在首 I 绑定后未从 SDK 得到当前图完成 | `VAPictureParameterBufferMPEG2` **无 `temporal_reference`**、FFmpeg 只传 slice、含 B 帧时**锚点显示位置不可知** ⇒ 标准接口给不出 SDK 所需锚点 | 能硬解 DVD/广播 MPEG‑2。代价：需非标准接口或 SDK 侧锚点推断（超出标准 VA‑API） |
| **GstVA 默认编码请求** | `vah264enc`／`vajpegenc` 已注册但默认首帧失败，VE2 IRQ 不变；FFmpeg 编码不受影响 | H.264 请求 SDK 无旋钮的 alpha/beta deblocking offset `2/2`；JPEG 请求 `VAEncPackedHeaderRawData`，且 1.26.2 的 SOS 写 `Se=0`，与本 SDK AC 熵流所需的 `Se=63` 不兼容。静默忽略会违反请求合同 | 可用 GStreamer 编码生态；代价：需要客户端修正默认请求或 SDK 增加对应能力 |

**对当前目标的影响汇总**：对**解码吞吐对齐（六行＋ASP）无影响**（这些行都是已开放能力）；默认可用编码为 H.264 High 与 JPEG Baseline；无 VA 上屏路径；
10‑bit H.264 与含 B 帧的真实 MPEG‑2 不可硬解；GstVA 在 `GST_VA_ALL_DRIVERS=1` 下可用于补充功能与同客户端对照。

##### 最终包的编码回归（2026-12-08，`8513be08ed8f3a07`，boot `60fda01d…`）

| 用例 | rc | 帧 | 输出 SHA（前 16） | 长期基线 | 严格软解 |
| --- | ---: | ---: | --- | --- | --- |
| avc720 | 0 | 60 | `da6757db5a522eee` | `da6757db5a522eee` ✅ | ok |
| avc1080 | 0 | 60 | `f2a2350217c5c4a1` | `f2a2350217c5c4a1` ✅ | ok |
| jpeg720 | 0 | 60 | `642f3e1ab4f5bfc4` | `642f3e1ab4f5bfc4` ✅ | ok |

- 口径与历史一致：`testsrc2` 夹具（`$HOME/.cedar-enc-regress-fix`；本轮因缺失而重新生成，结果仍与长期基线逐字节一致，
  顺带验证了夹具确定性）；`-vaapi_device`＋`format=nv12,hwupload`＋各自编码参数；`strict_decode`＝`-xerror -err_detect explode` 软件解码。
- 结论：最终包（含 **ASP 默认开启＋P1**）的**编码路径与长期基线逐字节一致，无回归**。
- 未做：`avcuhd`（历史基线 `593744fb…`，本轮未跑）、`hevc1080`（历史预期 `rc=218` 拒绝）。
- 纪律：IP 锁与板端锁内、`BOARD_BATCH_END`、`refcnt=0`；我方暂存已清理，共享夹具缓存保留。

##### 最终包补测：H.263／MPEG‑1／AVS1 行与编码 avcuhd（2026-12-08，`8513be08ed8f3a07`，boot `60fda01d…`）

**解码行（各 1 次；预热一对已丢弃）**

| 行（帧） | VA（最终包） | OMX |
| --- | --- | --- |
| H.263 4CIF60（120） | `rc=0`、`ve0=0`、`No support for codec h263 profile -99`（未走 VA，与既有定论一致） | `rc=0`、**215.440 fps**、`chain=120`＋EOS |
| H.263 16CIF30（30） | `rc=0`、`ve0=0`、同上 | `rc=0`、**65.789 fps**、`chain=30`＋EOS |
| MPEG‑1 压力 1080p60（300） | `rc=0`、`ve0=0`（ffmpeg 未启用 vaapi hwaccel，无错误输出） | `rc=0`、**76.046 fps**、`chain=300`＋EOS |
| AVS1 JiZhun 1080p30（180） | `rc=0`、`ve0=0`（无 VA profile，cavs 软解） | 按 manifest `skip_reason` 不跑（本机无 `avsparse`） |

**编码 avcuhd**：夹具 `a905e42fe9110f16`（746,496,000 B／60 帧／3840×2160）**MATCH**；编码 `rc=0`、60 包、
输出 SHA **`593744fb73cf9a69` 与历史基线 MATCH**、严格软解 `rc=0`。

⇒ 最终包在这些行上**无回归**：VA 侧负结果与既有定论一致；OMX 臂帧数／EOS 正常；编码 avcuhd 与长期基线逐字节一致。
（本批为单次运行，仅作回归确认；吞吐结论仍以同 boot 配对 A/B 为准。）
**纪律**：IP 锁与板端锁内、`BOARD_BATCH_END`、`refcnt=0`、暂存与 `/dev/shm` 私有目录（含 746 MB UHD 夹具）已清理。

##### GstVA 标准客户端打通：厂商筛选与同源矩阵（2026-12-08）

**根因与启用条件。** 发行版 GstVA 先初始化 VA display，再通过
`_gst_va_display_filter_driver` 按厂商字符串筛选驱动。CedarC 的厂商描述不在默认白名单内，
所以未设置覆盖变量时插件仍显示 **0 features**，日志为
`Unsupported driver: CedarC VA-API (Rust migration; CedarC vendor ABI)`。
设置进程私有 `GST_VA_ALL_DRIVERS=1` 后注册成功：

| 插件 | 注册 features |
| --- | ---: |
| GStreamer 1.26.2 `libgstva.so` | **9** |

其中包括 `vah264dec`、`vajpegdec`、`vavp8dec`、`vavp9dec`、`vah265dec`，
以及 `vah264enc`、`vajpegenc` 两个编码元素和 VP8/VP9 alpha decodebin。
这是 GStreamer 对非白名单 VA 厂商提供的标准覆盖开关，不修改系统配置或插件二进制。

**首条自然 EOS 验收。** 当前包 `8513be08…` 在 boot
`e2d6d911-3117-4da3-b69a-b0eacaec131e`、内核
`6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511` 上运行同源 HEVC Main8 UHD60
`candidate1.mp4`：

```sh
GST_VA_ALL_DRIVERS=1 LIBVA_DRIVER_NAME=cedarc_rs \
LIBVA_DRIVERS_PATH=<stage>/usr/lib/aarch64-linux-gnu/dri \
gst-launch-1.0 -e filesrc location=candidate1.mp4 ! qtdemux name=d \
  d.video_0 ! h265parse ! vah265dec ! \
  fpsdisplaysink video-sink=fakesink text-overlay=false sync=false
```

结果 `rc=0`、**120/120**、`dropped=0`、自然 EOS；VE0 IRQ `+120`、VE2 `+0`，
进程退出后两引擎均 `suspended`、模块引用 0、boot 未变化。

**发行版插件同源矩阵。** 未传私有 GstVA／gstreamer-vaapi 插件，只暂存当时的性能包 `8513be08…`；
证据目录 `.qa/gstva-stock-20261208-r2/`，`ssh.rc=0`，板端暂存已清退。

| 工况 | 原装 OMX 中位／最慢 fps | 发行版 GstVA 中位／最慢 fps | 功能结果 |
| --- | --- | --- | --- |
| AVC High 1080p60（150） | 79.818／77.859 | 75.936／75.888 | 两路 150/150；PTS 与可见像素通过 |
| MJPEG Baseline 1080p60（300） | 80.330／80.195 | 61.875／60.616 | 两路 300/300；源 PTS 不全；可见像素通过 |
| VP8 v0 1080p60（600） | 109.485／109.204 | 98.296／97.445 | 两路 600/600；PTS 与可见像素通过 |

所有主路径均自然 EOS，VA 功能轮收到单对象 `VAMemory`，逐帧 READ 映射和
`filesink` 字节账本通过。末次 IRQ `23220/0`，`refcnt=0`，两引擎 `suspended`。
旧 `vaapih264dec` 在 AVC 行也可用；`vaapivp8dec` 与 `vaapijpegdec` 仍出现
可见像素不匹配，只保留为诊断，不替代 `vavp8dec`／`vajpegdec` 主行。

**边界。** 原版 GstVA 对 Main10／VP9 P2 仍按 10-bit RT format 协商，而当前驱动
坚持只接受 8-bit NV12 RT format。标准 CPU 读回与 Main10/P2 像素验收继续由
FFmpeg／`vaGetImage` 覆盖。GstVA 的 8-bit 功能已不再列为环境缺口。

**测试入口。** `tests/a733_gst_matrix.py` 新增 `--ssh-config PATH`，用于显式选择 SSH
配置；默认仍使用 OpenSSH 的正常配置查找。板上复测命令为：

```sh
python3 -B tests/a733_gst_matrix.py --run --board radxa@192.168.2.163 \
  --ssh-config /dev/null --log-dir .qa/gstva-stock-20261208-r2 \
  --deb build/packages/current-8513be08.deb \
  --case avc-high-1080p60 --case mjpeg --case vp8
```

##### GstVA 编码元素的标准请求边界（2026-12-08）

发行版 GstVA 同时注册了 `vah264enc` 和 `vajpegenc`，但当前默认请求不能由 CedarC H.264／
JPEG 编码子集兑现。两者都可能在 VA 配置或 buffer 创建阶段失败，VE2 IRQ 不增加。

**H.264。** `vah264enc` 提交的 picture/sequence 请求除 slice options 外均落在已验子集内。
切片参数的第 5、6 项分别为：

| VA 字段 | 客户端请求 | SDK 对应能力 |
| --- | ---: | --- |
| `slice_alpha_c0_offset_div2` | `2` | 无 H.264 对应旋钮 |
| `slice_beta_offset_div2` | `2` | 无 H.264 对应旋钮 |

驱动在 `validate_h264` 中以 `ATTR_NOT_SUPPORTED` 拒绝，而不是静默忽略。诊断通过临时 env
打印确认后已逐字节撤回，正式驱动 SHA 后来仅因下述 JPEG capability 修复变化。

**JPEG。** 初始 `vajpegenc` 在 reconfiguration 阶段读到 `VAConfigAttribEncJPEG = 0`，报
`need at least 1 huffman table`。当前修复在配置属性中上报：

- 3 components
- 1 scan
- 2 Huffman tables
- 2 quantisation tables

值为 `0x90b0`，与驱动的 4:2:0 单扫描和两个 Huffman/quantisation table 子集一致。
加入后 `vajpegenc` 通过 reconfiguration，随后在首帧请求
`VAEncPackedHeaderRawData`；当前驱动只重建标准 JPEG 包头，不接收 packed header，
因此仍以 `UNSUPPORTED_BUFFERTYPE` 安全失败。FFmpeg 不使用该 packed-header 请求，
同源 1280×720 JPEG 60 帧仍输出长期基线 SHA `642f3e1ab4f5bfc4`，严格软解 rc=0，
VE2 `+60`、VE0 不变。

2026-12-09 在 320×256 NV12、Q50 上复核了客户端头和 Cedar 输出的实际关系。
客户端 815 B raw header 与 Cedar 815 B 前缀在 DQT 0/1、DHT 0/1 DC/AC 和 SOF
上相同，但客户端额外带 DHT 2 DC/AC，APP0 minor version 和 marker 分组也不同。
决定性差异是 SOS 尾字节 `000000` 对 `003f00`，即客户端声明 `Se=0`，而 Cedar
实际 AC 熵流必须按 `Se=63` 解码。该头不能直接替换或拼接，驱动继续安全拒绝。
证据在 `.qa/jpeg-packed-header-20261209/comparison.json`。

**当时候选包。** capability 修复后的 arm64 包 SHA-256
`558a7cd3a8db3317f4fb074c1957a0b22ea99c6619feb9227ec3df8c02db7e7a`，
驱动 SHA-256 `e88eb4b3e43456c8e65f16d708e73ef3241d50dde8bddbabd165434eba645f8a`。
同一包复验 GstVA 仍注册 9 features，HEVC Main8 120/120、自然 EOS、VE0 `+120`、
VE2 不变。后续 H.264 验证器门禁只影响编码 caps 和实验准入，不改变该解码路径。
结论：JPEG capability 上修为正式修复；GstVA 默认 H.264/JPEG 编码作为
第 5 项客户端/SDK 边界记录。

#### 2026-12-09 native-memory 同客户端复核

先前六行表中的 VA 与 OMX 使用了不同客户端和不同内存口径。HEVC 是 FFmpeg
`wrapped_avframe -f null` 对 OMX `DMABuf YV12 fakesink`，其他行也受
GstVA 默认 system-memory 下载影响。为取得可比结果，本轮统一使用板上未修改的
GStreamer 1.26.2、`fakesink sync=false` 和 `identity eos-after=N`。
标准 VA 在下游强制 `video/x-raw(memory:VAMemory)`，原装 OMX 强制
`video/x-raw(memory:DMABuf)`。

当前性能判断只使用尾速。该批次包为
`h264-4096x2304-final-20261209.deb`（`f8325165…`）／驱动
`3f6378d4…`（Build ID `79c07129…`），内核为
`6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511`；它保留 VP8 8槽与
两条已验 Main10 路径的11槽，并新增精确 H.264 UHD/4096×2304 caps。
VP8 取 boot `e068dcb9…`，HEVC Main8 取 boot `c800398e…`，AVC
1080p/UHD 取 boot `5153d07e…`，完全 stock MJPEG 取 boot
`08c5fde8…`，4096×2304取boot`52952e05…`。旧跨boot MJPEG数值仅作历史。
H.264 UHD 的“复用前”两行保留该 zero-search 包结果；新增的两行
“最终默认复用”来自 `af1af989…`／驱动 `8793379f…`、boot
`ccc078c3…`。
固定尾部窗口结果如下：

| codec（帧数） | VA `VAMemory NV12` 中位／最慢 | OMX `DMABuf YV12` 中位／最慢 | VA 差 |
| --- | --- | --- | ---: |
| AVC High 1080p60 优化前（150） | 108.990／108.924 fps | 121.251／121.051 fps | **−10.11%／−10.02%** |
| AVC High 1080p60 上一批（150） | 119.349／119.242 fps | 123.393／121.507 fps | **−3.28%／−1.87%** |
| AVC High 1080p60 8槽最终（150） | 122.055／120.897 fps | 121.999／121.373 fps | **+0.046%／−0.392%** |
| AVC High 1080p60 三B重排上一批（600） | 105.737／104.527 fps | 114.698／113.393 fps | **−7.81%／−7.82%** |
| AVC High 1080p60 三B重排8槽最终（600） | 114.624／114.566 fps | 115.656／110.795 fps | **−0.89%／+3.40%** |
| AVC CB UHD30（300，复用前） | 37.100／36.756 fps | 47.778／45.760 fps | **−22.35%／−19.68%** |
| AVC High 4096×2304@30（300，复用前） | 34.797／34.617 fps | 41.391／41.274 fps | **−15.93%／−16.13%** |
| AVC CB UHD30（300，最终默认复用） | 52.411／51.141 fps | 43.724／43.419 fps | **+19.87%／+17.79%** |
| AVC High 4096×2304@30（300，最终默认复用） | 48.326／46.758 fps | 39.439／39.101 fps | **+22.53%／+19.58%** |
| HEVC Main8 UHD60（600） | 69.610／69.481 fps | 56.455／56.288 fps | **+23.30%／+23.44%** |
| VP8 v0 1080p60（600） | 118.533／118.394 fps | 121.637／112.789 fps | **−2.55%／+4.97%** |
| VP8 当前正式包（600） | 118.195／117.484 fps | 112.523／110.884 fps | **+5.04%／+5.95%** |
| MJPEG 1080p60（300，当前最终包） | 72.699／72.380 fps | 95.346／95.041 fps | **−23.75%／−23.84%** |
| MJPEG 1080p60（300，boot `08c5fde8…` 历史） | 89.848／89.278 fps | 99.897／98.099 fps | **−11.89%／−9.88%** |

所有正式轮 rc=0、到 EOS。初始化、首帧建立和 teardown 不进入尾速分母。
证据在 `.qa/tail-speed-20261209/remote-gst/` 与
`.qa/tail-speed-20261209/remote-gst-avc-vp8/`，
HEVC 在 `.qa/tail-speed-20261209/remote-main8-final-va-omx/`，
UHD CB 在 `.qa/avc-uhd-cb-long-va-omx-20261209/remote/`，
4096×2304复用前历史在`.qa/avc-4096x2304-tail-20261209/remote/`。
最终默认复用行在
`.qa/avc-uhd-iova-reuse-final-20261209/remote/gst-summary.tsv`。

### H.264 8-bit UHD30 exact Baseline／Constrained Baseline／Main／High and 4096×2304@30（2026-12-09）

VA decode caps 对 H.264 Baseline、Constrained Baseline、Main、High
开放两个精确 context：3840×2160（表面池另开放3840×2176）和硬件最大值
4096×2304。中间尺寸、其它4096宽高、PRIME2 import和High10继续拒绝；
大尺寸表面保持VA-owned。

原版未修改 FFmpeg 7.1.5 对原始 4K30 CB 样片解码 **72/72**，输入 SHA
`e2e41434…`，硬软逐帧 hash 均为 `8a6d4e01…`，`framemd5` 也完全相同。
生成的 4K I/P Constrained Baseline、Main、High 各 **72/72**，每个 profile
的硬软逐帧 hash 与 `framemd5` 均相同。最终包的复核批同时跑 4K CB 72 帧
和现有 1080p High 150 帧，均 rc=0、stderr 为空，硬软 hash 分别完全相同；
VE0 总增量 `+222`、VE2 `+0`，退出后 `refcnt=0`、两引擎 suspended。

纯 Baseline 另由一个真实 `profile_idc=66`、无 constraint 标记的
3840×2160p30 CAVLC 样片验证。stock GStreamer `vah264dec` 完成 72 帧、
EOS、VE0 `+72`；系统内存 NV12 共 895,795,200 B，软件和硬件 SHA 均为
`d544af03…`。原版 FFmpeg 7.1.5/mpv 在客户端自身
`Codec h264 profile 66 not supported for hardware decode` 检查处拒绝，
驱动没有收到请求。pure Baseline UHD 因此可通过标准 GStreamer 使用，
当前 FFmpeg/mpv 客户端不能到达。

300 帧 4K30 CB 的 zero-search 复用前包完成 8 对同 boot 交错。VA 组中位／
最慢为 **37.100／36.756 fps**，比改前 `35.953／35.206 fps` 提高
**3.19%／4.40%**，逐对中位 **+2.29%**、6/8 对为正。相对同 boot OMX
`47.778／45.760 fps`，VA 中位／最慢仍低 **22.35%／19.68%**，但高于
30 fps 源帧率。Annex B 的 `Reader::skip_plain` 现在用有界
`memchr(0x00)` 跳过无零区间；1080p 三对组中位／最慢为
**+0.76%／+0.27%**，未退化。4K profile 中 driver self 由 28.80% 降到
4.40%，`skip_plain` 由 20.22% 降到 1.40%。所有正式轮 rc=0 并到 EOS。
最终 4K profile 中项目驱动 self 为 **4.40%**，最大节点
`skip_plain` 仅 **1.40%**；stock GStreamer 的
`gst_byte_reader_masked_scan_uint32` 为 **10.80%**，libc 合计
**31.91%**。当前没有新的驱动节点超过 2%，剩余差距位于同步 SDK 等待、
stock parser 与呈现链路。

UHD `LIBVA_CEDARC_H264_IP_LENGTH4=1` 已在 CB、Main、High 的 I/P 样片上
通过逐帧哈希。CB 三对组中位／最慢只提高 **0.76%/+1.11%**；Main/High
各五对的组中位分别为 **0.36%/0.61%**，并分别有一对 `-5.01%/-1.82%`。
length4 的 diagnostic profile 没有降低 instructions，因此默认保持
Annex B，只保留显式诊断开关。

当前正式包另采了 1080p 短路和 600 帧 B 重排 profile。短路 driver self
为 **2.35%**，最大节点 `bind_picture` **0.53%**；600 帧长片 driver self
为 **3.78%**，最大节点 `h264::va::dispatch` **0.64%**。两条路径都没有
超过 1% 的单个驱动热点。证据在 `.qa/avc-uhd-length4-20261209/`、
`.qa/avc-uhd-cabac-length4-20261209/`、
`.qa/avc-uhd-length4-perf-20261209/` 与
`.qa/avc-current-profile-20261209/`。

UHD Main/High B2 各用72帧样片验证，完整 `framemd5`（含DTS/PTS）与软件
路径逐字节相同。High另验每帧4切片，72帧共288个Slice Header，硬软输出
仍完全一致。目标mpv的High B2与High四切片untimed frame/decoder drop均为0；
实时腿只有显示侧drop 30/37，decoder drop为0。

硬件最大值4096×2304@30也在`enable_scaledown_while_4k=0`下全尺寸通过。
CB、Main B2、High B2各30/30，完整硬软`framemd5`和PTS逐字节相同。
目标mpv的High I/P和High B2都明确报告4096×2304
`dmabuf-wayland vaapi[nv12]`，untimed frame/decoder drop为0；实时
decoder drop为0、显示侧drop为14。pure Baseline最大值由stock GStreamer
在外部重启后的`6.6.98-26+pllclear1-aw2511`上通过30帧全像素SHA。
300帧High I/P复用前同客户端尾速为VA`34.797／34.617 fps`、OMX
`41.391／41.274 fps`，当时VA低**15.93%／16.13%**，仍高于30 fps源率。
该尺寸的最终包profile有1135样本、零丢失，driver self只有2.30%，最大
节点`h264::va::dispatch`为0.42%；stock parser为6.39%、libc为25.68%，
没有超过1%的可修驱动热点。

复用前目标 mpv 的 `--no-config --profile=fast --hwdec=vaapi
--vo=dmabuf-wayland` 实时和 `--untimed` 均为 72 帧，
`hwdec-current=vaapi`、
`current-vo=dmabuf-wayland`、`VO: ... vaapi[nv12]`、decoder drop 0；
`--untimed` frame drop 为0，实时腿显示侧 drop 为2。1080p untimed frame
drop为0、实时腿显示侧drop为5，两档decoder drop均为0。VE0每腿`+72`
或`+123`、VE2`+0`。

精确 UHD 的已归还 IOVA 映射复用随后在同包内完成 A/B。300帧4K30 CB
关闭复用三轮为 `38.463／39.058／38.712 fps`，开启为
`55.434／52.970／55.722 fps`，中位提高到 **143.19%**。软件、关闭和开启
三份完整 `framemd5` 相同，开启 IOVA 为
`get=2/free=2/hits=298/free_errors=0`。4/8/12/16槽没有稳定曲线，
默认固定4槽。最终包同客户端三轮为 CB VA `52.411／51.141 fps` 对 OMX
`43.724／43.419 fps`，VA 领先 **19.87%／17.79%**；4096 High I/P
VA `48.326／46.758 fps` 对 OMX `39.439／39.101 fps`，VA 领先
**22.53%／19.58%**。

最终默认包在 boot `74b507b4…` 复验3840 CB、Main B2、High B2、
High四切片与4096 CB/Main B2/High B2，7个功能点完整软硬`framemd5`
一致且IOVA错误为0。目标mpv 3840 CB两腿和4096 untimed腿frame/decoder
drop均为0；4096实时腿decoder drop为0、显示侧drop为1。四腿均保持
`dmabuf-wayland vaapi[nv12]`。

证据在 `.qa/avc-uhd-cb-20261209/`、`.qa/avc-uhd-profiles-20261209/`、
`.qa/avc-uhd-cb-long-va-omx-20261209/`、
`.qa/avc-uhd-cb-mpv-20261209/` 与
`.qa/avc-uhd-cb-final-regression-20261209/`、
`.qa/avc-uhd-memchr-ab-20261209/`、
`.qa/avc-uhd-memchr-confirm-20261209/` 与
`.qa/h264-uhd-memchr-final-validation-20261209/`、
`.qa/avc-pure-baseline-uhd-20261209/`、
`.qa/avc-pure-baseline-gst-pixels-20261209/` 与
`.qa/avc-pure-baseline-regression-20261209/`、
`.qa/avc-uhd-bframes-20261209/` 与
`.qa/avc-4096x2304-20261209/`、
`.qa/avc-uhd-iova-reuse-ab-20261209/`、
`.qa/avc-uhd-iova-slot-curve-20261209/`、
`.qa/avc-uhd-iova-reuse-final-20261209/` 与
`.qa/avc-uhd-final-default-gate-20261209/`。边界覆盖Annex B、8-bit progressive
4:2:0、I/P、UHD Main/High B2、High四切片和4096×2304最大值。High10、
其它4096宽高、更多slice与PRIME2 direct input未验证。

**VP9 Profile 0精确1080p60与UHD复核（2026-12-09）**：VP9 P0从6帧小样
扩展到1920×1080p60长流，并额外只开放精确3840×2160。两档均限于
8-bit、单tile、非frame-parallel和单主线性NV12。默认P0尺寸上限仍为
1920×1088，3838×2160、4096×2304等未验尺寸不开放。

| 样片 | 输入 SHA-256 | 硬件／软件帧 | 完整`framemd5` SHA-256 |
| --- | --- | ---: | --- |
| 1080p60功能 | `7f29e5a7…` | 120/120 | `5daa18f1…` |
| 1080p60长流 | `14259fc5…` | 600/600 | `f93d1d2b…` |
| UHD30功能 | `6482eae7…` | 60/60 | `09973bc4…` |
| UHD30性能 | `cd8e4d15…` | 300/300 | `031a7c7d…` |
| UHD60功能 | `1b086e83…` | 120/120 | `bcf9483b…` |
| UHD60复用600 | `88097e27…` | 600/600 | `b166f601…` |

完整`framemd5`包含输入元数据、DTS和PTS，硬软输出均一致。1080p60最后
300帧尾速为默认线程**136.008／134.703 fps**、`-threads:v 1`
**190.443／190.235 fps**。旧的UHD30最后150帧结果
`50.219／50.079 fps`保留为映射复用前证据。

600帧UHD60样片由已验120帧IVF重复五遍构造，PTS单调且每轮首帧为独立
keyframe。同一包、同一boot的仅复用开关A/B中，关闭映射复用的最后300帧
三轮为`51.502／52.431／50.551 fps`，开启后为
`77.489／77.290／77.042 fps`，中位／最慢为
**77.290／77.042 fps**。最终无诊断包三轮为
**77.533／77.914／77.084 fps**，中位／最慢**77.533／77.084 fps**。
完整软解、关闭复用硬解和开启复用硬解三份`framemd5`逐字节相同。

旧通用路径每AU重新`mmap`并执行IOVA GET/FREE，阶段中位中 mapping 与
reap合计约**5.63 ms/AU**。正式P0 UHD路径现在只保留同时满足同一FBM池、
同一backing、当前帧完成、SDK归还和显示队列归还的映射。620个AU的
IOVA为`get=26 free=26 hits=594 free_errors=0`，
`bind_verified=620 complete_sets=620`。`LIBVA_CEDARC_VP9_IOVA_REUSE=0`
只保留为诊断关闭。

目标mpv使用 `--no-config --profile=fast --hwdec=vaapi --vo=dmabuf-wayland`，
保持`vp9`、`hwdec-current=vaapi`和`3840x2160 vaapi[nv12]`，没有
`vaapi-copy`。UHD60 untimed的frame/decoder drop均为0；实时
`decoder-frame-drop-count`为0、`frame-drop-count`为112。剩余显示侧丢弃
归KWin/PVR DMA-BUF呈现链。
stock`vavp9dec`对该IVF仍在`ivfparse`阶段`not-negotiated`，因此这里
只给FFmpeg绝对吞吐，不列VA/OMX倍速。

同源 stock `omxvp9videodec` 使用未修改 GStreamer、`AW_AFBC_MODE=1`，
协商输出为 `3840×2160` YV12 DMABuf、`afbc=1`。最后300间隔三轮为
`61.457／59.779／59.913 fps`，中位／最慢**59.913／59.779 fps**；
`identity eos-after=600` 下各轮观测599个输出。VA与OMX的客户端路径不同，
这里只比较绝对尾速，不计算严格同客户端倍速。

最终包为`build/packages/vp9-p0-iova-reuse-final-20261209.deb`
（`4e4b0feb…`），DBG为`805b81e5…`，驱动为`9f92e50c…`、Build ID
`680521da…`。最终批次在`6.6.98-23+implicit1+syncdedup1+dmabatch2-aw2511`
的boot`01cc4317…`取得。证据在
`.qa/vp9-p0-iova-reuse-final-20261209/`、
`.qa/vp9-p0-iova-reuse-ab-20261209/`、`.qa/vp9-p0-uhd-20261209/`与
`.qa/vp9-p0-omx-reference-20261209/`、`.qa/vp9-p0-long-20261209/`。
批末为`refcnt=0`、VE0/VE2 suspended且无媒体进程。

### AVC length4 CABAC熵尾优化（2026-12-09）

600帧三帧重排长片的旧包剖面中，项目驱动 self 为10.93%，其中
`h264::Reader::skip_plain` 为7.56%。length4 CABAC已有显式NAL边界，
slice header和`slice_data_bit_offset`也已通过VA参数校验，因此默认路径
只要求至少一个CABAC payload字节，熵尾交给VE。Annex B和CAVLC仍执行
完整RBSP扫描。

开关内18对为15/18正、逐对中位+1.85%、组中位+1.96%、最慢轮+1.75%。
改为默认后，旧正式包到新正式包两组三对共6对全部为正，逐对中位约
**+2.69%**、最慢轮约 **+2.27%**。600/600帧NV12/PTS `framemd5`
完全一致，驱动self由10.93%降到 **2.52%**，`Reader::skip_plain`从
剖面消失。显示归还优化前的VA/OMX长片差距为 **18.08%／17.45%**。
同一正式包的150帧短片同boot为VA
优化前VA `108.990／108.924 fps`、OMX `121.251／121.051 fps`，差距由旧包
`10.31%／11.12%`降到 **10.11%／10.02%**。目标mpv
`profile=fast + hwdec=vaapi + dmabuf-wayland` 120帧两腿rc=0、
decoder drop=0；`--untimed` frame drop=0，实时腿只有显示侧5 drop。
畸形stock输入两包均安全rc=1、VE IRQ不变、最终`refcnt=0`。
证据在 `.qa/avc-cabac-tail-20261209/`、
`.qa/avc-long-cabac-tail-ab-20261209/`、
`.qa/avc-long-cabac-default-ab-20261209/`、
`.qa/avc-cabac-default-profile-20261209/`、
`.qa/avc-cabac-malformed-20261209/` 与
`.qa/avc-cabac-final-va-omx-20261209/`。

### VP8当前相位复核（2026-12-09）

旧8槽批为VA `118.533／118.394 fps`、OMX
`121.637／112.789 fps`，按旧口径显示VA中位低2.55%。当前正式包
同boot为VA `118.195／117.484 fps`、OMX
`112.523／110.884 fps`，VA中位／最慢领先 **5.04%／5.95%**。
OMX存在约110.9–112.6与121–126 fps两个相位，旧2.55%不是稳定驱动缺口。

当前199 Hz stock profile有234样本、零丢失，驱动self约3.1%。
`vpx::vp8_control`为0.90%、`Vp8Bits::uint`为0.46%，其余
`create_buffer` 0.93%、`stream_submit_spans` 0.45%、
`reap_slots` 0.36%。VA VP8参数没有refresh/copy字段，control
partition必须继续解析以维护last/golden/alt表面。证据在
`.qa/vp8-current-20261209/`、`.qa/tail-speed-20261209/remote-gst-avc-vp8/`
与`.qa/tail-speed-20261209/remote-vp8-perf/`。

HEVC Main10 I/P 普通构建的已归还映射上限从4提高到11。上一正式包
`65e0f51d…`／驱动 `398fd5c0…` 对基线 `96d164fa…`／驱动
`5c2ffced…` 在 boot `59db682d…`、95.448／98.815 Mbps UHD60 I/P
上交错三对。最后60个输出间隔的尾速为基线
`48.632／47.071／48.095 fps`、最终包
`67.410／64.348／63.374 fps`；中位 **48.095→64.348 fps（+33.79%）**，
最慢 **47.071→63.374 fps（+34.64%）**。基线每轮 IOVA 为
`80/80/40`，最终包为 `11/11/109`，零释放错误。独立读回
120/120高8位 NV12、PTS和自然 EOF通过；目标 mpv 120帧保持
`dmabuf-wayland vaapi[nv12]`，decoder/frame drop均为0。
当时重排 Main10 A1 仍为4槽。证据在
`.qa/main10-idle11-final-20261209/`。

### HEVC Main10 A1 重排4→11槽（2026-12-09）

HEVC批次正式包 `4e78daea…`／驱动 `d5832781…` 对上一正式包
`65e0f51d…`／驱动 `398fd5c0…`，在 boot `59db682d…` 的 A1
10秒600帧 Main10 I/P/B 片上交错三对。性能只取最后300帧：

| 臂 | 三轮尾速 | 中位／最慢 |
| --- | --- | ---: |
| A1 4槽 | `42.288／40.844／41.234 fps` | **41.234／40.844** |
| A1 11槽 | `53.050／53.070／52.839 fps` | **53.050／52.839** |

中位／最慢提升 **28.66%／29.37%**，三代配对分别
`+25.45%／+29.93%／+28.14%`，全部为正。4槽每轮 IOVA 为
`392/392/208`，11槽为 `41/41/559`，零释放错误。
候选独立 `hwdownload,format=nv12` 为600/600高8位 NV12，
PTS/DTS `0…599`、3840×2160、自然 EOF、VE0/VE2 `+600/+0`，
退出后 `refcnt=0` 且无媒体进程。证据在
`.qa/hevc-reordered-idle11-ab-20261209/`。目标 mpv 的
`--untimed` 120帧两路 drop均为0；实时腿 decoder drop为0、显示侧
drop为85，两腿保持 `dmabuf-wayland vaapi[nv12]` 且无 copy。mpv证据在
`.qa/hevc-reordered-idle11-mpv-20261209/`。独立复核
`verification.json` 为 `status=PASS`。这使 A1 重排也默认采用11槽；
标准 FFmpeg 的 `-extra_hw_frames 4/8/16` 各两轮均保持
`41/41/559`，尾速变化低于2%，没有扩大当前动态FBM池。11仍是该客户端
实际表面池大小，内部上限32。扩容负结果证据在
`.qa/hevc-reordered-pool-probe-20261209/`。

SDK 的 `nDecodeSmoothFrameBufferNum` 可以把池从11面扩到12面。新 boot
`f669b99e-88e9-4bc7-997b-8f26d462cd86` 上，2→3使
`FbmCreateBuffer` 多申请一个 `15,644,160 B` UHD Main10 面。
120帧双包 `framehash` 相同，VE0/VE2 均为 `+139/+0`，清理后
`refcnt=0`。600帧尾窗交错三对中，11面为
`53.705／53.338／53.364 fps`，12面为
`54.549／53.575／55.928 fps`。组中位提高 `2.22%`，逐对中位
`1.57%`，最慢轮 `0.45%`，三对为 `+1.57%／+0.45%／+4.80%`。
IOVA 从 `41/41/559` 降到 `32/32/568`。提升主要集中在一轮离群值，
11面仍是稳定默认值。证据在 `.qa/hevc-a1-smooth3-pool-20261209/` 与
`.qa/hevc-a1-smooth3-idle12-ab-20261209/`。

2026-12-10 又用主树诊断把 smooth 2/3/4/6 扩展到实际
**11/12/13/15面**，确认11不是池硬上限。Main10六轮600帧untimed中，
smooth3对2的逐对中位只提高**1.496%**、组中位**1.594%**，smooth4为
**1.386%／1.143%**，低于2%门槛。实时三轮drop中位中，HDR10为
`480/475/474`（2/3/6），Main10为`429/455/432`，没有一致收益。首次压力
曾见smooth2一次surface max-exceeded，但v2交叉批2/3/4各6/6通过，不能
稳定归因于池大小。默认继续smooth2、11个空闲映射；诊断代码已撤回，
主树重构建包恢复`af91b44e…`。证据在
`.qa/hevc-smooth-slots-display-20261210/`。

外部重启到 boot `f669b99e-88e9-4bc7-997b-8f26d462cd86` 后，HEVC批次正式包
`4e78daea…` 在 A1 目标 mpv 命令上复跑。`--untimed` 请求120帧、统计采样114帧，
frame/decoder drop 均为0，VE0/VE2 `+123/+0`。实时腿统计采样117帧，
decoder drop 0、显示侧 drop 87，VE0/VE2 `+124/+0`。两腿均保持
`dmabuf-wayland vaapi[nv12]`，无 `vaapi-copy` 和协议错误，退出后
`refcnt=0`、两引擎 suspended。证据在
`.qa/hevc-reordered-idle11-mpv-f669-20261209/`。

同一 boot 的标准 FFmpeg 七码流短矩阵各取120帧，AVC High、HEVC Main8、
HEVC Main10 I/P、VP8、MJPEG、VP9 P2 与 MPEG‑4 Simple 合计
**840/840** 帧参考哈希匹配。七轮均 rc=0、VE2 不变，逐轮退出后
`refcnt=0`，最终两引擎 suspended 且无媒体进程。证据在
`.qa/current-boot-codec-smoke-f669-20261209/`。

正式包单轮相位诊断的300帧尾窗为52.350 fps（诊断口径），
`vaEndPicture` 内占87.86%、End间隙占12.14%；SDK占73.53%，
其中VE等待70.52%。End内非SDK部分14.33%，IOVA GET/FREE合计仅1.32%。
11槽已基本消除映射瓶颈，证据在
`.qa/hevc-reordered-idle11-phases-20261209/`。

对 boot `f669b99e…` 的实际 SDK 做了异步 API 审核。板上与构建环境的
`libvdecoder.so` SHA 均为 `ec47b638…`，`libvideoengine.so` 均为
`abfea1fa…`。公开头文件只有同步 `DecodeVideoStream`，内部
`VeOpsS.waitInterrupt` 没有对应的不等待 kick 接口，`VideoEngineDecode`
没有公开声明。`GetDecodePerformInfo`、SBM 与 FBM getter 只返回计数或局部
状态，不能标识当前 AU 完成。因此不能据这些接口提前结束 `vaEndPicture`。
证据在 `.qa/sdk-async-api-audit-20261209/`。

boot `7385b406-3e88-4cec-ac3c-46f1dacde1da` 上用 frame-pointer 诊断包运行600帧，
最后300帧取得197个样本、零丢失。驱动 self 热点为
`hevc::has_start_prefix` **7.41%**、`reordered_mapping` **2.18%**、
`parameter_sets` **1.20%**，其余低于0.5%。符号化 callgraph 显示 libc
内存/分配样本分布在项目外、SDK/SBM handoff 和参数/AU 构造。证据在
`.qa/hevc-a1-fp-perf-20261209/`。

针对 `reordered_mapping` 重复校验的缓存候选通过600/600像素和清理，
但尾速中位仅 `+0.27%`、最慢 `+0.37%`，逐对为
`+0.27%／-2.20%／+0.74%`，因此撤回。证据在
`.qa/hevc-reordered-mapping-verified-ab-20261209/`。

将 `has_start_prefix` 的 NEON 循环从64-byte扩成128-byte后，600/600像素通过，
但尾速中位仅 `+0.22%`、最慢 `+0.40%`，逐对为
`+0.40%／+0.22%／-2.23%`，因此撤回。证据在
`.qa/hevc-prefix128-ab-20261209/`。

`perf` 尾窗343个样本中，`hevc::has_start_prefix` 占6.81%，
MutexGuard析构3.54%，参数集0.64%，slice span校验0.34%；
高占比libc匿名地址对应memcpy/memmove。把64字节SIMD扫描
替换为全切片 `memchr(1)` 后，候选通过穷举和600/600像素，但尾速中位仅
`+0.095%`、逐对中位 `+0.074%`、最慢轮 `+0.134%`，三对为
`-0.060%／+3.821%／+0.074%`，低于噪声阈值，已撤回。证据在
`.qa/hevc-prefix-memchr-ab-20261209/`。

同包10秒600帧实时播放仍 dropped 485，`decoder-frame-drop-count=0`；
同 boot `--untimed` 两种 drop 均为0，两腿 VE0/VE2 `+600/+0`，
保持 `dmabuf-wayland vaapi[nv12]`。该实时丢帧只记录在
[`linux-aw2511/mpv.md`](../../linux-aw2511/mpv.md)，证据在
`.qa/main10-idle11-final-playback-20261209/remote/`。

HEVC Main8 的阶段 trace 使用包 `2a7242bf…`／驱动 `cf9bd01f…`，
120 AU 全部通过。尾窗输出间隔中位 18.512 ms。SDK
`DecodeVideoStream` 中位 **11.414 ms**、SBM 入队 0.451 ms。映射和
`reap` 呈双峰，60 帧中 33 帧新映射，映射中位 **4.409 ms**、均值
2.386 ms，命中帧约 0.02 ms；`reap` 中位 **2.310 ms**、均值 1.716 ms。
整轮 `MAIN8_IOVA get=69/free=69/hits=51/free_errors=0`。FBM 池有
11 个表面。4、6、8、9、10、11槽三轮尾速中位依次为
`54.105／61.662／70.740／69.852／69.543／69.656 fps`。GStreamer
native-memory 在8槽饱和为 `get/free/hit=9/9/591`，FFmpeg hwdownload
仍从11槽获益，因此正式默认覆盖完整11表面池。正式11槽包对旧4槽包的
三对逐对提升为 **30.04%／28.19%／29.05%**。正式包与同boot原装OMX
交错三对为 VA **69.610／69.481 fps**、OMX **56.455／56.288 fps**，
VA 领先 **23.30%／23.44%**。120帧和600帧旧4槽/11槽 framehash
分别完全相同 `f9b96ffe…`、`61982ad3…`，PTS一致，零释放错误。
目标 mpv 的 `--untimed --frames=120` 路径 rc=0，保持
`hwdec-current=vaapi`、`current-vo=dmabuf-wayland`、`VO: ... vaapi[nv12]`，
decoder/frame drop 均为0。
Main8 11槽验证包为 `96d164fa…`／驱动 `5c2ffced…`。证据在
`.qa/tail-speed-20261209/remote-hevc-stream-trace/`、
`.qa/tail-speed-20261209/remote-main8-idle11-ab/` 与
`.qa/tail-speed-20261209/remote-main8-idle11-pixels/`、
`.qa/tail-speed-20261209/remote-main8-idle11-pixels600/`、
`.qa/tail-speed-20261209/remote-main8-slot-curve/`、
`.qa/tail-speed-20261209/remote-main8-default4-vs11/`、
`.qa/tail-speed-20261209/remote-main8-default4-vs11-pixels/`、
`.qa/tail-speed-20261209/remote-main8-slot11-final-mpv/` 与
`.qa/tail-speed-20261209/remote-main8-final-va-omx/`。

以下 boot `e2d6d911-3117-4da3-b69a-b0eacaec131e`、正式包
`0d746bad…`／驱动 `fb92eee0…` 的结果如下。
这组是历史进程墙钟，**不用于当前性能结论**：

| codec（帧数） | VA `VAMemory NV12` | OMX `DMABuf YV12` | VA 中位差 |
| --- | --- | --- | ---: |
| HEVC Main8 UHD60（600） | 53.682／54.028／55.211 | 50.867／49.363／49.370 | **+9.43%** |
| AVC High 1080p60（150） | 99.398／98.213／98.263 | 100.775／102.654／97.747 | **−2.49%** |
| VP8 v0 1080p60（600） | 111.549／110.290／111.783 | 115.479／116.629／116.987 | **−4.36%** |
| MJPEG 1080p60（300） | 68.442／68.296／68.168 | 88.666／90.254／87.850 | **−22.97%** |

所有轮次 rc=0，并在受控 `eos-after=N` 处结束，VE0 IRQ 精确增加帧数。
端到端表中 HEVC 的“反超约 9%”来自 OMX 约 1.33 s 初始化，尾速仍是 VA
落后 4.12%。证据在
`.qa/main8-gst-omx-pair-20261209/remote/` 与
`.qa/native-memory-pair-20261209/remote/`。

若只要求普通 `video/x-raw`，stock GstVA 会协商 system-memory NV12。HEVC
Main8 在该下载口径只有 42.519～43.459 fps，不能与 OMX DMABuf 直接比较。
直接强制 `video/x-raw(memory:DMABuf)` 会在 link 阶段失败，因为 stock GstVA
声明的原生 feature 是 `VAMemory`。失败证据在
`.qa/main8-gst-omx-pair-20261209/remote-dmabuf-link-failed/`。

MPEG‑4 无法重复该同客户端对照。板上 stock GstVA 1.26.2 没有注册
`vampeg4dec` 或 `vaapimpeg4dec`，VA 管线在 caps link 阶段失败且 VE0 不变。
该失败属于客户端元素缺失，不是 VA 解码错误。MPEG‑4 功能与性能继续采用原版
FFmpeg 口径。证据在 `.qa/native-memory-mpeg4-pair-20261209/remote/`。

#### MJPEG marker 扫描优化

本节更新 2026-12-08「MJPEG 驱动侧已收口」的结论。该结论成立于旧分账，
本轮长期性能采样重新发现 `scan_size` 热点并取得可保留收益。

baseline 的 `perf -g` 显示 `cedarc_rs_drv_video.so` 中
`cedarc_va_rs::jpeg::scan_size` 是主要 CPU 热点。该函数逐字节扫描整帧
JPEG entropy data，以校验 byte stuffing、restart marker 和 EOI。候选改为
使用 libc `memchr` 只定位 `0xff`，随后运行原有的 RST／EOI／尾随零语义检查。

完备性测试枚举长度 0–5、字符集 `{00,01,ff,d0,d1,d9}` 的所有组合，覆盖
`last=false/true` 和两组 mcus/restart interval，并与保留的旧逐字节实现比较。
`make rust-check` 为 39 passed／0 failed。JPEG optimal 与 restart 夹具继续
保持 entropy 字节和软解帧一致。

boot `e2d6d911…` 下，baseline 包 `0d746bad…`／驱动 `fb92eee0…`
对候选包 `40da7beb…`／驱动 `867f965e…`。以下为历史进程墙钟：

| 口径 | baseline | candidate | 结果 |
| --- | ---: | ---: | --- |
| GStreamer 两批 12 轮中位 | 61.241 fps | **71.051 fps** | **+16.02%** |
| GStreamer 逐对提升中位 | — | — | **+16.32%** |
| GStreamer 最慢轮 | 47.297 fps | **49.966 fps** | **+5.64%** |
| FFmpeg 6 轮中位 | 62.260 fps | **65.647 fps** | **+5.44%** |
| FFmpeg 最慢轮 | 61.838 fps | **65.353 fps** | **+5.68%** |

GStreamer 逐对结果仍有 47–75 fps 双峰，12 对中 7 对为正，因此保留组中位、
逐对中位与最慢轮三项，不把最好轮当成绩。300 帧
`hwdownload,format=nv12` 哈希完全相同 `4c0f990e…`。

尾速 A/B 使用最终窗口，baseline 三轮为 62.935／63.177／67.695 fps，
候选为 66.720／73.231／74.670 fps。组中位 **63.177→73.231 fps
（+15.91%）**，逐对提升 `+6.01%／+15.91%／+10.30%`，逐对中位
**+10.30%**，最慢轮 **+6.01%**。证据
`.qa/tail-speed-20261209/remote-jpeg-ab/`。

公共 VA 调用 trace 中，候选 `vaEndPicture` 的 300 帧线程 CPU 从
**0.672930 s** 降到 **0.386438 s**，每帧中位 **2.302 → 1.334 ms**。
VE 等待总量为 `2.402 → 2.408 s`，说明优化只减少 CPU，不改变同步完成合同。
`perf stat` 的 instructions 中位由 **749.4M 降到 582.7M（−22.2%）**。
候选 `perf` 中 `scan_size` 从首要热点降到约 0.8%，驱动可归属热点合计约 1%，
CPU 主体转为 GstVA 的 JPEG parser。

候选稳定 VA 轮在端到端口径为 72.702／72.498 fps，OMX 中位 88.651 fps。
当前尾速口径为 VA 中位／最慢 72.804／72.424 fps，OMX
95.972／95.922 fps，VA 仍低 **24.14%／24.50%**。最终包尾速阶段 trace
的单 AU 中位为 8.748 ms，其中 SDK `DecodeVideoStream` 为 **8.156 ms**，
映射 0.029 ms、入队 0.504 ms、取图归还 0.025 ms，空读和显式休眠均为 0。
相邻输出间隔中位 14.206 ms，扣除驱动内阶段后约 **5.46 ms** 位于公共 VA
调用之外，主要是 GstVA JPEG parser 与管线侧。公共 timeline 中最后 Render
到 End 为 0.035 ms，End 返回到下一次 Begin 为 4.572 ms。现有
`LIBVA_CEDARC_DEC_FINE_POLL=1` 累计九对尾速 A/B 为组中位 **+0.50%**、
逐对中位 **+0.45%**、7/9 为正，收益不足，继续默认关闭。证据在
`.qa/mjpeg-decode-pacing-20261209/`、
`.qa/mjpeg-memchr-ab-20261209/`、
`.qa/mjpeg-memchr-ffmpeg-ab-20261209/` 与
`.qa/mjpeg-gst-perf-20261209/`。2026-12-09 尾速确认还保存在
`.qa/tail-speed-20261209/remote-mjpeg-stream-trace/` 与
`.qa/tail-speed-20261209/remote-mjpeg-fine-poll-ab6/`。

##### MJPEG 客户端热点只读诊断（禁止修改 VA 客户端）

**用户已明确禁止修改 VA 客户端。** 本节所有 marker、tag、NEON 和预加载
实验只用于理解剩余差距，不生成、不保留、也不部署 GStreamer 补丁。

当前最终包在 boot `caeaf310…` 的完全 stock 同客户端尾速为
`vajpegdec` `72.699／72.380 fps`、`omxmjpegvideodec`
`95.346／95.041 fps`，VA 中位／最慢低 **23.75%／23.84%**。同 boot
旧包/当前包三对的逐对中位为 **−0.25%**、最慢轮 **+0.37%**，没有当前包
回归；两包都出现约67与73 fps双相。

稳定 boot `08c5fde8…` 的历史完全 stock 同客户端尾速为
`vajpegdec` `89.848／89.278 fps`、`omxmjpegvideodec`
`99.897／98.099 fps`，VA 中位／最慢低 **11.89%／9.88%**。

当前 final 包完全 stock 的999 Hz profile 为1554样本、丢失0、约674.5M
cycles。`gst_jpeg_parse` self 占 **55.65%**，项目驱动全部 self 样本合计
仅 **1.63%**，最大驱动单点0.16%。instructions 513.63M 与历史 boot
513.39M 基本相同。历史 boot `08c5fde8…` 的1175样本 profile 为 parser
46.53%、驱动1.64%。因此当前差距没有对应新的驱动热点，主要剩余成本位于
禁止修改的 stock parser 和同步等待。证据在
`.qa/mjpeg-current-final-20261210/`、`.qa/mjpeg-package-ab-20261210/`、
`.qa/mjpeg-current-perf-20261210/` 与 `.qa/mjpeg-stock-perf-20261209/`。

只读 profile 曾用进程私有 interposer 证明两个客户端热点。把
`gst_jpeg_scan_for_marker_code()` 的逐两字节循环改成 `memchr(0xff)`
时，三对尾速原臂 `87.559／86.885／87.057 fps`、诊断臂
`92.121／90.743／99.480 fps`，逐对中位 `+5.21%`、最慢轮 `+4.44%`。
再诊断相同 comment tag event 去重，相对上述诊断臂得到逐对中位／最慢
`+2.71%／+2.71%`。两阶段均比较 299 个映射输出缓冲的逐帧 SHA-256，
结果一致。其缩小到 `6.37%／6.06%` 的对照只说明差距位置，不能作为可交付
方案。证据在 `.qa/gstva-jpeg-memchr-20261209/`。

去重后的诊断 profile 为183样本、丢失0、约301.3M cycles。最大 self 项是
`libgstva.so` 偏移 `0x22a6c` 的11.66%；反汇编对应每张 picture 遍历
`GArray` 并调用 `vaDestroyBuffer` 的清理循环。该短采样不作正式性能分。

随后定向缓存跨图不变的三类 JPEG 参数 buffer（picture、IQ、Huffman）。
interposer 从后续 `vaDestroyBuffer` 中保留缓存 ID，并在内容相同的
`vaCreateBuffer` 直接返回该 ID。相对 marker/tag 两诊断臂，三对尾速为
`95.355／101.554／102.303` 对 `97.801／94.015／101.991 fps`，逐对
`+2.57%／−7.42%／−0.30%`，逐对中位 `−0.30%`、组中位 `−3.70%`、
最慢轮 `−1.41%`；299 个映射输出哈希相同。候选否决，不能仅凭短 profile
继续扩大 picture/参数 buffer 生命周期改造。

提高采样率到999 Hz后得到746样本、丢失0、约356.5M cycles。稳定顶层为 libc
`memcpy` 与 `memchr` 实现，`memchr` 属客户端诊断热点；`memcpy` 的
驱动调用者可符号化到 `render_picture`、`ffi::publish` 和
`Vec::append_elements`。先前183样本的 `vaDestroyBuffer` 11.66%没有在高采样
中保持，不能作为改版依据。

据此只做一项最小驱动候选：把 JPEG slice-data 加入 `render_picture` 已有的
pin 路径，消除 VA buffer 到 `DataGroup` 的整 AU 复制，SBM 入队复制不变。
同 boot 三对尾速为 baseline `81.760／81.362／90.480 fps`、候选
`74.184／85.399／73.796 fps`；逐对 `−9.27%／+4.96%／−18.44%`，逐对中位
`−9.27%`、最慢轮 `−9.30%`。299个输出哈希相同、IRQ/清理正常，但性能方向
相反，源码已撤回。证据在 `.qa/jpeg-pin-20261209/`。

boot `08c5fde8…` 上另测 AArch64 NEON marker scanner：每次加载16字节，
同时比较 `0xff` 与后一字节 `0xc0..0xfe`。ARM64 exhaustive/random 等价测试
通过；三对尾速为 `memchr` `90.209／93.798／90.032 fps` 对 NEON
`87.198／87.447／87.428 fps`，逐对 `−3.34%／−6.77%／−2.89%`，三对全负。
299个输出哈希相同，NEON候选否决；客户端保持 stock。

另一项最小化内存复制候选让 `cc_jpeg_au()` 直接写入最终 C `malloc` 缓冲，
删除临时 `Vec<u8>` 后由 `ffi::publish()` 执行的第二次整 AU 复制。三对尾速
为 baseline `81.365／82.268／90.832 fps`、候选
`82.777／91.534／83.204 fps`，逐对
`+1.74%／+11.26%／−8.40%`，逐对中位和最慢轮均为 `+1.74%`，组中位
`+1.14%`。299个输出哈希相同，但未达到稳定的2%门槛，源码已撤回。证据在
`.qa/jpeg-publish-20261209/`。

AVC 中 `h264::Reader::skip_plain` 的 24% perf 样本曾促成一次 1080p
`memchr(0x00)` 试验，但组中位 +3.84%、逐对中位仅 +1.56%、3/6 对为正，
instructions 中位未下降，故当时撤回。证据在
`.qa/avc-memchr-ab-20261209/remote/` 与
`.qa/native-codec-perf-20261209/avc/`。

按固定尾部窗口复测，`memchr(0x00)` 在四组共 12 对中 8/12 为正，
逐对中位仅 **+0.81%**，差值跨 `+7.68%～−6.00%`。16-byte 两字块扫描
三对逐对中位 **−0.69%**。这些1080p结果没有直接外推到UHD。

H.264 4K Annex B profile重新把`Reader::skip_plain`推到整轮
**20.22%**，于是最终采用有界`memchr(0x00)`零搜索：`zeros==2`时先走
byte路径，命中零字节前只跳过确定无零的区间。8对4K尾速组中位／最慢由
**35.953／35.206 fps**提高到**37.100／36.756 fps（+3.19%／+4.40%）**，
逐对中位**+2.29%**、6/8对为正；1080p三对组中位／最慢为
**+0.76%／+0.27%**。4K profile的driver self由**28.80%降到4.40%**，
`skip_plain`由**20.22%降到1.40%**，`Reader::byte`由**3.73%降到1.12%**。
`plain_zero_skip_matches_the_byte_walk`当时已进入聚合门禁。加入 exact UHD
默认复用尺寸、双归还证据、pool reset 和 codec gate 测试后，当前聚合门禁
为 46/46。
历史与最终证据在
`.qa/tail-speed-20261209/remote-avc-ab/`、
`.qa/tail-speed-20261209/remote-avc-memchr-current-ab*/`、
`.qa/tail-speed-20261209/remote-avc-skip16-ab/`、
`.qa/tail-speed-20261209/remote-avc-perf/`、
`.qa/avc-uhd-memchr-ab-20261209/`、
`.qa/avc-uhd-memchr-confirm-20261209/`与
`.qa/avc-uhd-memchr-perf-20261209/`。

AVC 在 boot `6625d281…` 的尾速阶段 trace 覆盖 150 个 AU，全部通过。
尾窗相邻输出间隔中位 9.415 ms，单 AU 驱动内中位 8.161 ms，其中 SDK
`DecodeVideoStream` 为 **7.579 ms**，FBM 映射 0.024 ms、SBM 入队
0.410 ms、取图归还 0.018 ms。每个 AU 固定一次 `NO_BITSTREAM`，随后
25 µs `nanosleep` 实测 0.131 ms，第二次解码调用阻塞到完成。最后一次
`vaRenderPicture` 到 `vaEndPicture` 入口只有 0.026 ms，提前提交没有可
重叠空间。历史 `sched_yield` 自旋已证明空探测和胶水会上升，本批不重复。
trace 构建已撤回，当时正式包仍为 `40da7beb…`。证据在
`.qa/tail-speed-20261209/remote-avc-stream-trace/`。

只读审计原厂 `omxmjpegvideodec` 的初始化输入得到
`codec=257`、`pixel=4`、`align=16`、`display=4`、`smooth=3`、
`disp_error=1`、`gpu_valid=1`。当前 VA 只有 JPEG FBM `2/2` 与上述
`4/3` 不同。JPEG `4/3` 候选在两批 12 对中仍呈约 63／73 fps 双档，
且两臂都会出现；八次诊断的 JPEG IOVA 均为
`get=2/free=2/hits=298`，与档位无关。快档上限未变化，慢档候选还有更差
离群值，故源码恢复 `2/2`。证据在 `.qa/jpeg-omx-vconfig-20261209/`、
`.qa/jpeg-fbm43-ab-20261209/` 与 `.qa/jpeg-iova-mode-20261209/`。

VP8 的8槽改动前 perf 包 Build ID `1067edff…` 短采样共 349 个样本、
238.174M cycles。顶层落在驱动的 27 个样本合计 **17.681M cycles**，
占整轮 **7.42%**。驱动样本中 `vpx::vp8_control` 为 4.825M cycles、
占整轮 **2.03%**，`stream_submit_spans` 为 2.770M、1.16%，
`vpx::vp8_frame_from_va` 为 2.237M、0.94%，`render_picture` 为
2.007M、0.84%。其余提交、取图和归还路径继续分散，最大单点也不足以
支持直接重写某个局部解析函数。该短采样只用于 CPU 归因，不替代尾速 A/B。
该批次包 Build ID 为 `79c07129…`；相对该 perf 包先后改变了 VP8 与
Main10 I/P、A1 重排的空闲映射保留上限，新增精确 H.264 UHD 解码 caps，
把 H.264 Annex B 零搜索改为有界 `memchr(0x00)`，并开放 exact UHD
Baseline与4096×2304最大值。
最终8槽包的 VP8 三轮为 VA `118.394／118.936／118.533 fps`、OMX
`121.637／112.789／121.880 fps`，组中位／最慢差为
**−2.55%／+4.97%**。8槽对旧4槽的中位／最慢提升为
**+9.41%／+9.77%**，GStreamer IOVA 由 `204/204/396` 变为
`7/7/593`。600帧 `hwdownload,format=nv12` 的 framehash 完全相同
`364dd0ce…`，PTS一致；该路径 IOVA 由 `468/468/132` 变为
`337/337/263`。尾速阶段 trace 的单 AU 中位为 7.230 ms，其中 SDK
`DecodeVideoStream` 为 **6.567 ms**，FBM 映射 0.028 ms、SBM 入队
0.457 ms、取图归还 0.022 ms，空读和显式休眠均为 0。
`LIBVA_CEDARC_DEC_FINE_POLL=1` 三对没有收益。当前差距主要受同步 SDK
解码调用限制。最后 Render 到 End 只有 0.026 ms，End 返回到下一次 Begin
为 1.814 ms。证据在
`.qa/tail-speed-20261209/remote-vp8-idle4-vs8/`、
`.qa/tail-speed-20261209/remote-vp8-final-va-omx/`、
`.qa/tail-speed-20261209/remote-vp8-idle4-vs8-pixels/`、
`.qa/tail-speed-20261209/remote-vp8-final-mpv/`、
`.qa/tail-speed-20261209/remote-vp8-perf/` 与
`.qa/tail-speed-20261209/final-symbols/`。尾速阶段 trace 和调用分账在
`.qa/tail-speed-20261209/remote-vp8-stream-trace/` 与
`.qa/tail-speed-20261209/remote-vp8-pacing/`。

HEVC Main8 native-memory perf 的首要驱动热点是
`hevc::has_start_prefix`（2.08%）。`memmem(00 00 01)` 候选虽在快慢相位下
显示墙钟中位 +2.69%，但 instructions 中位由 **395.2M 增至 623.3M**，
用户 CPU 也上升，故已回退到原 64-byte NEON 扫描。证据在
`.qa/hevc-native-perf-20261209/` 与
`.qa/hevc-memmem-ab-20261209/remote/`。

MPEG‑4 的 FFmpeg VA perf 中驱动样本分散，单点最高约 0.28%；
`mpeg4::has_start_code` 约 0.26%，没有明确可继续重写的 VA 热点。证据在
`.qa/mpeg4-ffmpeg-perf-20261209/`。

mpv 0.40 默认 `hwdec-codecs` 不含 MJPEG，默认
`--hwdec=vaapi --vo=dmabuf-wayland` 会软件解码并失败。显式
`--hwdec-codecs=mjpeg` 后，最终包 120 帧 rc=0，保持
`hwdec-current=vaapi`、`dmabuf-wayland`、decoder drop 0 和 VE0 `+122`。
证据在 `.qa/mjpeg-dmabuf-wayland-smoke-20261209/`。

MPEG‑4 的 mpv 容器对照进一步区分了失败来源。1920×1080 Simple Profile
原始 MP4 在 hardware/copy、单线程和 `vd-lavc-dr=no` 下都以
`coded_width=0` 进入 FFmpeg VAAPI config 并被 `min_width=176` 拒绝。
进程私有加 `--demuxer-lavf-probe-info=yes` 后，原始 1080p Simple MP4
完整 300 帧通过：实时显示侧掉 9 帧，`--untimed` 为 0，两腿 decoder
drop 均为 0，VE0/VE2 `+300/+0`，保持 `dmabuf-wayland vaapi[nv12]`。
同一压缩码流无转码 remux 为 AVI、MKV 后均通过 100 帧
`dmabuf-wayland vaapi[nv12]`，VE0 各 `+102`；1080p ASP AVI 也通过，
VE0 `+103`。故 VA 解码和零拷贝路径本身可用，当前边界是 MP4 容器的
客户端初始化时序。证据在 `.qa/mpeg4-mpv-samples-20261209/remote/` 与
`.qa/mpeg4-container-probe-20261209/remote/`。

驱动侧曾把 MPEG4 Simple 的表面最小尺寸试验为 `0x0`。候选越过了 VA
约束检查，但 FFmpeg 随后以 `IMGUTILS: Picture size 0x0 is invalid`
拒绝，未创建 context、surface 或 VE IRQ。源码已撤回，说明需要客户端
延迟 VA frame allocation，不能靠驱动虚报最小尺寸兜底。证据在
`.qa/mpeg4-zero-min-mp4-20261209/`。

720×576 MP4 与同流 MKV remux 在 VA 初始化后均触发
`Error occurred on the display fd`，属于独立的 KWin/PVR 576p 呈现边界。
证据在 `.qa/mpeg4-mpv-option-probe-20261209/remote/` 与
[`linux-aw2511/mpv.md`](../../linux-aw2511/mpv.md)。
最终包的 100 帧目标 mpv 矩阵覆盖 AVC、HEVC Main8/Main10、VP8、VP9 P2、
MJPEG、MPEG‑4 Simple MP4、MPEG‑4 ASP，八项均保持 VAAPI +
`dmabuf-wayland vaapi[nv12]`，decoder drop 为 0。证据在
`.qa/standard-mpv-final-matrix-20261209/remote/`。

## AVC exact UHD 的已归还 IOVA 映射复用（2026-12-09）

精确 `3840×2160` 和 `4096×2304` 的 H.264 解码现在默认复用已归还 IOVA
映射。启用条件继续要求同一 FBM 池、同一 generation、同一 backing、当前
AU 已完成，并且 SDK 与显示队列都已归还。其他 H.264 尺寸和未满足证据链的
surface 沿原路径释放。缓存固定 4 槽，`LIBVA_CEDARC_H264_IOVA_REUSE=0`
仅用于诊断关闭，`LIBVA_CEDARC_H264_IOVA_STATS=1` 仅输出账本。

300 帧 3840×2160 Constrained Baseline 的同包 A/B 使用候选包
`4e4b0feb…`／驱动 `9f92e50c…`、boot `01cc4317…`。每臂预热一次，
随后交错三轮，每轮取最后 150 个输出间隔：

| 路径 | 三轮尾速 | 中位 | 最慢 |
| --- | --- | ---: | ---: |
| 复用关闭 | `38.463／39.058／38.712 fps` | `38.712 fps` | `38.463 fps` |
| 复用开启 | `55.434／52.970／55.722 fps` | `55.434 fps` | `52.970 fps` |

开启臂中位为关闭臂的 **143.194%**。软件解码、关闭复用和开启复用的完整
`framemd5` 均为
`97c237f93e2aa40ff43d8547985f7030f9b447a732051b1d500606ce60e011ac`。
开启臂 IOVA 为 `get=2/free=2/hits=298/free_errors=0`。

最终包 `avc-uhd-iova-reuse-final-20261209.deb` 的 SHA-256 为
`af1af989…`，驱动 SHA-256 为 `8793379f…`，Build ID `a1657eae…`。
boot `ccc078c3…` 上的 stock GStreamer 同客户端交错三轮为：

| 样片 | VA `VAMemory NV12` 中位／最慢 | OMX `DMABuf YV12` 中位／最慢 | VA 差 |
| --- | ---: | ---: | ---: |
| 3840×2160 CB，300 帧 | `52.411／51.141 fps` | `43.724／43.419 fps` | **+19.87%／+17.79%** |
| 4096×2304 High I/P，300 帧 | `48.326／46.758 fps` | `39.439／39.101 fps` | **+22.53%／+19.58%** |

原版 FFmpeg 固定单解码线程与 `-extra_hw_frames 1`，最后 150 帧为
CB `54.978／54.911 fps`、4096 High I/P `46.928／46.908 fps`。

槽位诊断运行 4、8、12、16 槽。4K CB 的 4 槽已命中
`297/300`，8 槽只减少一次 GET，12/16 槽没有进一步改善；4096 High I/P
在四档均为 `get=30/free=30/hits=270`；Main/High B2 也没有稳定收益。
因此固定保留 4 槽，不把单个离群轮转成升槽默认。

boot `74b507b4…` 上用最终包和默认路径复验 7 个功能点：3840 CB、
Main B2、High B2、High 四切片，以及 4096 CB、Main B2、High B2。
完整软件和 VAAPI `hwdownload,format=nv12` 的 `framemd5` 均一致，所有
IOVA 账本 `free_errors=0`。目标 mpv 3840 CB 两腿和 4096 untimed 腿
frame/decoder drop 均为 0；4096 实时腿 decoder drop 0、仅显示侧 drop 1。
四腿均保持 `dmabuf-wayland vaapi[nv12]`，没有 `vaapi-copy`。

修正测试脚本后，性能批次在 boot `ccc078c3…` 从头重跑，板端 harness
rc=0。4 个 warm-up、12 个正式 GStreamer run 和 1 行表头合计 17 行，
全部正式运行 rc=0。

证据在 `.qa/avc-uhd-iova-reuse-ab-20261209/remote/analysis.json`、
`.qa/avc-uhd-iova-slot-curve-20261209/`、
`.qa/avc-uhd-iova-reuse-final-20261209/` 与
`.qa/avc-uhd-final-default-gate-20261209/`。

## Jellyfin HEVC Main10／HDR10 UHD60 的 8bit／10bit 600 帧复核（2026-12-10）

板上三个同族文件均为 3840×2160p60、1797 帧、29.95 秒、约 39.37 Mbps、
`has_b_frames=0`。原版 FFmpeg 使用 VAAPI、单解码线程和
`-extra_hw_frames 1`，每轮 600 帧，取最后 300 帧：

| 文件 | 尾速中位／最慢 | mpv 实时显示侧 drop | decoder drop |
| --- | ---: | ---: | ---: |
| BT.709 Main 8bit | **69.348／69.345 fps** | 228 | 0 |
| BT.709 Main10 | **57.996／57.578 fps** | 474 | 0 |
| BT.2020/PQ HDR10 Main10 | **58.023／58.001 fps** | 483 | 0 |

三条 `--untimed` mpv 均为 frame/decoder drop 0。输出保持
`dmabuf-wayland 3840x2160 vaapi[nv12]`，HDR10 输出保留
`bt.2020-ncl/bt.2020/pq/limited`，没有 `vaapi-copy`。`--untimed`
从首画面到 EOF约50.1／56.3／41.9 fps，显示 Main10 的实时差距同时包含
约3%解码缺口和后续呈现成本。

同源原装 `omxhevcvideodec`（AFBC=1）交错三轮为 8bit
`58.842／58.817 fps`、10bit `58.180／57.078 fps`、HDR10
`57.015／56.502 fps`。VA 相对 OMX 分别是
**+17.85%／+17.90%**、**−0.32%／+0.88%**、
**+1.77%／+2.65%**。两条客户端内存路径不同，只作同源绝对参考；
Main10 的约58 fps上限并非VA独有。

10bit perf 的 IOVA 为 `get=100/free=100/hits=501`。同包
`nDecodeSmoothFrameBufferNum=2/3` A/B 的 IOVA 都是 `100/100/501`，
尾速中位／最慢只提高 **0.17%／0.64%**，因此恢复固定 smooth=2。
原装 OMX 对 HDR10 文件只读审计为 `display=4/smooth=3`、AFBC10bit。
按当前线性 NV12 合同把 VA FBM 对齐为 `4/3` 后，IOVA 仍为
`100/100/501`，三对尾速分别 `−2.96%／−0.61%／−0.33%`，组中位／最慢
**−1.05%／−0.69%**，因此恢复 `display=2/smooth=2`。

证据在 `.qa/hevc-jellyfin-sdr-ffmpeg-tail-20261210/`、
`.qa/hevc-hdr10-ffmpeg-tail-20261210/`、
`.qa/hevc-jellyfin-sdr-mpv-20261210/`、
`.qa/hevc-hdr10-mpv-20261210/`、`.qa/hevc-main10-profile-20261210/`
、`.qa/hevc-main10-smooth3-ab-20261210/`、
`.qa/hevc-main10-omx-vconfig-20261210/` 与
`.qa/hevc-main10-omx-fbm-ab-20261210/`、
`.qa/hevc-jellyfin-omx-tail-20261210/`。

## Jellyfin HEVC 10bit／8bit 当前最终包回归（2026-12-10）

当前 H.264 显示归还最终包 `avc-display-return-reordered-final-20261210.deb`
（`af91b44e…`）／驱动 `097ea8c0…` 在 boot `caeaf310…` 回归两个 BT.709
UHD60 40M 文件。每轮请求600帧，FFmpeg使用单解码线程并取最后300帧，
OMX使用 `omxhevcvideodec`、AFBC=1、DMABuf YV12 的最后300个输出间隔：

| 文件 | VA 中位／最慢 | OMX 中位／最慢 | VA 差 |
| --- | ---: | ---: | ---: |
| Main10 | **57.091／56.877 fps** | **57.258／56.962 fps** | **−0.29%／−0.15%** |
| Main | **69.000／68.880 fps** | **58.489／58.318 fps** | **+17.97%／+18.11%** |

mpv `--untimed` 两路 frame/decoder drop 均为0，首画面到EOF约57.1／63.0
fps。实时交错三轮的显示侧 drop，Main10为 `442／372／348`，Main为
`12／10／10`，decoder drop全为0。六腿均 rc=0，保持
`hwdec-current=vaapi`、`dmabuf-wayland 3840x2160 vaapi[nv12]`，没有
`vaapi-copy`。Main10 两腿 IOVA 为 `101/101/500` 和 `100/100/502`，
`free_errors=0`。批末 `refcnt=0`、VE0/VE2 suspended、无媒体进程。

证据在 `.qa/hevc-jellyfin-final-20261210/`、其 `remote/ffmpeg-summary.tsv`
与 `remote/gst-summary.tsv`，以及
`.qa/hevc-jellyfin-realtime-repeat-20261210/`。

### Jellyfin HEVC HDR10／Main10／Main8 同批复核（2026-12-10）

当前最终包 `af91b44e…`／驱动 `097ea8c0…` 在 boot `caeaf310…` 把三条
3840×2160p60、1797帧、约39.37 Mbps的板上文件放进同一批次。原版FFmpeg
使用VAAPI、`-threads:v 1`、`-extra_hw_frames 1`；原装OMX使用
`omxhevcvideodec`、AFBC=1、DMABuf YV12。每条路径各预热一次，再交错三轮，
每轮600帧并取最后300帧或300个输出间隔：

| 文件 | VA三轮fps | OMX三轮fps | VA中位／最慢差 |
| --- | --- | --- | ---: |
| BT.2020/PQ HDR10 Main10 | `57.223／57.914／57.567` | `56.458／56.747／56.901` | **+1.44%／+1.35%** |
| BT.709 Main10 | `57.206／57.252／57.836` | `57.465／60.178／57.315` | **−0.37%／−0.19%** |
| BT.709 Main8 | `71.303／69.508／69.244` | `58.658／58.504／60.162` | **+18.50%／+18.36%** |

两条Main10仍约57 fps，原装OMX也没有形成稳定的60 fps优势。Main8的VA
服务端尾速明显高于60 fps和OMX。客户端与内存路径不同，只作同源绝对尾速。

mpv `--untimed` 三条均为frame/decoder drop 0，HDR10解码格式和VO都保持
`bt.2020-ncl/bt.2020/pq/limited`，compositor接受并设置HDR color surface。
但首画面到成功结束只有HDR10 **40.609 fps**、Main10 **49.579 fps**、
Main8 **57.061 fps**。实时三轮显示侧drop分别为`488／482／468`、
`479／413／467`、`207／245／212`，decoder drop全0。Main8已有
69.508 fps服务端余量，因此其零drop播放仍低于60不能由VA解码块解释。
HDR10 untimed IOVA为`502/502/99`，Main10为`105/105/496`，说明显示
归还节奏会限制映射复用。现有证据把剩余边界限定到VA表面归还与
dmabuf-wayland/KWin/PVR呈现消费，尚不能单独归责VA export或GPU。

板端stock GStreamer没有注册`vah265dec`，无法补同客户端VAMemory隔离；
`--vo=null`会拒绝创建VA device并回退软件解码，已作为无效探针剔除。
12个mpv腿和18个正式解码运行均rc=0，VE2不变；批末`refcnt=0`、
VE0/VE2 suspended、无媒体进程。证据在
`.qa/hevc-jellyfin-threeway-current-20261210/`与
`.qa/hevc-jellyfin-boundary-isolation-current-20261210/`。

Main10 I/P 的剩余IOVA重建另行做了11/12/16/32空闲映射上限审计。四档
600帧账本全部为 `get=100/free=100/hits=501/free_errors=0`，尾速都在
`56.8–57.2 fps`。拒绝原因固定为 `disp_ret=98`、`failed_dropidle=2`，
说明cache容量不是限制。候选在HEVC `ReturnPicture()` 前定位显示slot并
补充display-return，没有增加可用证据，IOVA和600帧framemd5完全相同，
已撤回。随后在`ReturnPicture()`期间置位审计标志，让SDK的
`picture_returned`回调尝试记录显示归还，600帧仍为`100/100/501`，
`display_put_returns=0`，同样撤回。证据在
`.qa/hevc-main10-idle-limit-20261210/`、
`.qa/hevc-ip-display-return-ab-20261210/` 与
`.qa/hevc-ip-return-audit-smoke-20261210/`。

另验证I/P单picture分支是否漏排更早显示picture。候选
`b6580848…`／驱动`2fabb3b6…`通过48/48 host测试，但板上120帧为
`HEVC display drain: batches=0 outputs=0 extra=0 invalid=0`，说明该
Main10文件实际进入已有B/重排显示排空路径。缺失归还对应从未进入显示
队列的参考picture，不能安全复用。候选源码和测试已撤回，主树重构建包
恢复为`af91b44e…`。证据在`.qa/hevc-display-drain-ab-20261210/`。

当前正式包的七码流标准 FFmpeg 矩阵覆盖 AVC、HEVC Main8、HEVC Main10 I/P、
VP8、MJPEG、VP9 P2 和 MPEG-4，每项120帧，共 **840/840** 帧参考哈希
匹配。所有运行 rc=0，VE2 不变，最终 `refcnt=0`、两引擎 suspended。
证据在 `.qa/current-codec-matrix-final-20261210/`。

当前正式包的八条标准 mpv 零拷贝矩阵同样通过。AVC、HEVC Main8/Main10、
VP8、VP9 P2、MJPEG、MPEG-4 Simple/ASP 均保持
`hwdec-current=vaapi`、`current-vo=dmabuf-wayland` 和
`vaapi[nv12]`，decoder drop 全为0。证据在
`.qa/standard-mpv-final-current-20261210/`。

## H.264 1080p 多 picture 显示归还（2026-12-10）

三 B 重排长片中，SDK 显示队列返回的 picture 常对应较早的重排帧。
旧路径只按当前 selected surface 记录 display return，600 帧仅记录
127 次显示归还，IOVA 为 `get=474/free=474/hits=126`。

新实现于成功 `put` 前定位 picture 对应 slot，`put` 成功后标记该 slot
的显示归还，并保留原 selected-frame 回退。额外标记只用于
`≤1920×1088` H.264，exact UHD 继续使用原语义。

| 样片 | baseline | candidate | candidate 提升 |
| --- | ---: | ---: | ---: |
| 150帧1080p60短片 | `108.228 fps` | `118.135 fps` | **+9.15%** |
| 600帧三B长片 | `93.214／92.801 fps` | `104.488／104.294 fps` | **+12.10%／+12.39%** |

短片对同 boot OMX 为 `119.349／119.242` 对
`123.393／121.507 fps`，低 **3.28%／1.87%**。长片对 OMX
`114.698／113.393 fps` 的差距由约 18% 缩到
**7.81%／7.82%**。长片 IOVA 降为
`get=298/free=298/hits=302`，600/600 完整 `framemd5` 相同。

exact UHD 三轮 A/B 为 CB `+0.30%`、4096 High I/P `−0.15%`，
均在噪声内；7个功能点和4腿mpv通过。更新后的 4/8/12/16 槽
IOVA完全一致，默认继续4槽。目标1080p mpv 150帧实时与
`--untimed`的decoder/frame drop均为0。

证据在 `.qa/avc-display-return-reordered-ab-20261210/`、
`.qa/avc-display-return-short-ab-20261210/`、
`.qa/avc-display-return-short-va-omx-20261210/`、
`.qa/avc-display-return-final-va-omx-20261210/`、
`.qa/avc-display-return-uhd-ab-20261210/`、
`.qa/avc-display-return-slot-curve-20261210/`、
`.qa/avc-display-return-final-gate-20261210/` 与
`.qa/avc-display-return-mpv-1080p-20261210/`。

## HEVC Main10 A1 参数集缓存与 4K60+10%（2026-12-11）

`0.1.0-44` 在 reordered UHD Main10 A1 路径缓存最近一次成功提交的
VPS/SPS/PPS 前缀。缓存键包含所有影响参数集序列化的字段，命中时仍逐 AU
校验 VA 图片、slice、RPS、引用、生效 IQ 和整个 VCL，只更新 VCL 的
四字节长度。缓存随 VA context 生命周期释放。

`perf` 中驱动自占用从 Main10/HDR10 的 `10.57%/8.95%` 降到
`5.97%/5.15%`，`scaling_matrix` 和 `parameter_sets` 退出热点表。
120 帧缓存统计为 `hits=120/misses=1`，IOVA
`get=3/free=3/hits=118`。Main10/HDR10 120 帧原始 NV12
framemd5 SHA 分别为 `d50cb730…`、`2fcfe5a3…`，与 v43 相同；
Main8 120 帧回归通过。

A733 CPU 6/7 最大 2.002 GHz，CPU 0–5 最大 1.794 GHz。Jellyfin
Main10/HDR10 默认调度约 63–65 fps，`taskset -c 6-7` 后 v43 三对
中位／最慢为 Main10 `67.758/67.576 fps`、HDR10
`68.197/68.107 fps`。v44 候选为 Main10 `68.059/68.058 fps`、
HDR10 `68.478/67.742 fps`。最终 `0.1.0-44` 包单轮复验为
Main10 **69.451 fps**、HDR10 **67.830 fps**，均达到
`60 × 1.10 = 66 fps`。

最终 stock mpv 选择保持：

```sh
taskset -c 6-7 mpv --profile=fast --hwdec=vaapi --vo=dmabuf-wayland INPUT
```

600 帧 untimed 的 decoder/frame drop 均为 0，无 `vaapi-copy`。
实时腿 decoder drop 为 0，显示侧 drop 为 Main10 `129`、HDR10
`414`，仍归 KWin/PVR 呈现链。证据在
`.qa/hevc-main10-ps-cache-ab-20261211/`、
`.qa/hevc-main10-cache-affinity-ab-20261211/`、
`.qa/hevc-main10-affinity-mpv-20261211/` 与
`.qa/hevc-ps-cache-final-gate-20261211/`。
