# libva-cedarc 项目规范

适用于整个仓库。长期开发、验收和操作规则在本文件维护；README 保留使用方法，`docs/` 和 `tests/` 保留能力边界、复现步骤和实测证据。历史快照、`.qa/` 日志及进度记录不替代当前规则。

## 实现与 ABI

- 本项目是 A733/Cubie A7A 的 VA-API + CedarC 用户态后端，不依赖 V4L2 Request，也不替换系统驱动。生产实现写在 Rust：驱动和全部 FBM anchor（含可选唤醒版）都不得编译、链接或回退到项目 C 实现。淘汰的 C 实现及旧板测客户端先按原字节存档，再从活动源码和构建目标删除；`archive/` 不参与生产构建。
- 保留 libva 2.22/CedarC 的 C ABI；`native/` 只放 ABI 声明、数据和链接符号表。独立 C ABI 测试夹具可保留，但不进入驱动或 anchor。结构体大小、偏移、位域及导出符号按目标 ABI 验证；解码与编码绑定分开生成。
- 按现有 CedarC ABI 和已验证的能力写代码，不要求识别某一份厂商二进制。常规构建和运行时不以 SHA、Build ID 或包版本白名单决定是否开放能力；板测仍记录实际加载的库和 SHA，供复现与定位。内容不同不等于不兼容，能加载也不等于能正确编解码。
- 公开接口按约定链接或解析；私有 FBM 接口仍须核对所需符号、加载命名空间和实际输出布局。保留 `VideoPicture`/`VConfig` 的目标 ABI 检查及 HEVC anchor 的绝对 RPATH、普通文件和依赖闭包检查。无法确认所需能力或安全归还时，拒绝相关操作，不用版本猜测或扩报能力兜底。
- 能力按 codec、实际 profile/位深、入口（VLD / EncSlice / EncPicture）、尺寸和语法子集分别验证；不能由枚举、`vainfo`、插件注册、离线译码或另一入口成功推断支持。未验证组合不默认上报，试验性路径保持显式 opt-in。实现范围见 [CAPABILITIES](docs/CAPABILITIES.md)。
- 已验证的路径由驱动按可用接口自动选择，不要求客户端设置功能开关。只保留真正的实验、诊断和 SDK 路径开关；不因默认开启而放宽 ABI、码流子集或表面所有权检查。

## 解码与缓冲区

- 生产验收用**一个主输出、一个解码 DMA-BUF 的线性 NV12**：Y 与交错 UV 同对象，crop、可见尺寸、pitch、offset、modifier 和对象范围与实际存储一致。保留编解码所需参考图；不得重标 YV12、分块 NV12 或 split-10，也不得用第二输出、额外整帧写入、CPU/GPU/硬件 blit、缩放或格式转换兜底。
- 真 10-bit 是输入要求；可导出同一对象的全尺寸高 8 位 NV12（当前路径以 `>>2` 核对），不要求 P010。低位参考尾区留在原对象、不得导出为像素平面；已验 split-10 路径的 PRIME2 视图只读，不放开未经验证的外部解码目标。
- `vaEndPicture` 同步到当前 AU 的真实 SDK/FBM 完成；不等下一 AU、不伪造 EOS，不按 PTS、FIFO 或下一次 FBM 请求猜目标，不把等待移到 `vaSyncSurface`。未取得真实完成就拒绝或标为阻断。
- 只有证实实际绑定、SDK 和显示两侧均归还、以及同一 backing 才能重用或缓存映射。重复 surface ID、`detached` 或单独的 `fuser` 结果不是证据。保留 `reset → detach/reap → FREE → destroy`：先解除 DPB/FBM 引用，再在原有效 VE handle 上释放映射。
- 可选 HEVC 唤醒仅用于已校验的 Main10 UHD、length4、IOVA 复用、单末片 P；只提前一次，保留原 2 ms 截止与 64 次常规机会。不增加表面；合格上下文最多留 11 个**已归还**的空闲映射，普通构建启用复用时仍为 4 个。默认构建不开唤醒。

## 编码与零拷贝

