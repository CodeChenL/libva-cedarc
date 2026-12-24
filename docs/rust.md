# Rust 驱动（libva 2.22、Linux/AArch64）

生产实现和 ABI 的通用规则见 [AGENTS.md](../AGENTS.md#实现与-abi)。
解码面向 A733 Debian CedarC ABI：构建时按目标 SDK 头检查 `VideoPicture` 为 `0x140` 字节、
`VConfig` 为 `0xe0` 字节。部署者应提供与头文件 ABI 兼容的库；驱动不靠 SHA 推断兼容性，
也不能仅通过符号存在判断任意第三方库的结构体布局。编码器使用独立的绑定。

## 构建和选择

在有匹配 VA/CedarC 开发头和库及 `bindgen` CLI（验证版本 0.72.1）的
arm64 Linux 开发环境中：

```sh
make rust
export LIBVA_DRIVER_NAME=cedarc_rs LIBVA_DRIVERS_PATH="$PWD/build/rust"
```

驱动门禁 `make rust-check-submit` 运行整个驱动测试集，不按测试名筛选。
在主树全新的 `RUST_CHECK_DIR` 下重新生成绑定，v57 的 125 项驱动测试全部通过。
共享 split-10/FBM 专项 `make rust-check-vp9-p2` 的 `va_caps` 10 项和
`cedar_decoder` 21 项也全部通过。专项使用 `va-abi` 及对应绑定。
本地 A1 样片存在时，`make rust-check-hevc-a1` 在宿主用离线 ABI 夹具捕获
FFmpeg 生成的 VA 参数，核对首组 I/P/B 的 `POC 0/4/2`、L0/L1、原 VCL
字节及软件解码的 3/3 个真 10-bit 帧。该目标也在全新 `RUST_CHECK_DIR`
中从零生成绑定和测试库后通过。实板测试不加载捕获夹具，直接使用原版 FFmpeg
和主包驱动验证全部 600 帧。
同版优化构建也通过 125 项测试，启用可选唤醒的宿主测试通过 126 项。
另用 8 线程并发跑完 100 轮全套和 60 轮并发专项。回收检查按原对象的
inode 核对映射，用对端 EOF 核对关闭，防止并发复用地址或 fd 造成误判。
Valgrind 检查默认驱动测试和两套编码夹具，均为 0 错误，退出时剩余 0 字节。
这些结果只覆盖宿主进程，实板资源归还另见[实板回归](HIL-MATRIX.md)。

仅编译独立 VA/G2D ABI 夹具时，在开发容器中运行
`make va-abi-fixtures CC=aarch64-linux-gnu-gcc VA_CFLAGS=-I/usr/include/libdrm`。
产物在 `$(BUILD)/va-abi-fixtures`。该目标不运行板测，不链接到生产库。
MPEG‑2 原生复现程序的输入生成和校验另见[独立复现说明](../tests/repro/a733-mpeg2-current-au/README.md)。

运行示例见 [README 的原版 FFmpeg 命令](../README.md#编译与使用)。

自动使用经过校验的同目录 anchor 和运行库，不需要设置 `LIBVA_CEDARC_MODE=stream`。
分目录布置可用绝对路径 `CC_CEDAR_STREAM_LIBDIR` 覆盖；`LIBVA_CEDARC_MODE=legacy` 只用于回退旧 AVC CB 路径。
没有可用的流式 anchor 时回到同一旧路径，不据文件名放行未校验的库。
MJPEG Baseline 4:2:0 单扫描、VP8 v0、VP9、MPEG‑4 单包 I/P
和 MPEG‑2 Simple 按相应运行库与码流限制自动开放。MPEG‑2 Simple
默认接受 32 对齐、逐行 4:2:0、不超过 704×576 的连续 I/P；每个 VA AU
同步完成，保留上一参考 surface。v57 在送入 SBM 时只重复已验证的序列头和扩展，
调用 `DecodeVideoStream` 时保持 `eos=0`，见[实板结果](HIL-MATRIX.md#mpeg-2-simple-单帧完成)。
B、场图、repeat-first-field 和未验证扩展仍拒绝。
原版 FFmpeg 的 704×576、60 帧 I/P 已通过 60/60，Y/UV 对软件参考最大绝对差均为2。
已验证的 AVC Baseline、Constrained Baseline、Main、High、HEVC Main 和
JPEG Baseline 编码需匹配的编码库和可访问的 VE2，不需编码或 UHD 开关。VE2 存在 IOMMU
group 时，编码输入和自有软件上传默认使用 `/dev/dma_heap/system`；
system 分配失败才回退 CMA 并输出一次警告。stock FFmpeg 的 HEVC Main
请求触发已验证的 SDK 参数替换时，每个进程首次触发会输出警告，
详见[能力缺口](CAPABILITY-GAPS.md)。
UHD 外部 PRIME/PRIME2 编码输入默认开放，限 H.264 High／JPEG Baseline、
3840×2160、pitch 3840、
UV offset 8,355,840、对象大小 12,533,760 的 imported Native surface。
`LIBVA_CEDARC_ENC_UHD_IMPORTED=0` 可关闭该路径作诊断。
驱动已实现标准 `vaAcquireBufferHandle`／`vaReleaseBufferHandle` 和精确
legacy PRIME 1 再导入，acquire 只复制 fd，释放时关闭，不复制整帧。
原版 FFmpeg 的已验 UHD 路径继续使用 `format=nv12,hwupload` 写入最终
DMA-BUF。Cedar KMD 的 DMA-BUF map 只把首个 `sg_dma_address` 返回用户态。
VE2 IOMMU 路径现在接受普通 DMA-BUF exporter，kernel 的
`iommu_dma_map_sg()` 为完整 SG 表建立一段连续 IOVA；CMA 与 system 之外的
未列名 exporter 首次进入时会输出一次运行时 warning。无 IOMMU 时仍要求
CMA 或其他可证明连续的对象。`LIBVA_CEDARC_ENC_SYSTEM_DMABUF=0` 关闭该
IOMMU DMA-BUF 路径，`LIBVA_CEDARC_ENC_CMA=1` 强制自有上传使用 CMA。
H.264 High 的 1920×1088 编码 context 允许驱动自有的
1920×1080 NV12 上传与前一帧 VE2 提交重叠。提交期间输入、重建面、
coded buffer 和 display 保持有效，其他上传面可以完成写入和 DMA-BUF END。
重叠只改变锁的持有时间，`vaEndPicture` 仍在 SDK 归还输入、验包和发布后返回。
HEVC Main 提交期间保留驱动锁，只对上述尺寸的自有上传面复用输入映射。
H.264 High 和 UHD JPEG 还可复用
已验证的 imported surface 映射。每次提交都核验对象身份、布局和写入 fence，
SDK 返回的地址和提交信息匹配后才缓存，销毁表面或关闭编码器时解除映射。

stock FFmpeg
producer 需显式设置 DRM filter device，并用
`hwupload=derive_device=vaapi` 正向建立 VAAPI：

```sh
-init_hw_device drm=gpu:/dev/dri/renderD128
-init_hw_device vaapi=enc@gpu
-filter_hw_device gpu
```

这样 `hwmap` 会直接走 VAAPI→DRM_PRIME，再 DRM_PRIME→VAAPI，不修改客户端。
当前默认驱动在未设置 `LIBVA_CEDARC_ENC_UHD_IMPORTED` 时，65 帧与
600 帧 stock FFmpeg 均通过严格软解。两段码流 SHA-256 分别为
`4253391c…`、`29d03b2c…`，VE2 IRQ 分别 `+65`、`+600`，
`CmaFree=29,664 kB` 保持不变，清理后 refcount 为 0。验收入口包 SHA-256
为 `04c36686…`，驱动 `4a0b8e4d…`，Build ID `ee18705a…`。后续
surface `vaCopy` 验收入口包 SHA-256 为 `38b36456…`，驱动 `b9e4b008…`。
当时的 VPP 验收包 SHA-256 为 `4ee2c5cf…`，驱动 `a5f5de7f…`，Build ID
`d2001847…`，允许一个主 decode/encode context 与最多四个
`VAProfileNone / VAEntrypointVideoProc` context 并存，并把 VideoProc
crop/scale/transform 范围扩到已验证的 4096×3840。证据在
`.qa/render-dmabuf-default-20261210/` 与
`.qa/va-copy-surface-20261210/`、`.qa/h264-standard-profiles-20261210/`
与 `.qa/hevc-feature-caps-probe-20261210/`、`.qa/va-copy-async-20261210/`
、`.qa/va-copy-async-worker-20261210/`、
`.qa/va-copy-sync-buffer-20261210/`、
`.qa/va-copy-surface-async-20261210/` 与
`.qa/hevc-warning-surface-busy-20261210/`、
`.qa/vpp-identity-20261210/` 与
`.qa/vpp-concurrent-context-20261210/`、
`.qa/vpp-uhd-identity-20261210/` 与
`.qa/g2d-scale-candidate-20261210/`、
`.qa/g2d-transform-candidate-20261210/`、
`.qa/g2d-csc-20261210/` 与
`.qa/g2d-csc-transform-20261210/`、`.qa/vpp-multi-context-20261210/`
、`.qa/vpp-four-context-20261210/`、`.qa/vpp-surface-errors-20261210/`
与 `.qa/vpp-copy-layout-20261210/`。

当前树进一步把 VideoProc 的 crop/scale 接到 `/dev/g2d`。
`DEFAULT`／`FAST`／`HQ`／`NL_ANAMORPHIC` 和四个标准 interpolation flag
都接受，并映射到同一个 G2D scaler。源和目标不要求等于软件上传对齐布局，但必须是逐项校验过的
单对象线性 NV12 DMA-BUF。输出必须保持目标宽度，只允许顶部对齐的高度
padding；更窄输出会触发 G2D UV 横向 padding 写入，因此拒绝。
Pipeline caps 同时广告 NV12 和 14 个标准 color-standard 条目。显式
SDR CSC 接受 H.273 matrix 1（BT.709）、5/6（BT.601）和 9
（BT.2020 non-constant）互转及
limited/full range 转换，primaries、transfer 与 chroma sample location
必须相同。实现先以输入 matrix/range 把 NV12 转为精确输出尺寸的
ARGB8888 system DMA-BUF，再以输出 matrix/range 转回目标 NV12；CPU
不做整帧像素拷贝，VideoProc context 销毁时归还临时 backing。当前
KMD 把 crossing range 的 YUV2RGB 系数表存反，第一 pass 在
limited→full 时交换 selector range 后才选择正确系数。PQ/HLG
tone mapping、HDR metadata、primaries/transfer/chroma conversion 和
真 10-bit CSC 仍拒绝。
rotation/mirror+CSC 先转到预旋转尺寸的缓存 NV12，再由 G2D rotate
engine 写目标，共三次同步 G2D pass；90/270 的 CSC 中间尺寸交换轴。
NV12 的90/180/270度旋转和H/V镜像走 G2D rotate engine，90/270要求
source region宽高交换，180和mirror保持尺寸。Rotate+scale在
post-rotate尺寸不同时使用精确等于最终输出尺寸的缓存system DMA-BUF，
先scale再rotate/mirror，两次同步G2D且CPU不做整帧像素拷贝；
全局surface allocation在16×16–4096×3840、宽高偶数时可创建，
decode/encode context仍按各自尺寸拒绝错误绑定。C ABI八种变换和
64×32→32×64非方形rotation均通过全Y/UV逐字节检查；
`32×32+16,16`非零crop叠加90度/H mirror写入32×64目标顶部后，
底部Y/UV padding保持0。组合测试经`16×32 scale → 32×16 rot90+H`，
输出象限`32/96/160/224`、UV128。板端stock GStreamer `vapostproc`
没有`video-direction`属性，单元素rotate+scale客户端门暂缺。stock FFmpeg
`transpose_vaapi`七方向在1080p和UHD各120/120，UHD 90/270成功
输出2160×3840。两档首帧均与同源硬件解码后的软件变换7/7逐字节相同。
直接system DMA-BUF UHD rotation为8.35 ms、零mismatch，证明旧2304
高度限制来自VA能力声明，不在GPU/KMD。
成功的 VPP 上传输出可只读 PRIME2 导出。
`160×90` 写入 `160×96` 的 C ABI 门验证可见内容和底部行 padding 均正确。
四象限源使用 `320×180+320,180` 的非零 crop origin 也通过，只有正确
右下象限的渐变进入输出。
stock GStreamer `videocrop` 的 320×180→160×90 五帧与软件参考为
PSNR 36.793 dB、SSIM 0.994780，验证客户端 crop meta 到 surface_region
的协商。
`LIBVA_CEDARC_G2D_TRACE=1` 可打印每次 BITBLT 的区域和 ioctl 耗时。
被拒绝的 VideoProc pipeline 和 G2D 后端失败各输出一次诊断，包含
VA status、pipeline/filter flags、filter 数量、颜色属性与
source/output 几何。
stock FFmpeg 的 Main8 HQ/FAST 各600/600、Main10/HDR10 HQ各120/120，
stock GStreamer `vah264dec → vapostproc` 完成128×96→96×72 30帧，
stock mpv 显式 `lavfi=[scale_vaapi=...]` 以
`dmabuf-wayland 1920x1080 vaapi[nv12]` 完成 untimed 30帧和实时120帧。
显式 CSC 验证中，stock FFmpeg 的 BT.601 limited→BT.709 limited
四象限输出为 `Y=16/234/62/31`，每帧记录两次 G2D；真实 UHD Main8
BT.709→BT.601 limited 的 4K→1080p 首帧两 pass 分别约
`31.39 ms`、`10.16 ms`。stock mpv 同一 CSC 路径完成 untimed 30/30
和实时 120/120，均保持 `dmabuf-wayland 1920x1080 vaapi[nv12]`。
C ABI 的 rotation/mirror+CSC 覆盖 rot90、rot180、V mirror、rot90+H
和 64×64→16×32→32×16，颜色和方向均通过。stock FFmpeg 四 filter
链由四个独立 VideoProc context 完成，第五个连续 filter
返回 `MAX_NUM_EXCEEDED`。每个 context 的 buffer、
submission、NV12 临时 backing 和 RGB 临时 backing 独立，失败退出后
槽位可立即重用。
三条4K源片的首帧与软件 bicubic 对照为 PSNR 37.46–40.03 dB、SSIM
0.99137–0.99389，HQ 与 FAST 输出逐字节相同。

4K→1080p 的单次 BITBLT ioctl 仍为30.5–36.3 ms；1080p rotate/flip
约3.1–6.3 ms，UHD同尺寸约11–18 ms。旧无缓存包600帧无缩放
为66.9 fps，HQ/FAST加缩放为20.3／20.5 fps。v28 KMD 已启用
`CONFIG_G2D_BUF_CACHED=y`；HDR10 单线程600帧最后300帧为
仅解码 `63.086 fps`、scale `22.574 fps`、scale+BT.2020→BT.709
`19.377 fps`。缓存带来约10%的scale提升，但默认stock mpv窗口缩放由
KWin/libplacebo完成，不会自动使用VA VPP；显式filter使用固定尺寸，
所以窗口化或非点对点，不作为后处理目标。用户的画面与清理门已通过。证据在
`.qa/g2d-scale-candidate-20261210/`。最终 transform 包又以600帧
仅解码／HQ／FAST三路完成回归；进程wall分别为
`9,074／29,607／32,466 ms`，只作KMD边界量级记录。实时mpv显式
VPP 120帧rc=0，G2D IRQ `+122`。证据在
`.qa/g2d-transform-candidate-20261210/`。
显式 CSC 的同 boot、同包三轮最后300帧尾速为：仅解码
`69.153／68.546 fps`、FAST scale `20.502／20.365 fps`、
FAST scale+CSC `15.775／15.720 fps`（中位／最慢）。两次 CSC
相对单 pass scale 慢 `23.06%／22.81%`。证据在
`.qa/g2d-csc-20261210/tail.log` 与 `tail-repeats.log`。
rotation/mirror+CSC 再增加第三个同步 pass。stock FFmpeg 两个 VPP
context 的 4K→1080p CSC→rot90 600 帧链最后300帧三轮尾速中位／
最慢为 `14.997／14.925 fps`，比 no-transform CSC 低
`4.93%／5.06%`。

system DMA-BUF 默认后，imported UHD 的 VE2 encode/fetch 隔离也默认
启用；`LIBVA_CEDARC_ENC_UHD_IMPORT_ISOLATE=0` 可关闭。
65 帧四臂和 600 帧四臂的码流分别完全一致，600 帧严格软解 600/600。
串行尾速中位/最慢为 **20.140／19.951 fps**，隔离为
**28.536／27.741 fps**，最终默认臂为 **29.290 fps**。历史 CMA-only
串行 imported 结果 **18.513–18.738 fps** 仅保留作旧构建证据。system
隔离证据在 `.qa/system-imported-uhd-isolate-20261210/`。
同一路径的 UHD MJPEG Q50 也已用 stock `mjpeg_vaapi` 验证：3 帧和
三对 60 帧与普通路径逐字节一致；修复后 imported 120 帧 3/3、普通
120 帧 1/1，四轮码流相同并严格软解 120/120。普通臂出现已知 MJPEG
慢档，短窗不据此声明稳定吞吐差。证据在
`.qa/renderd128-imported-uhd-20261210/` 与
`.qa/imported-transient-binding-20261210/`。

`LIBVA_CEDARC_ENC_UHD_FORCE_PRIME1=1` 可强制 exact UHD source 的 ESH 返回
`UNIMPLEMENTED`，让 stock FFmpeg 走 ABH/PRIME 1 fallback。2帧及两对60帧
与PRIME2码流逐字节一致，120帧完整输出哈希也一致并严格软解120/120；
PRIME1的CMA回差为0、VE2+120。libva 1.22 在ESH失败后仍 trace未初始化的
PRIME2 descriptor，因此这个诊断必须关闭 `LIBVA_TRACE`。证据在
`.qa/legacy-prime1-fallback-20261210/`。

旧式 `vaLockSurface`／`vaUnlockSurface` 通过同一 `vaDeriveImage` lease 和
DMA-BUF CPU sync 实现，不增加整帧复制。只读解码面对外只给 READ 映射，可写
上传面使用默认读写映射。锁存续期间 image 不能绕过 unlock 销毁，失败 unmap
保持锁定供客户端重试。锁定期间 context destroy、PRIME2 export 和 legacy
handle acquire 都返回 BUSY。该回调继承 `vaDeriveImage` 的表面准入范围。
经校验的单对象线性 NV12 imported surface 另有同步读写的 derive 分支。
它要求 backing fd 有效、pitch/UV offset/范围一致，且 surface 不处于
VPP、异步 copy、encode 或其他 lease 所有权中。image 直接借用原
backing，`restore_native=false` 且不调用 allocator；release 只清除
lease，不 drop 导入 fd。`vaMapBuffer2` 的 READ、WRITE 和 READ|WRITE
均打开对应 DMA-BUF 同步，unmap 后保持 `UploadState::Native`。END 或
munmap 失败时保留原 fd 和待重试状态，不触发 upload backing 的丢弃
分支。import 的 `dma_buf_size`
校验已经要求原 fd 为可读写，因此同一导入表面可按 READ_ONLY、
WRITE_ONLY 或 READ_WRITE 调用 `vaExportSurfaceHandle`，直接 `dup`
原 DMA-BUF，不进入已有 backing 的再分配路径。64×32、pitch 128、UV offset 4096、对象
8192 B 的 C ABI 门完成 READ 全对象核对，并通过默认写映射修改可见 Y
首字节和 padding，由外部 fd 读回后恢复。composed/separate descriptor 的 pitch/offset
与 fd identity 一致。
`vaGetImage` 现对 active decode/VPP、surface lock、derived mapping 和
encoder reconstruction 所有权统一返回 BUSY，再用 `vaCreateImage`
目标逐可见 Y/UV 行复制 imported source。
`vaPutImage` 对 imported destination 使用相同所有权守卫，把
`vaCreateImage` 的矩形直接写到原 backing，未请求的 Y/UV 和 padding
保持不变。
旧式 surface lock/unlock 继承同一 imported derive lease。C ABI 门核对
返回的 NV12 fourcc、pitch、UV offset、buffer 指针和完整对象，unlock
后 surface 仍可继续 derive/export/readback。
surface attributes 的查询在写数组前检查容量，非零 VPP filter 参数需要有效指针。
`vaQueryImageFormats` 和 `vaQueryDisplayAttributes` 的计数均为纯输出，
调用方按各自的 `vaMaxNum*()` 分配数组。空的 subpicture／filter 查询只写计数 0。
`vaQueryVideoProcPipelineCaps`
单独保留 stock FFmpeg 兼容语义，因为 FFmpeg 传入未初始化
`VAProcPipelineCaps` 并期待驱动安装静态色彩/NV12 数组。驱动在读取前
清空该结构，不读取调用方的不确定字段。
`vaCopy` 支持同步普通 buffer-to-buffer 复制，也支持同尺寸、不同合法
pitch/UV offset 的线性 NV12 surface-to-surface 复制。单一 composed NV12
PRIME2 import 接受经过范围校验的非默认 pitch/UV offset。surface 路径对源
执行 READ START，对目标执行 WRITE START，逐可见 Y/UV 行复制并保留目标
padding，再执行两侧 END 和 unmap。同步复制接受 `VA_EXEC_MODE_DEFAULT`、`POWER_SAVING` 和
`PERFORMANCE` 三种标准提示，均执行完整同步复制。buffer-to-buffer
`VA_EXEC_ASYNC` 使用后台线程，后续 `vaSyncBuffer`、map、destroy 或
terminate 会等待复制完成。`vaSyncBuffer` 支持任意已知 buffer，并遵守
zero/finite timeout。surface-to-surface async 同样使用后台 worker，
`vaSyncSurface`、export、derive/get/put image 与 destroy 会等待任务结束。
external surface copy 的共享后端会检查 active VideoProc submission 的
source 和 target，任一冲突都返回 `BUSY`。VPP 自身的 identity copy
传入受控豁免，避免把正在结束的同一 submission 误判为外部冲突。
imported-to-imported VPP identity 走内部 surface copy，180° rotation
走 G2D，两者都直接使用原 DMA-BUF 并保持请求外 padding。
异步复制按源和目标分别标记占用。有限超时包含取锁及等待对象的总时长。
失败状态保留到下一次成功写入，关闭 display 时等待其工作线程完全退出。
只读派生图像可以复用同一 backing 的映射，每次 CPU 读取均配对执行
DMA-BUF READ START／END。UHD 的复制和 VPP 输入按 2160 行可见区核验。
`vaCopy` 不接受缩放、格式转换、split-10 写入目标或 coded buffer。
画面缩放由前述 VideoProc 路径处理。
实板 `vaPutImage → vaCopy → vaGetImage`
在 64×64、1920×1080 和 3840×2160 的 NV12 全可见存储像素门通过。
64×32 source/destination pitch `64→128` 的直接 PRIME2 import 与行复制
通过，目标 pad 保持不变。exact 4K imported PRIME2 destination 也通过。短测中 VA-owned destination
为 **79 µs／1.490 ms／4.981 ms**，4K imported destination 为
**2.821 ms**。`VADisplayAttribCopy` 为 GETTABLE 并广告
`DEFAULT`／`POWER_SAVING`／`PERFORMANCE` 三个 mode bit，VE0/VE2 IRQ
不变，`CmaFree` 不变，证据在
`.qa/va-copy-surface-20261210/`。三种 execution mode 的 AArch64 C ABI
门及 stock smoke 证据在 `.qa/va-copy-modes-20261210/`。
imported derive/export 与 standard query 的最终离线门为
`make rust-check` **91/91**；实板 stock FFmpeg 10 帧和 stock mpv
HDR10 120 帧 untimed/real-time 两路均通过，两路 decoder drop 均为 0，
VE2 不变。query 审计后的 v42 证据在
`.qa/query-semantics-20261211-v42/`，imported 路径证据在同一目录的上一批
`.qa/imported-derive-20261211/`。

编码动态目标在 `vaEndPicture` 后释放 transient `bound`。解码 context
即使以 `n=0` 创建、由客户端另行维护 surface 池，这些 surface 也仍作为
后续 AU 的参考保留 `bound`，直到 `vaDestroyContext`。该区分避免 encoder
imported surface 泄漏，同时保持 VP8、VP9 P2 与 MPEG‑4 参考链有效。
subpicture formats 查询要求有效 display 并返回空集合，但 subpicture
创建和关联仍不开放。image format 表只有 NV12，因此 palette 设置返回
`INVALID_IMAGE_FORMAT`。已弃用的 `vaGetSurfaceAttributes` 复用当前
surface attribute 表。真实解码失败会输出一次 warning，说明 CedarC
只提供帧级错误；`vaQuerySurfaceError` 返回
`status=0/type=VADecodeMBError/num_mb=0` 记录，不生成虚假的宏块范围。

编码输出先把全部 SDK spans 复制成单一 packet，原 packet 通过结构校验后
再复制到客户端申请的 VA coded buffer 容量。2026-12-10 的 packet ownership
转移与 lazy-capacity 候选在 stock FFmpeg UHD JPEG 九对尾窗中只有
`+1.468%` 中位、`−1.413%` 最慢对，源码已撤回；现有双复制路径保留。

VP9 Profile 2 只接受已验证的 3840×2160 真 10-bit 子集。加载 VP9 解码接口不代表出图成功：
必须取得实际 split‑10 布局，只读 PRIME2 才能导出同一自有对象的高 8 位 NV12 平面。
不接受外部导入作为 P2 解码目标，也不启用第二输出。
当前只验证了受限的显示帧路径。`0.1.0-6` 对这一 P2 路径最多保留 11 个已归还空闲映射，
不改变 backing、归还或回收条件。原版 FFmpeg 同片三对 `-f null` 中位／最慢从 4 槽的
45.751/44.833 到 11 槽的 51.611/51.589 fps，仍未达 60；与历史独立 DRM 导入分列，
不扩大支持的码流范围。详见 [对照矩阵](OMX-DECODE-TARGETS.md)。

VP9 Profile 0 的默认尺寸上限仍为1920×1088，并额外只开放精确3840×2160。
两档均限已验的8-bit、单tile、非frame-parallel输入与单主线性NV12输出。
精确UHD60的600帧样片硬软完整输出一致。P0 UHD默认复用只在同一FBM池、
同一backing、当前帧完成且SDK与显示队列均已归还后启用，
`LIBVA_CEDARC_VP9_IOVA_REUSE=0`保留为诊断关闭。最后300帧尾速为
77.533／77.084 fps，620个AU的IOVA为26 GET／26 FREE／594 hit、零错误。
同源原装OMX AFBC YV12绝对尾速为59.913／59.779 fps；客户端路径不同，
不计算严格同客户端倍速。
mpv的UHD60 untimed为零drop，实时decoder drop为0、显示侧drop 112。
剩余显示丢帧还需同时核对 VA 表面归还和 KWin/PVR 的 DMA-BUF 呈现时序。
stock`vavp9dec`对测试IVF仍在`ivfparse`阶段不协商，该客户端边界单独记录。

H.264 8-bit 解码对 Baseline、Constrained Baseline、Main 和 High 精确开放
3840×2160（表面池3840×2176）及4096×2304，大尺寸surface保持VA-owned。
原版 FFmpeg 的 4K I/P 样片各 72/72，硬软逐帧 hash 与 `framemd5` 相同。
pure Baseline UHD 由 stock GStreamer 完成 72 帧全像素 SHA；原版
FFmpeg/mpv 在客户端 profile 66 hardware 表中拒绝，未进入驱动。
UHD Main/High B2 与 High 四切片已验 72/72。High10、其它4096宽高、
更多 slice 数和 PRIME2 输入未验证。精确4096×2304的CB、Main B2、
High B2各30/30，pure Baseline另由stock GStreamer通过全像素SHA。
两个精确 UHD 尺寸默认复用已归还的 IOVA 映射，空闲缓存最终采用8槽。
300帧4K30 CB的同包A/B由 `38.712／38.463 fps` 提高到
`55.434／52.970 fps`，中位提高到关闭时的 **143.19%**，软件与两臂
`framemd5` 相同。最终同客户端VA对OMX在CB领先
**19.87%／17.79%**，在4096 High I/P领先 **22.53%／19.58%**。
`LIBVA_CEDARC_H264_IOVA_REUSE=0`只用于诊断关闭；
`LIBVA_CEDARC_H264_IOVA_STATS=1`只输出账本，
`LIBVA_CEDARC_H264_IDLE_SLOTS=1..=32`只用于诊断覆盖空闲槽位。
最终默认8槽。复用仍要求同FBM池、generation、bind验证、当前AU完成以及
SDK/显示双侧归还全部成立。证据在
[H.264 UHD复用](../.qa/avc-uhd-iova-reuse-final-20261209/README.md)与
[最终默认门禁](../.qa/avc-uhd-final-default-gate-20261209/README.md)。

≤1920×1088 的 H.264 路径还会在多帧重排显示队列中逐个匹配成功
`get/put` 的 picture，并把额外返回的精确 slot 标记为显示已归还，同时保留
原 selected 回退。150帧1080p60短片由 `108.228` 提高到
`118.135 fps`，旧候选同boot对OMX低 **3.28%／1.87%**；600帧三B长片由
`93.214／92.801` 提高到 `104.488／104.294 fps`，对OMX剩余
**7.81%／7.82%**。exact UHD不启用按selected的额外重排标记。
2026-12-10 进一步把quiescent显示归还证据从verbose审计中解耦，使
`display=0`且vendor decoder持有数与本地未归还mapping数一致的picture
默认获得显示归还证据。600帧三B长片4→8槽的尾速中位／最慢由
**107.565／106.792**提高到**115.249／114.822 fps**
（+7.14%／+7.52%），IOVA由`144/144/456`降为`8/8/592`。
8/11/12/16/32槽的IOVA相同且尾速无稳定继续增长，因此默认8槽。
最终同boot三对VA为`114.624／114.566 fps`、原装OMX为
`115.656／110.795 fps`，VA中位只低**0.89%**、最慢轮高**3.40%**。
最终150帧短片六对为VA**122.055／120.897 fps**、OMX
**121.999／121.373 fps**，VA中位高**0.046%**、最慢只低**0.392%**。
150帧短片三对的默认臂最慢轮仍提高**0.16%**，600帧长片和
3840×2160 High B2的默认与4槽`framemd5`均与软件参考相同；
目标mpv实时和untimed均保持`dmabuf-wayland vaapi[nv12]`，
decoder drop为0，untimed frame drop为0。最终perf的驱动self约2.18%、
最大单点0.31%。证据在
[显示归还优化](../.qa/avc-display-return-reordered-ab-20261210/)与
[8槽边际曲线](../.qa/h264-idle-slot-curve-20261210/)与
[最终8槽门禁](../.qa/h264-idle8-final-gate-20261210/)。
Annex B 零搜索使用有界 libc `memchr(0x00)`，字节等价测试属于
`make rust-check`。UHD length4 已通过 CB/Main/High 功能验证，但尾速与
instructions 没有稳定收益，默认保持 Annex B；
`LIBVA_CEDARC_H264_IP_LENGTH4=1` 只用于诊断。默认门限按编码像素尺寸
`≤1920×1088` 判断，UHD 从宏块栅格换算后保持 Annex B；1080p 与
3840×2160／4096×2304 的尺寸门控均有回归测试。

源码构建的 HEVC Main10 3840×2160 I/P 路径要求 `CC_CEDAR_HEVC_RUNTIME_DIR` 指向
[`native/runtime_hevc.h`](../native/runtime_hevc.h) 校验的匹配库目录。
用 `make rust-anchors ANCHOR_CODECS=h265-matched CEDAR_LIBRARY_DIR=绝对目录` 构建匹配 anchor；
链接时的绝对运行库目录必须与进程使用的目录相同。
[Debian 普通包](DEBIAN.md#二进制内容)可自动选择包内固定路径，仍核对九库依赖闭包和实际加载位置。
只导出同一对象的高 8 位 NV12，
不增加第二份整帧。该路径合成 High tier L5.2；只在同一 backing 确实忙、独立 IDR 已验证且旧写入和
显示归还均完成时，允许一次重试。近百兆 I/P 样片 120 帧像素正确，未达 60 fps。
普通构建也支持已验的 A1 单层、单片 UHD Main10 WPP 重排子集。
VA 给出 DPB minus1 为 4 时，该路径以独立 `IDR_N_LP` 开始，
在同一 POC 位宽的无回绕范围内逐 AU 校验实际重排深度最多为 2。
只在 SDK 当前图真实完成且绑定正确后交付。显示和解码两侧均归还后，
才允许同一 backing 再绑定。十秒功能和三轮计时见
[A1 普通包板测](OMX-DECODE-TARGETS.md#将-a1-单片重排路径接入普通包)。
匹配的 I/P 默认用四字节大端长度前缀（不加尾 AUD）及空闲 IOVA 复用。
可分别以 `LIBVA_CEDARC_HEVC_IP_LENGTH4=0` 和 `LIBVA_CEDARC_HEVC_IP_IOVA_REUSE=0` 关闭做诊断；
关闭 length4 时不默认复用 IOVA。普通构建对已验非重排 Main10 I/P 和 A1 重排
最多留 11 个已归还映射；其他未验 HEVC 上下文仍最多留 4 个。可选唤醒构建沿用同一上限。
不增整帧、不延长未归还表面的写权限。`0.1.0-4` 同片原版 FFmpeg 板验，两配置各 120/120
全帧高 8 位、PTS、EOF 正确；交错三对无读回的中位/最慢为普通 38.978/37.157、
可选唤醒 47.498/45.697 fps，均未达 60。这是整配置差值，详见[历史记录](OMX-DECODE-HISTORY.md)。
私有 wake runtime 必须是 canonical、扁平的九库普通文件目录。matched H265
anchor 的 generation 为进程级，所有同时活动的 Main8/Main10 context 都登记
在 owner 账本中；共存期间暂时关闭唤醒，owner 正常 close 或在 SDK destroy
后的最后释放会让后续 context 再次取得所有权。2026-12-10 的 120 帧
Main10 I/P 烟测为 `armed=118`、`claimed=111`、`extra=111`，VE0 `+120`、
VE2 不变，批末引用和设备状态已清理；证据在
`.qa/wake-context-lifecycle-20261210/`。
2026-12-09 普通构建的 Main10 I/P 4→11 槽同 boot 三对、120 帧样片取最后60个输出间隔为
**48.095／47.071 → 64.348／63.374 fps（中位 +33.79%／最慢 +34.64%）**，
IOVA 由 `80/80/40` 降为 `11/11/109`，120/120 可见 NV12、PTS、自然 EOF
及目标 mpv 路径均通过。证据在 `.qa/main10-idle11-final-20261209/`。

2026-12-10 的600帧同族 Jellyfin UHD60 40M 文件给出了更低的边界：
BT.709 Main10 的 FFmpeg 尾速为 **57.996／57.578 fps**，HDR10 Main10
为 **58.023／58.001 fps**，同参数8bit Main为
**69.348／69.345 fps**。旧策略的 10bit perf IOVA 为 `100/100/501`，
`nDecodeSmoothFrameBufferNum=2/3` 不改变 IOVA，尾速中位／最慢只提高
**0.17%／0.64%**，因此源码继续固定 smooth=2。
后续 quiescent old-GOP reset 归还修复把同源600帧 IOVA 降为
**`3/3/598`**，同 boot 三对尾速中位／最慢由 **58.325／57.465** 提高到
**63.016／62.889 fps（+8.04%／+9.44%）**，600帧 framemd5 与基线一致。
证据在 `.qa/hevc-main10-reset-return-20261210/`，旧数据继续保留在
`.qa/hevc-jellyfin-sdr-ffmpeg-tail-20261210/`、
`.qa/hevc-hdr10-ffmpeg-tail-20261210/`、`.qa/hevc-main10-profile-20261210/`
与 `.qa/hevc-main10-smooth3-ab-20261210/`。原装 OMX 对该文件使用
`display=4/smooth=3`、AFBC10bit；线性 NV12 合同下只改 FBM 为 `4/3`
会使三对尾速全部下降，组中位／最慢 **−1.05%／−0.69%**，因此 VA 保持
`display=2/smooth=2`。
同源原装 OMX AFBC 的 8bit/10bit/HDR10 为
`58.842／58.817`、`58.180／57.078`、`57.015／56.502 fps`。VA
相对 OMX 分别是 **+17.85%／+17.90%**、**−0.32%／+0.88%**、
**+1.77%／+2.65%**。因此两个 Main10 文件的约58 fps上限同样存在于
原装 OMX，不构成新的 VA 落后项。证据在
`.qa/hevc-jellyfin-omx-tail-20261210/`。

A1 重排的600帧片按最后300帧计时，同 boot 的4→11槽三代配对把尾速
中位／最慢由 **41.234／40.844 fps** 提高到 **53.050／52.839 fps**，
提升 **28.66%／29.37%**；IOVA 由 `392/392/208` 降为
`41/41/559`。600/600高8位 NV12、PTS/DTS、自然 EOF 和清理通过，
`make rust-check` 为39/39。目标 mpv 的 `--untimed` 120帧无drop，
实时腿 decoder drop为0、显示侧drop为85。新 boot `f669b99e…` 用同一正式包
复跑时为 `--untimed` 两路 drop 0，实时 decoder drop 0、显示侧 drop 87，
两腿仍为 `dmabuf-wayland vaapi[nv12]` 且无 copy。FFmpeg `-extra_hw_frames`
`4/8/16` 各两轮的 IOVA 均保持 `41/41/559`，没有扩大有效表面池。证据在
`.qa/hevc-reordered-idle11-ab-20261209/` 与
`.qa/hevc-reordered-idle11-mpv-20261209/`、
`.qa/hevc-reordered-pool-probe-20261209/`。

同一新 boot 的标准 FFmpeg 七码流矩阵各取120帧，AVC、HEVC Main8、
HEVC Main10 I/P、VP8、MJPEG、VP9 P2 与 MPEG‑4 合计 **840/840**
帧参考哈希匹配。七轮均 rc=0、VE2 不变，退出后 `refcnt=0`，
证据在 `.qa/current-boot-codec-smoke-f669-20261209/`。

SDK 的 `nDecodeSmoothFrameBufferNum=3` 可把同路径的 FBM 池从11面扩到12面。
120帧双包 `framehash` 相同，600帧尾窗三对中11面为
`53.705／53.338／53.364 fps`，12面为 `54.549／53.575／55.928 fps`。
逐对中位仅提高 `1.57%`，最慢轮仅 `0.45%`，而每面增加
`15,644,160 B`，因此默认仍保留11面。证据在
`.qa/hevc-a1-smooth3-pool-20261209/` 与
`.qa/hevc-a1-smooth3-idle12-ab-20261209/`。

正式包相位诊断尾窗为52.350 fps（诊断口径），VE等待占70.52%，
SDK占73.53%，IOVA GET/FREE合计1.32%。11槽已基本消除映射瓶颈；
剩余时间主要在同步VE等待、End内非SDK工作和End间隙。证据在
`.qa/hevc-reordered-idle11-phases-20261209/`。

当前板上与构建 SDK 的异步接口审核确认 `DecodeVideoStream` 仍是唯一的
公开解码入口，内部 `waitInterrupt` 没有配套的不等待提交和完成查询，
SBM/FBM getter 也不能证明当前 AU 完成。证据在
`.qa/sdk-async-api-audit-20261209/`。

boot `7385b406…` 的 frame-pointer callgraph 将 A1 尾窗驱动 self 成本定位到
`has_start_prefix` 7.41%、`reordered_mapping` 2.18% 和 `parameter_sets`
1.20%。映射验证缓存只提高最慢尾速0.37%，已撤回。证据在
`.qa/hevc-a1-fp-perf-20261209/` 与
`.qa/hevc-reordered-mapping-verified-ab-20261209/`。

128-byte双向量启动码扫描只提高最慢尾速0.40%，逐对出现 `-2.23%`，同样撤回。
证据在 `.qa/hevc-prefix128-ab-20261209/`。

尾窗343个`perf`样本中，`hevc::has_start_prefix` 占6.81%，
MutexGuard析构3.54%，参数集0.64%，slice span校验0.34%；
高占比libc匿名地址为memcpy/memmove例程。把64字节SIMD扫描改为全切片
`memchr(1)` 后，三对尾速中位仅 `+0.095%`、逐对中位 `+0.074%`，
最慢轮 `+0.134%`。候选通过穷举与600/600像素后仍按噪声阈值撤回。
历史候选保留在 `.qa/hevc-prefix-memchr-ab-20261209/`。

HEVC Main8 要求同一匹配 SDK，限 3840×2160 单片 IDR/I 和 P，使用单主线性 NV12。
驱动默认以四字节大端 NAL 长度提交完整 AU，无需启用 Main8 或长度前缀。
仅对照 Annex B 时设置 `LIBVA_CEDARC_HEVC_MAIN8_LENGTH4=0`。
与历史 Annex B 对照使用相同的同步完成。只有 SDK 与显示都归还同一
backing 后才保留映射。Main8 普通构建默认最多保留 11 个已归还空闲映射，
槽位曲线显示 GStreamer native-memory 在8槽饱和，FFmpeg hwdownload
继续受益到11槽。这里的11是当前已验客户端的完整表面池大小，内部槽位
扫描上限仍为32。H.264 默认保留4个、VP8 默认保留8个已归还空闲映射；
VP8 的4→8槽尾速中位提升9.41%，12–24槽不再增长。

原版 FFmpeg 已验证 Annex B 25 fps 短片 40/40 帧及近百兆 UHD60 样片 120/120 帧。
后者的同一隔离驱动用两种分帧各通过 120/120 全尺寸 NV12、PTS 和自然 EOF。三对无读回
计时中位／最慢由 33.522／33.075 提高至 41.722／41.711 fps，距离目标仍有 18.289 fps
（按最慢轮）。[分帧 A/B 记录](OMX-DECODE-HISTORY.md#main8-四字节-nal-长度前缀)
VP8 8槽验证包 `96d164fa…`／驱动 `5c2ffced…` 的结果与同boot原装OMX
交错三对为 VA **118.533／118.394 fps**、OMX **121.637／112.789 fps**，
组中位／最慢差为 **−2.55%／+4.97%**。Main8 11槽验证包与同boot原装OMX
交错三对为 VA **69.610／69.481 fps**、
OMX **56.455／56.288 fps**，VA中位／最慢领先 **23.30%／23.44%**。
旧4槽/11槽三轮尾速为 **54.091／54.201／53.916** 对
**70.341／69.481／69.580 fps**。120帧和600帧 framehash分别完全相同
`f9b96ffe…`、`61982ad3…`。

`LIBVA_CEDARC_MAIN8_IOVA_STATS=1` 仅在退出时输出映射计数。

MPEG‑4 ASP 使用同命名空间的 XVID 插件、辅助库与解码接口，仅支持 1920×1080 单包 I/P；
不开放 B 帧、packed、qpel、量化矩阵或 resync。原版 FFmpeg 与同流通用 OMX
的 300/300 可见像素一致，越级压力片不计 L5 合规。实测见[历史记录](OMX-DECODE-HISTORY.md)。

构建入口及离线测试选择见 [AGENTS.md](../AGENTS.md#构建与离线验证)。编码测试使用与驱动相同的 Rust 校验和
模拟 Cedar 编码器；提交测试覆盖 slice 边界、VP8 槽位更新顺序和
VP9 参考面代次。无需打开设备。设置 `CEDAR_INCLUDE_DIR` 指向相应 SDK 头文件；
交叉开发机另用 `HOST_VA_CFLAGS` 指定主机侧 libva 头。

交叉构建时 Rust 需要 `aarch64-unknown-linux-gnu` 的标准库，GNU 工具链要能
链接兼容板端 glibc 的 AArch64 ELF。`RUST_TARGET`、`CC`、`VA_CFLAGS`、
`CEDAR_CFLAGS`、`ENCODER_CFLAGS`、`CEDAR_LIBS` 及构建所用的 `CEDAR_INCLUDE_DIR`、
`CEDAR_LIBRARY_DIR` 可覆盖。推荐 Rust stable；本次验证用 Rust 1.98.1。
构建从 libva 2.22 和本地 SDK 头生成所需 Rust 类型；编码与解码 SDK 布局分开，
生成文件留在 `BUILD`。交叉构建给 `BINDGEN_CLANG_ARGS` 传目标 sysroot
及头文件参数；宿主离线测试可单独指定 `HOST_BINDGEN` 和
`HOST_BINDGEN_CLANG_ARGS`。

**离线复核历史版**：在独立目录恢复并构建归档，按归档版 README 选择 `LIBVA_DRIVER_NAME=cedarc`
及同版驱动与 FBM 目录。这不是生产回退路径。

## 实现边界

- **Rust**：VA vtable、对象管理、同步与解码提交，DMA-BUF fd 所有权及 Linux 系统调用、线性 NV12 布局、PRIME2 导入/导出、VA buffer
  分配和 pin 生命周期；H.264、HEVC、JPEG、MPEG‑2、MPEG‑4、VP8/VP9
  VA 参数投影与码流处理；VA 编码提交、CedarC 编码器生命周期、输入布局及输出码流校验；
  CedarC 装载器、运行库校验、解码会话、等待和 FBM/DPB/IOVA 回收。
  H.263 短头有独立移植，不作为 VA 可发现能力。FBM anchor 的线程局部作用域、请求、归还、
  VP8 完成回调和可选 SBM hook 也都为 Rust。
压缩码流拼包、测试时显式读回和厂商内部的参考图管理不属于生产 NV12 零拷贝保证。

本次迁移以项目已有实现和公开 ABI 为依据，参见[第三方来源](THIRD_PARTY.md)。
纯 Rust 构建通过 AArch64 交叉链接与无设备的软件验收。新产物的五项解码用原版 FFmpeg 板验，
全尺寸 NV12、PTS 和自然 EOF 均通过；无读回三轮吞吐见[快速 HIL 矩阵](OMX-DECODE-HISTORY.md#纯-rust-快速-hil原版-ffmpeg无读回)。
