# libva-cedarc

[![Build & Release](https://github.com/CodeChenL/libva-cedarc/actions/workflows/release.yaml/badge.svg)](https://github.com/CodeChenL/libva-cedarc/actions/workflows/release.yaml)

A733 / Cubie A7A 的纯 Rust VA-API 后端，使用设备已有的 CedarC 2.0 用户态库。
解码直接写线性 NV12 DMA-BUF，支持经验证布局的 PRIME2 导入、导出与表面复用。
项目开发、板测和分发规范统一见 [AGENTS.md](AGENTS.md)。

同源解码实测和复测命令见 [OMX 与 GStreamer VA-API 对比表](docs/OMX-DECODE-TARGETS.md)。
发行版 GstVA 默认按 VA 厂商字符串筛选驱动；使用 CedarC 时须设置进程私有
`GST_VA_ALL_DRIVERS=1`。设置后 `vah264dec`、`vajpegdec`、`vavp8dec`、`vavp9dec`
和 `vah265dec` 等元素可用，复测证据见同一对照表。
`vah264enc`／`vajpegenc` 虽会注册，其默认请求仍超出当前厂商编码能力；标准编码使用
原版 FFmpeg 已验路径。
另有[影响 VA-API 达标的性能与接口问题](docs/ALLWINNER-PERFORMANCE.md)。
另见[v56 与 v57 实板回归](docs/HIL-MATRIX.md)、[芯片手册辅助规格](docs/A733-SPEC-PERFORMANCE.md)
和[各 profile 的实现范围](docs/CAPABILITIES.md)。

## 编译与使用

需要 Rust、GNU 工具链、bindgen CLI、libva 2.22/libdrm 开发头、匹配版本的 CedarC SDK 头和库。
构建由 GNU Make 管理；Cargo 离线编译 Rust 静态库。

```sh
make -j all
export LIBVA_DRIVER_NAME=cedarc_rs
export LIBVA_DRIVERS_PATH="$PWD/build/rust"
ffmpeg -nostdin -xerror -hwaccel vaapi -hwaccel_device /dev/dri/renderD128 \
  -hwaccel_output_format vaapi -i input.mp4 -map 0:v:0 -an -sn \
  -fps_mode passthrough -c:v wrapped_avframe -f null -
```

上面的原版 FFmpeg 使用 VA 帧直接输出到 `null`，不含独立 PRIME 消费、像素读回或显示。
驱动从自身同目录查找 FBM anchor，按可用接口自动选择已验的解码子集；不需要逐个 codec 设置环境变量，也不要求厂商 `.so` 与板测版本逐字节相同。
匹配 SDK 的布局、实验入口和诊断开关见[构建说明](docs/rust.md#构建和选择)。
交叉构建参数、Rust/原生边界见[构建说明](docs/rust.md)。
在项目开发容器内运行 `make test deb` 可复现 CI 的离线回归和 Debian arm64 打包，见[打包与发布说明](docs/DEBIAN.md)。

固定 VP9 Profile 2 UHD60 IVF 的已验配置在 `-i` 前加 `-nofind_stream_info -threads:v 1`。
完整工况与 `0.1.0-11` 的吞吐见[输入线程对照](docs/OMX-DECODE-HISTORY.md#vp9-p2-的实际提交与输入解码线程)。

H.264 精确 3840×2160 的 Baseline、Constrained Baseline、Main 和 High
已开放。CB/Main/High 用原版 FFmpeg 验 72/72 硬软逐帧一致；pure Baseline
由 stock GStreamer 完成 72 帧全像素 SHA。原版 FFmpeg/mpv 的 profile 66
hardware 表不会发出 Baseline VA 请求。精确 UHD 已默认复用已归还的 IOVA
映射，空闲缓存最终默认 8 槽。300 帧 4K30 CB 的同包 A/B 由
`38.712／38.463 fps` 提高到 `55.434／52.970 fps`，中位为关闭时的
**143.19%**，软件、关闭和开启三份 `framemd5` 相同。最终同客户端三轮中，
CB 为 VA `52.411／51.141 fps` 对 OMX `43.724／43.419 fps`，VA 领先
**19.87%／17.79%**。UHD Main/High B2 与 High 四切片已经通过完整硬软
`framemd5` 与 PTS。其它4096宽高、High10、更多 slice 数和 PRIME2 输入
仍不在已验范围。硬件最大值 `4096×2304@30` 也已在关闭自动缩放时通过
CB、Main B2、High B2。其 300 帧 High I/P 最终尾速为 VA
`48.326／46.758 fps` 对 OMX `39.439／39.101 fps`，VA 领先
**22.53%／19.58%**。最终默认路径与播放证据见
[H.264 UHD 复用](.qa/avc-uhd-iova-reuse-final-20261209/README.md)和
[最终包门禁](.qa/avc-uhd-final-default-gate-20261209/README.md)。

VP9 Profile 0 已覆盖 1920×1080p60 和精确 3840×2160 两档，限于 8-bit、
单 tile、非 frame-parallel 的已验样片。精确 UHD60 的 600 帧完整硬软
`framemd5` 相同，默认映射复用的尾速为 `77.533／77.084 fps`。620 个 AU
只执行 `26` 次 IOVA GET/FREE，命中 `594` 次且释放错误为 0。同源原装
OMX AFBC YV12 的绝对尾速为 `59.913／59.779 fps`。目标 mpv
的 `--untimed` 为零 drop，实时 decoder drop 为 0、显示侧 drop 为 112，
其余 KWin/PVR 呈现问题记录在 `linux-aw2511/mpv.md`。stock `vavp9dec`
对测试 IVF 仍在 `ivfparse` 阶段不协商，因此没有 VA/OMX 同客户端尾速。
证据见 [VP9 P0 UHD](.qa/vp9-p0-iova-reuse-final-20261209/README.md)
与 [OMX 参考](.qa/vp9-p0-omx-reference-20261209/README.md)。

### KDE Wayland 硬件解码播放

直接使用 VA 解码表面和 Wayland DMA-BUF 的目标命令如下：

```sh
XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-0 \
LIBVA_DRIVER_NAME=cedarc_rs \
taskset -c 6-7 \
mpv --hwdec=vaapi --vo=dmabuf-wayland --profile=fast INPUT
```

A733 的 CPU 6/7 为 2.002 GHz，CPU 0–5 为 1.794 GHz。HEVC Main10
4K60 尾速在默认调度下约 63–65 fps，限制到 CPU 6/7 后最终
`0.1.0-44` 包的 Main10/HDR10 为 `69.451/67.830 fps`，达到
`4K60 + 10%` 门槛。若只验证功能可省略 `taskset`，性能验收不要省略。

mpv 的默认 `hwdec-codecs` 白名单不含 MJPEG。播放 MJPEG 时需在同一进程
额外指定：

```sh
mpv --hwdec=vaapi --hwdec-codecs=mjpeg --vo=dmabuf-wayland --profile=fast INPUT
```

MPEG‑4 原始 MP4 需要让 mpv 先完成 stream-info 解析，播放时额外指定：

```sh
mpv --hwdec=vaapi --hwdec-codecs=mpeg4 --demuxer-lavf-probe-info=yes \
  --vo=dmabuf-wayland --profile=fast INPUT.mp4
```

1080p Simple Profile MP4 已在该路径完成 300 帧硬件播放。`--untimed`
的 decoder/frame drop 均为 0，实时腿 decoder drop 为 0、显示侧掉 9 帧。

当前物理 KWin Wayland 会话已通过该路径接收 VA 导出的单对象线性 NV12
DMA-BUF。AVC 1080p60、HEVC Main8 UHD60 和 HEVC Main10 UHD60 各播放
120 帧，均保持 `Using hardware decoding (vaapi)` 与
`VO: [dmabuf-wayland] ... vaapi[nv12]`，没有协议 7 或 `vaapi-copy` 回退。
最终包的 100 帧统一矩阵另覆盖 VP8、VP9 P2、MJPEG、MPEG‑4 Simple MP4
和 MPEG‑4 ASP，八项均 rc=0、decoder drop 0、VE0 按帧增长。
HEVC surface 在 `vaDestroyContext` 后仍可标准导出，播放收尾也不会再报
`vaExportSurfaceHandle()` 错误。

独立于 VA-API 的 KWin DMA-BUF demo 在同一物理会话确认，4K 单对象双平面
线性 NV12 可以 120/120 帧持续呈现，presentation 间隔中位 16646 µs、
p95 16765 µs，结果 `PASS`；4K ARGB 对照只有 14.719 fps。该结果证明
当前 KWin/PVR 的 NV12 导入和呈现路径本身可达 60 Hz，但没有把 mpv VO
排队和 VA surface 生命周期纳入 demo，因此实时 mpv 的剩余显示丢弃仍按
KWin/PVR 呈现消费链记录，不扩大为“所有 NV12 呈现都正常”。

旧4槽路径在 KWin 会话的 UHD60 HEVC 实时显示曾出现掉帧。该历史批次三对
600 帧对照中，
FFmpeg 尾速为默认线程中位／最慢 `52.562／52.519 fps`，`-threads:v 1`
为 `71.541／69.862 fps`。把 mpv 的 `vd-lavc-threads` 设为 `1` 后，
显示侧掉帧仍为 `391／407／488`，默认臂为 `473／443／421`，没有稳定收益。
两条 mpv 路径的
`decoder-frame-drop-count` 都是 0，`--untimed` 也仍约 `49～53 fps`。
目标播放命令保持默认线程，单线程仅用于 microbenchmark／诊断。本轮只判定
尾速，11槽正式包另通过120帧 `--untimed` 零拷贝 smoke，decoder/frame drop
均为0。KWin/PVR 呈现历史证据见
[`linux-aw2511/mpv.md`](../linux-aw2511/mpv.md)。

Main10 I/P 11槽最终包的旧120帧样片服务端尾速为
`64.348／63.374 fps`，但 2026-12-10 对板上同族 Jellyfin 600帧文件复核时，
BT.709 10bit 与 HDR10 Main10 的 FFmpeg 尾速分别只有
`57.996／57.578 fps` 和 `58.023／58.001 fps`，同参数 8bit Main 为
`69.348／69.345 fps`。三条 mpv 实时显示侧 drop 分别为 474／228／483，
decoder drop 均为0。同源原装 OMX AFBC 为 8bit
`58.842／58.817 fps`、10bit `58.180／57.078 fps`、HDR10
`57.015／56.502 fps`。VA相对OMX分别为
**+17.85%／+17.90%**、**−0.32%／+0.88%**、
**+1.77%／+2.65%**，所以Main10约58 fps上限并非VA独有，实时播放仍叠加
dmabuf-wayland呈现成本。证据在
`.qa/hevc-jellyfin-sdr-ffmpeg-tail-20261210/remote/`、
`.qa/hevc-hdr10-ffmpeg-tail-20261210/remote/` 与
`.qa/hevc-jellyfin-sdr-mpv-20261210/remote/`、
`.qa/hevc-jellyfin-omx-tail-20261210/remote/`。

当前 H.264 显示归还最终包 `af91b44e…`／驱动 `097ea8c0…` 在 boot
`caeaf310…` 对同样的 BT.709 10bit／8bit 文件做了600帧回归。VA 最后300帧
尾速为 **10bit `57.091／56.877 fps`、8bit `69.000／68.880 fps`**；
同 boot 原装 OMX AFBC 为 `57.258／56.962 fps` 与
`58.489／58.318 fps`。VA 相对 OMX 分别为 **−0.29%／−0.15%** 和
**+17.97%／+18.11%**。两条 `--untimed` mpv 的 frame/decoder drop 均为0，
首画面到EOF约57.1／63.0 fps。实时交错三轮的显示侧 drop，10bit为
**442／372／348**、8bit为**12／10／10**，decoder drop全为0；六腿都保持
`dmabuf-wayland 3840x2160 vaapi[nv12]`。证据在
`.qa/hevc-jellyfin-final-20261210/`与
`.qa/hevc-jellyfin-realtime-repeat-20261210/`。

同一正式包随后在 boot `caeaf310…` 对 HDR10、BT.709 Main10、BT.709
Main8 三条片做了同批三文件复测。FFmpeg/OMX 各做9个正式600帧运行，
mpv另做3个 `--untimed` 和9个实时600帧运行：

| 文件 | VA 中位／最慢 | OMX 中位／最慢 | VA 差 | 实时三轮显示侧 drop |
| --- | ---: | ---: | ---: | --- |
| HDR10 Main10 | **57.567／57.223 fps** | **56.747／56.458 fps** | **+1.44%／+1.35%** | `488／482／468` |
| Main10 | **57.252／57.206 fps** | **57.465／57.315 fps** | **−0.37%／−0.19%** | `479／413／467` |
| Main8 | **69.508／69.244 fps** | **58.658／58.504 fps** | **+18.50%／+18.36%** | `207／245／212` |

12腿mpv均保持VAAPI、`dmabuf-wayland 3840x2160 vaapi[nv12]`、
decoder drop 0，HDR10元数据完整到达compositor。`--untimed`均无
frame/decoder drop，但首画面到成功结束只有HDR10 `40.609 fps`、
Main10 `49.579 fps`、Main8 `57.061 fps`。Main8已有69.508 fps的VA
解码余量，说明剩余损失位于解码后的表面归还和dmabuf-wayland/KWin/PVR
呈现消费。HDR10的IOVA为`502/502/99`，Main10为`105/105/496`，
说明呈现侧归还节奏会反过来影响驱动映射复用。板上stock GStreamer未注册
`vah265dec`，无法补同客户端VAMemory隔离；`--vo=null`会回退软件解码，
已剔除。证据在 `.qa/hevc-jellyfin-threeway-current-20261210/` 与
`.qa/hevc-jellyfin-boundary-isolation-current-20261210/`。
Main10 I/P 的11/12/16/32空闲映射上限审计都保持
`get=100/free=100/hits=501`，尾速在`56.8–57.2 fps`。98次拒绝缺少
display-return，2次来自失败/丢弃状态。补充HEVC显示slot标记的候选未改变
IOVA，600帧framemd5与基线相同，已撤回。`ReturnPicture()`期间回调审计
也得到`display_put_returns=0`，没有增加归还证据。证据在
`.qa/hevc-main10-idle-limit-20261210/`与
`.qa/hevc-ip-display-return-ab-20261210/`。
同一正式包继续复验 HEVC Main8 第二个独立 IDR 的忙碌目标延后绑定。120 帧
`-threads:v 1 -extra_hw_frames 1` 路线 rc=0，尾窗 **69.342 fps**，
VE0/VE2 `+120/+0`，Main8 IOVA 为 `4/4/116`，120/120 可见 NV12 SHA-256
与软件和原装 OMX 参考一致。证据在
`.qa/hevc-main8-p1-current-20261210/`。
2026-12-10 的包另通过标准 FFmpeg 七码流矩阵，AVC、HEVC Main8、HEVC Main10
I/P、VP8、MJPEG、VP9 P2 和 MPEG-4 合计 **840/840** 帧参考哈希匹配。
证据在 `.qa/current-codec-matrix-final-20261210/`。
同一正式包通过八条标准 mpv 零拷贝矩阵，AVC、HEVC Main8/Main10、VP8、
VP9 P2、MJPEG、MPEG-4 Simple/ASP 均保持 `vaapi` 和
`dmabuf-wayland vaapi[nv12]`，decoder drop 全为0。证据在
`.qa/standard-mpv-final-current-20261210/`。

性能判断只使用 GStreamer native-memory 和 FFmpeg 的固定尾部窗口，
初始化与 teardown 不进入分母。GStreamer 对 1080p AVC 取最后 75 个间隔，
UHD AVC 取最后 150 个，
HEVC/VP8 取最后 300 个，MJPEG 取最后 150 个；FFmpeg 取最后 300 帧。
同客户端最终尾速中，VA 相对 OMX 的中位／最慢差为 AVC 1080p
`+0.046%／−0.392%`、AVC CB UHD30 `+19.87%／+17.79%`、
AVC High 4096×2304 `+22.53%／+19.58%`、
HEVC Main8 `+23.30%／+23.44%`、VP8 当前正式包 `+5.04%／+5.95%`、
MJPEG 当前最终包 `−23.75%／−23.84%`（boot
`08c5fde8…` 历史为 `−11.89%／−9.88%`）。AVC 1080p、VP8、MJPEG 和 HEVC Main8 的
VA 尾速都超过 60 fps；AVC CB UHD30 与 4096 High I/P
的最慢轮分别为 `51.141／46.758 fps`，覆盖 30 fps 源率。
1080p AVC 的新“selected + 额外重排 picture”显示归还标记把短片
baseline `108.228` 提高到 `118.135 fps`，中位／最慢
**+9.15%／+8.83%**，IOVA `56/56/94→9/9/141`。600帧三B长片由
`93.214／92.801` 提高到 `104.488／104.294 fps`，中位／最慢
**+12.10%／+12.39%**，IOVA `474/474/126→173/173/427`。短片对最终同boot
OMX为VA `122.055／120.897 fps`、OMX `121.999／121.373 fps`；
VA中位高`0.046%`、最慢轮只低`0.392%`。旧 OMX
`123.393／121.507 fps` 对 VA `119.349／119.242 fps` 仅作历史，长片对OMX
`114.698／113.393 fps` 的旧候选结果仅保留作历史。最终默认采集
quiescent显示归还并采用8槽后，同一长片VA为
`114.624／114.566 fps`，OMX为`115.656／110.795 fps`；VA中位仅低
**0.89%**，最慢轮高**3.40%**。IOVA为`8/8/592`。
exact UHD采用同一8槽上限，600帧和4K High B2的默认、4槽与软件
`framemd5`均一致；mpv 1080p两腿decoder drop均为0。最终包perf中项目
驱动self合计约2.18%、最大单点0.31%，新增查找没有形成新热点。
MJPEG 当前 boot 的 VA/OMX 为 `72.699／72.380` 对
`95.346／95.041 fps`。旧包/当前包同 boot A/B 的逐对中位为 `−0.25%`、
最慢轮 `+0.37%`，没有当前包回归。当前 final 包的 stock 999 Hz profile
为1554样本、丢失0，`gst_jpeg_parse` self **55.65%**、项目驱动 self
仅 **1.63%**，最大驱动单点0.16%。JPEG marker 扫描已改用 `memchr`，尾速 A/B 为组中位
**+15.91%**、逐对中位
**+10.30%**、最慢轮 **+6.01%**。当前证据在
`.qa/mjpeg-current-final-20261210/`、`.qa/mjpeg-package-ab-20261210/`
与 `.qa/mjpeg-current-perf-20261210/`。H.264 Annex B 的零字节搜索也改用
有界 `memchr(0x00)`，8 对 4K CB 尾速把组中位／最慢提高
**3.19%／4.40%**，1080p 三对未退化；4K profile 中项目驱动 self 由
28.80% 降到 4.40%。UHD length4 虽在 CB/Main/High 功能通过，但没有稳定
尾速或 instructions 收益，默认仍使用 Annex B。最终阶段 trace 中，AVC 的单 AU 中位
8.161 ms 里有 **7.579 ms** 在同步 SDK `DecodeVideoStream` 内，VP8
7.230 ms 里有 **6.567 ms**，MJPEG 8.748 ms 里有 **8.156 ms**，另有
约 5.46 ms 位于公共 VA 调用之外。HEVC Main8 的 SDK 解码中位
**11.414 ms**，尾窗 60 帧中 33 帧重新映射，新映射约 4.409 ms、归还
约 2.310 ms。诊断候选把 Main8 空闲映射上限从 4 临时改为 11 后，三轮
尾速 **54.091→69.580 fps（+29.05%）**、最慢轮 **53.916→69.481 fps**，
120 帧和600帧像素与 PTS 完全相同。槽位曲线显示 GStreamer native-memory
在8槽饱和，FFmpeg hwdownload 仍从11槽获益，因此正式默认采用11槽。
正式包与同boot OMX 交错三对的 VA 中位／最慢为
**69.610／69.481 fps**，OMX 为 **56.455／56.288 fps**。细轮询没有
足够收益。VP8 则在8槽达到边际点，4→8槽尾速中位／最慢提升
**9.41%／9.77%**，IOVA 从 `204/204/396` 降为 `7/7/593`，因此普通构建
默认保留8个已归还映射。H.264 quiescent显示归还证据现在默认采集；
600帧三B长片从4槽的 `107.565／106.792 fps` 提高到8槽的
`115.249／114.822 fps`，IOVA 从 `144/144/456` 降为
`8/8/592`。11/12/16/32槽没有继续减少IOVA或稳定提高尾速，因此H.264
最终默认保留8个已归还映射；`LIBVA_CEDARC_H264_IDLE_SLOTS` 只用于
`1..=32`的诊断覆盖。
Main8 的11槽是当前客户端的完整表面池，
HEVC Main10 I/P 4→11槽的同boot三对尾速中位／最慢由
**48.095／47.071** 提高到 **64.348／63.374 fps**，因此该路径也默认保留
11槽；该120帧样片取最后60个输出间隔。A1 重排 Main10 的600帧片按最后
300帧计时，4→11槽中位／最慢由 **41.234／40.844** 提高到
**53.050／52.839 fps（+28.66%／+29.37%）**，IOVA 由
`392/392/208` 降为 `41/41/559`，600/600像素、PTS和自然 EOF通过，
因此重排路径也默认保留11槽。该 A1 重排批次包为
`hevc-reordered-idle11-final-20261209.deb`，SHA-256 `4e78daea…`。
目标 mpv 的 `--untimed` 120帧无 drop；实时腿 decoder drop为0、
显示侧 drop为85，仍属 KWin/PVR 呈现消费链。
FFmpeg `-extra_hw_frames 4/8/16` 各两轮的IOVA均保持 `41/41/559`，
未扩大当前动态FBM池。
正式包的相位诊断尾窗中，VE等待占70.52%，SDK整体占73.53%，
IOVA GET/FREE合计仅1.32%，说明11槽已基本消除映射瓶颈。
内部槽位扫描保留到32，不是硬件硬上限。2026-12-10的Main10诊断进一步
实测smooth `2/3/4/6` 可形成 **11/12/13/15面**；smooth3对2的六轮
untimed逐对中位只提高 `1.496%`，实时drop也没有一致改善，因此默认继续
smooth2并保留11个空闲映射，诊断代码已撤回。证据在
`.qa/hevc-smooth-slots-display-20261210/`。
stock GstVA 当前没有 MPEG‑4 decoder
元素，该行继续使用原版 FFmpeg 口径。完整尾速矩阵见
[`docs/ALLWINNER-PERFORMANCE.md`](docs/ALLWINNER-PERFORMANCE.md#当前-vaomx-尾速)。

较早的 KWin 会话曾把 PVR 的 `external_only` NV12 拆成 R8/GR88
并失败，历史证据在 `.qa/playback-dmabuf-fast-20261208/`。该限制已不能用于
描述当前会话。`vaapi-copy` 仍作为次要兼容路径保留，但它不属于零拷贝主路径。

### 软件帧上传后编码（可选）

从软件帧输入时，原版 FFmpeg 可用 `format=nv12,hwupload`。在匹配编码库且用户可访问 VE2
时，驱动自动上报 AVC Baseline、Constrained Baseline、Main、High 和 JPEG Baseline。VE2 有 IOMMU 时，FFmpeg
通过标准 VA 派生图像把帧直接写入 system DMA-BUF；system 分配失败或无
IOMMU 时回退受支持的 CMA heap。该路径无需设置编码或上传开关。
输入布局和编码限制见[编码矩阵](docs/ENCODE-TARGETS.md#验收口径)。

```sh
LIBVA_DRIVER_NAME=cedarc_rs LIBVA_DRIVERS_PATH="$PWD/build/rust" \
ffmpeg -nostdin -vaapi_device /dev/dri/renderD128 -i input.mp4 -map 0:v:0 -an \
  -vf 'format=nv12,hwupload' -c:v mjpeg_vaapi -global_quality 50 -f mjpeg output.mjpg
```

这是 MJPEG Q50 的软件上传用法，不是零拷贝。已用原版 FFmpeg 实板验证 320×256 的
60 帧 Q50 正例，核对实际量化表及全帧严格软解；不外推其他尺寸、质量或吞吐。
AVC High `h264_vaapi` 的 720p 与 1080p 软件上传也已通过 [同类功能验收](docs/ENCODE-TARGETS.md)。
AVC Baseline／Constrained Baseline／Main 现由标准 `h264_vaapi` 自动使用。
`0.1.0-17` 在 1920×1088 context 加 1920×1080 已完成上传的工况上，
三个 profile 各 60/60 帧通过严格软解，VE2 `+180`、`CmaFree` 不变。
`h264_vaapi` 没有 `baseline` 选项名，纯 Baseline 请求使用数值 `66`，
Constrained Baseline 使用 `578`。当前 SDK 对 `66` 输出 Constrained Baseline，
该码流仍满足所请求的 Baseline profile。
HEVC Main `EncSlice` 现已默认上报。`0.1.0-56` 用未修改的 stock
FFmpeg 编码 1920×1080、30 fps、60 帧，rc=0、输出 238986 B、
60/60 严格软解，实际为 Main L4、GOP30、2 组
VPS/SPS/PPS、2 IDR 和 58 P，VE2 `+60`。每个进程首次接受需要 SDK
替换参数的 HEVC 请求时，驱动会打印一次兼容性警告。
生成文件再由 stock mpv 软件解码、`vo=gpu` 实际播放 60 帧，rc=0。
当前 HEVC 硬件解码只开放 4K 尺寸，因此这个 1080p 产物没有使用硬件解码。

当前 SDK 不兑现 stock 请求的三项参数：strong-intra 请求 0／实际 1、
picture QP 请求 30／实际 26、CU-QP-depth 请求 2／实际 1。这三项是本机
CedarC SDK 的已知偏差，码流可正常播放；驱动只接受这组已实测替换，
其他 QP、slice 和编码工具请求仍拒绝。跨 slice loop-filter 请求与 SDK
实际输出均为 1，并由 packet gate 强制相等。
3840×2160 High L5.1 的已验配置使用 30 fps、GOP30、单片 I/P、请求 CBR 8 Mbps 和 `-async_depth 1`。
完整命令和实测见 [AVC High UHD 软件上传](docs/ENCODE-TARGETS.md#原版-ffmpeg-软件上传avc-high-uhd-l51)。
3840×2160 MJPEG Q50 软件上传同样不需 UHD 开关，配合 `-async_depth 1`。
见 [MJPEG UHD 实测](docs/ENCODE-TARGETS.md#原版-ffmpeg-软件上传-mjpeg-uhd-q50)。
已有合规 CMA DMA-BUF 的生产者仍应使用原 PRIME2 直导，不用 `hwupload`。

### HEVC Main10 的可选唤醒构建

这是独立的 opt-in 构建；适用码流和资源约束见 [AGENTS.md](AGENTS.md#解码与缓冲区)。
`CEDAR_LIBRARY_DIR` 是匹配的九库 SDK；交叉编译时，`WAKE_RUNTIME_DIR` 必须指向
板上该 SDK 的实际绝对路径（板上原生构建可省略）。私有运行库目录必须是只含
九个普通库文件的扁平目录，不能使用 packaged 的 `hevc-matched` 符号链接集合，
也不能直接指向包含大量其它条目的 `/usr/lib/aarch64-linux-gnu`。

```sh
sdk=/absolute/path/to/matched-cedarc-sdk
make -f Makefile -f mk/sbm-wakeup.mk BUILD=.qa/hevc-wakeup \
  CEDAR_LIBRARY_DIR="$sdk" rust-hevc-wakeup
export LIBVA_DRIVER_NAME=cedarc_rs LIBVA_DRIVERS_PATH="$PWD/.qa/hevc-wakeup/rust"
export CC_CEDAR_HEVC_RUNTIME_DIR="$sdk"
ffmpeg -nostdin -hwaccel vaapi -hwaccel_device /dev/dri/renderD128 \
  -hwaccel_output_format vaapi -extra_hw_frames 1 -i input.mp4 -map 0:v:0 \
  -an -sn -threads 1 -filter_threads 1 -fps_mode passthrough -c:v wrapped_avframe -f null -
```

同一 matched H265 anchor 内的 wake generation 是进程级资源。多个同时活动的
HEVC Main8／Main10 context 存在时会暂时关闭唤醒，最后一个共存 context 退出后
唯一 owner 可恢复。正常 context close 会释放 owner，之后的 context 可以重新
取得所有权。当前 120 帧 I/P 烟测中 `armed=118`、`claimed=111`、
`extra=111`，VE0 `+120`、VE2 不变。

## 仓库布局

| 目录 | 内容 |
|---|---|
| `src/` | Rust 码流转译、VA、DMA-BUF、运行库装载及 CedarC 资源管理 |
| `native/`、`native/ffi/` | bindgen 的 ABI 头文件和链接符号表，无 C 实现 |
| `mk/`、`tools/` | Make 构建规则和只读 ABI 校验工具 |
| `tests/`、`docs/` | 离线回归、ABI 测试夹具、实机矩阵和接口边界 |
| `archive/c-reference/` | [已退役 C 对照版的可恢复源码快照](archive/c-reference/README.md)，不参与编译 |
| `archive/pre-pure-rust/` | [迁移前源码、替换的测试与历史客户端](archive/pre-pure-rust/README.md)，不参与编译 |

`make rust-check` 运行离线回归。共享 split-10 路径另跑
`make rust-check-vp9-p2`，本地 A1 样片存在时再跑
`make rust-check-hevc-a1`。`make deb` 在构建结束后自动检查最终驱动和七个
anchor；已有包可单独执行 `make deb-audit DEB=path/to/libva-cedarc_*.deb`。
另见[五项解码快速 HIL](docs/OMX-DECODE-HISTORY.md#纯-rust-快速-hil原版-ffmpeg无读回)
和[第三方来源](docs/THIRD_PARTY.md)。