- 已验零拷贝输入路径是**外部线性 NV12 CMA DMA-BUF → VA PRIME2 直导（同一对象）→ VE2**。验证 exporter、可用连续范围、对象身份、真实 pitch/offset、fence 与输入归还。不能从 system heap 的首段 SG 地址外推整帧连续，不作隐式整帧拷贝、不假报高度或混用原生/VA 的 UV 偏移。
- 已验证的 AVC High 和 JPEG Baseline 编码以及标准 VA 的 NV12 派生图像上传不依赖私有启用开关，仍须核对运行库和 VE2/CMA 权限。`vaDeriveImage` 成功前须取得实际 backing；`vaMapBuffer2` 的读写方向与 DMA-BUF CPU 同步一致，只有已完成写入的面才交 VE2。显式软件上传只写最终 CMA 对象，不是零拷贝；不做中转、隐式拷贝或 system heap 兜底。`hwmap=direct` 不能改变内存类型。软件上传和外部直导分别验收，不把历史私有客户端结果记为 CLI 通过。
- 以实际输出验编码：核对 codec、profile/位深、level/tier、帧型/GOP、参数集和质量（JPEG SOF/DQT 等），全帧严格软解。编码器接受参数、有字节、单帧或码率请求值都不等于通过。不要改标签、改写厂商输出头，或因未请求 packed headers 而放宽实际 PPS/QP、色度、CU、SPS 等合同。
- `cc_va_enc_validate_packet()` 校验原包后才允许 `cc_va_enc_coded_publish()` 和 `commit(true)`；校验失败丢弃、关闭编码器并 `commit(false)`，H.26x 下一图从 IDR 重启。HEVC IDR 携带关联的 VPS/SPS/PPS 和单一 IDR slice，P 使用已接受 PPS。H.264 Baseline/CB/Main 不因离线测试而开放；私有实验在提交前用 `cc_va_enc_set_h264_verifier()` 注册独立严格解码器，每次新 Cedar 编码器实例重置该验证器。

## 构建与离线验证

- 以 GNU Make 为入口；`make -j all` / `make -j rust` 构建驱动和 anchor，`make rust-driver` 只构建驱动。Cargo 按锁文件离线构建，保持现有无外部 crate 的依赖边界。生成的绑定和产物留在 `BUILD`，样片生成、测试、HIL 不作为生产构建依赖。
- Debian 部署包按 RSDK 的交叉构建方式在项目开发容器中执行 `make deb`。依赖统一在 `debian/control` 声明；容器启动用 `make devcontainer_setup` 调用 `apt-get build-dep`，不另写安装脚本或维护第二份包名清单。构建机可以是 amd64；Cargo、rustc 和 bindgen 在构建机运行，目标库、SDK 和 `.deb` 对应 arm64。不得用 QEMU 运行 arm64 开发容器来代替交叉构建。
- 按 [Rust 构建说明](docs/rust.md) 使用匹配的系统/SDK 头。AArch64 交叉 bindgen 用目标 sysroot 和 Clang 参数，宿主测试头单独指定；生成物需兼容板端 glibc。默认和唤醒版用独立 `BUILD`；交叉构建唤醒 anchor 的 `WAKE_RUNTIME_DIR` 是板端匹配 SDK 的实际绝对路径。进程环境选择匹配的驱动与 anchor，不混用不同构建或更改系统默认。
- 先做与改动相称的离线回归。`make rust-check` 汇总 `rust-check-codecs`、`rust-check-encode`、`rust-check-submit`；改到 VP9 P2 另跑 `make rust-check-vp9-p2`。生产实现、ABI 或链接变更核对相应 AArch64 构建、符号及无项目 C 对象。模拟、源码分析、QEMU 无设备加载和真实板验分开记录，不能互相代替。

## 实板授权与准入

- 无明确授权不运行 HIL。对 163 板，控制机上的整批操作须由 `flock -x /tmp/opencode/remote-163 <HIL命令>` 包住，从首次 SSH、传包到验收和清理结束都不释放。先取本地锁，再取板端 `~/.cedar-hil.lock`；锁被占用就阻塞等待，不轮询、不删锁、不驱逐持锁者。SSH 严格核对主机密钥；两把锁都取得后重新确认 boot、VE0/VE2 IRQ、运行时 PM、模块引用、设备持有者和其他媒体进程，再决定是否可提交。编码另核实际 CMA heap、权限与分配，不把全局空闲量当最大连续块。
- HIL 部署使用从待测源码经 `make deb` 构建的 `libva-cedarc` Debian arm64 主包，不单独复制驱动或 anchor，不用旧包代替。传输前后核对包 SHA、版本和架构；验收时确认实际加载的是该包的驱动与 anchor。包管理器安装不等于授权升级系统依赖或改变默认 VA 驱动。
- 同一批保持同 boot、运行库和配置。共享 DRM，不停 KDE；`VE0 active` 本身不等于占用或泄漏。前次进程退出/归还未证、现有 owner、异常 IRQ 或清理不明时停止提交，不靠强杀、重启或写 PM 强行准入。退出后查 IRQ、设备/模块引用和 PM，关闭临时 fd、清理本轮私有暂存；未确认清理标记 HOLD。
- 用 `LIBVA_DRIVERS_PATH` 等进程私有设置，不安装或替换系统库、改设备权限/内核绑定、改频率、启动项或 CMA 配置，也不重启，除非用户为该操作明确授权。授权板测不等于授权提交或推送；后两者分别需要用户的当前明确指示。

## 验收与性能

- 新驱动的 VA HIL 客户端只用板上未修改的 `/usr/bin/ffmpeg`，确认真正走 VAAPI/VE、无软件回退。记录 boot、内核、FFmpeg 和驱动/anchor/库的 SHA、实际加载、命令/环境和退出状态。解码吞吐用 `wrapped_avframe -f null`，无 trace、下载、显示、独立 GEM 导入或帧限；不得用自写 VA 客户端、ffplay、上屏或独立 DRM 消费冒充。原装 OMX、原生 CedarC/Tina demo、历史独立 PRIME 和原版 FFmpeg 分列。
- **先功能，后性能。** 同工况固定未转码源 SHA、真实 profile/位深/帧型与 GOP、帧数、PTS、可见/编码/分配尺寸、输出布局和消费路径；验证自然 EOF/EOS，不丢帧、不补造 PTS 或 EOS。核对 `/etc/cedarc.conf` 的 4K 自动缩放及实际 crop/pitch，不把降规格结果计为通过。
- 正确性单跑，按同一裁剪与范围逐显示帧对照像素；10-bit 明示转换规则。通常与同源软件参考比 SHA；已知并经验证的舍入差报告逐平面上限，不写成 bit-exact。MPEG‑4 压力片用同流原装 OMX 的可见像素作基准，软件差异只作诊断。测试读回不进入性能窗。
- 固定配置独立三轮，不按播放时钟限速；原版 FFmpeg 吞吐从进程启动计至退出，报帧数、各轮和中位/最慢 fps，以最慢轮是否达目标判断。编码比较固定同源像素和质量，另述提交/收包/排空的实际计时边界，分开准备、落盘及事后软解；区分压缩字节拷贝与搬运 NV12。
- 比较两个构建时固定其余条件，能配对则交错跑；客户端、sink、boot 或计时边界不同时不直接算倍速，也不用旧构建成绩代替本轮。诊断采样不当正式分数，短窗吞吐不推及显示延迟、DRAM 带宽、长期稳态或并发。
- 实测并报时长、视频包净荷平均 Mbps 和 1 秒滑窗峰值，按媒体时基计算；不以容器大小、请求码率或编码墙钟代替，不假定与厂商峰值统计同定义。码率、profile/level 合规和分辨率/fps 分别判定；越级压力、单拍和低规格基线不替代目标，不从 4K 外推 8K。
- 解码主基准是 [OMX 对照矩阵](docs/OMX-DECODE-TARGETS.md)，保留截图 15 行、11 个正向目标和未测原因。对照原装 OMX 要实际走指定硬解元素，核对同源 SHA、输出、帧数和消费路径；这与是否达到截图目标是两件事。1080p 看可见 1920×1080；原文仅写「4K」时标注项目 UHD 3840×2160 测点，手册另列具体尺寸则按原值。保留 [编码对照](docs/ENCODE-TARGETS.md)的六行和 [A733 规格](docs/A733-SPEC-PERFORMANCE.md)出处；阻断、未测、未实现和实测失败不混列。

## 第三方与分发

- 使用外部接口、只读参考实现和移植第三方代码须区分。使用本地 SDK/系统开发头和设备已有库；厂商源码、头、`.deb`、库、反编译代码、标准原件及参考代码不随仓库分发。不得修改或重新打包厂商库。生成的 ABI 绑定、板端媒体、截取码流、解码图像和实验产物留在本地；发布可复现测试脚本，不夹带输入。
- 许可不明或不兼容的代码不引入，署名不能替代授权。获准引入或改写时，在相关文件保留原作者及版权声明，注明上游、固定版本、文件和改动范围，按原许可附许可证/NOTICE，并登记 [第三方来源](docs/THIRD_PARTY.md)。发布任何二进制仍按实际链接组件（含 Rust 标准库）履行许可义务；本规范不授予发布许可。
