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

运行示例见 [README 的原版 FFmpeg 命令](../README.md#编译与使用)。

自动使用经过校验的同目录 anchor 和运行库，不需要设置 `LIBVA_CEDARC_MODE=stream`。
分目录布置可用绝对路径 `CC_CEDAR_STREAM_LIBDIR` 覆盖；`LIBVA_CEDARC_MODE=legacy` 只用于回退旧 AVC CB 路径。
没有可用的流式 anchor 时回到同一旧路径，不据文件名放行未校验的库。
MJPEG Baseline 4:2:0 单扫描、VP8 v0、VP9 和 MPEG‑4 单包 I/P
按相应运行库与码流限制自动开放。MPEG‑2 Simple 的小图正例用 EOS 完成独立 I 图，不证明连续流可用，
仅在 `LIBVA_CEDARC_MPEG2=1` 下供实验。已验证的 AVC High、JPEG Baseline 编码（含已验 UHD 子集）
需匹配的编码库和可访问的 VE2/CMA，不需编码或 UHD 开关。HEVC Main 编码没有原版 CLI
实板正例，仍只供 `LIBVA_CEDARC_HEVC_ENCODE_EXPERIMENTAL=1` 显式实验。

VP9 Profile 2 只接受已验证的 3840×2160 真 10-bit 子集。加载 VP9 解码接口不代表出图成功：
必须取得实际 split‑10 布局，只读 PRIME2 才能导出同一自有对象的高 8 位 NV12 平面。
不接受外部导入作为 P2 解码目标，也不启用第二输出。
当前只验证了受限的显示帧路径。`0.1.0-6` 对这一 P2 路径最多保留 11 个已归还空闲映射，
不改变 backing、归还或回收条件。原版 FFmpeg 同片三对 `-f null` 中位／最慢从 4 槽的
45.751/44.833 到 11 槽的 51.611/51.589 fps，仍未达 60；与历史独立 DRM 导入分列，
不扩大支持的码流范围。详见 [对照矩阵](OMX-DECODE-TARGETS.md)。

源码构建的 HEVC Main10 3840×2160 I/P 路径要求 `CC_CEDAR_HEVC_RUNTIME_DIR` 指向
[`native/runtime_hevc.h`](../native/runtime_hevc.h) 校验的匹配库目录。
用 `make rust-anchors ANCHOR_CODECS=h265-matched CEDAR_LIBRARY_DIR=绝对目录` 构建匹配 anchor；
链接时的绝对运行库目录必须与进程使用的目录相同。
[Debian 普通包](DEBIAN.md#二进制内容)可自动选择包内固定路径，仍核对九库依赖闭包和实际加载位置。
只导出同一对象的高 8 位 NV12，
不增加第二份整帧。该路径合成 High tier L5.2；只在同一 backing 确实忙、独立 IDR 已验证且旧写入和
显示归还均完成时，允许一次重试。近百兆 I/P 样片 120 帧像素正确，未达 60 fps。
主线不开放 B 帧；原片重排参数已知的实验结果另见对照矩阵。
匹配的 I/P 默认用四字节大端长度前缀（不加尾 AUD）及空闲 IOVA 复用。
可分别以 `LIBVA_CEDARC_HEVC_IP_LENGTH4=0` 和 `LIBVA_CEDARC_HEVC_IP_IOVA_REUSE=0` 关闭做诊断；
关闭 length4 时不默认复用 IOVA。普通构建最多留 4 个已归还映射，唤醒构建仅对合格上下文放宽到 11。
不增整帧、不延长未归还表面的写权限。`0.1.0-4` 同片原版 FFmpeg 板验，两配置各 120/120
全帧高 8 位、PTS、EOF 正确；交错三对无读回的中位/最慢为普通 38.978/37.157、
可选唤醒 47.498/45.697 fps，均未达 60。这是整配置差值，详见[对照矩阵](OMX-DECODE-TARGETS.md)。

HEVC Main8 要求同一匹配 SDK，限 3840×2160 单片 IDR/I 和 P，使用单主线性 NV12。
驱动默认以四字节大端 NAL 长度提交完整 AU，无需启用 Main8 或长度前缀。
仅对照 Annex B 时设置 `LIBVA_CEDARC_HEVC_MAIN8_LENGTH4=0`。
与历史 Annex B 对照使用相同的同步完成和四槽空闲 IOVA
复用。只有 SDK 与显示都归还同一 backing 后才保留映射。

原版 FFmpeg 已验证 Annex B 25 fps 短片 40/40 帧及近百兆 UHD60 样片 120/120 帧。
后者的同一隔离驱动用两种分帧各通过 120/120 全尺寸 NV12、PTS 和自然 EOF。三对无读回
计时中位／最慢由 33.522／33.075 提高至 41.722／41.711 fps，距离目标仍有 18.289 fps
（按最慢轮）。[分帧 A/B 记录](OMX-DECODE-TARGETS.md#main8-四字节-nal-长度前缀)

`LIBVA_CEDARC_MAIN8_IOVA_STATS=1` 仅在退出时输出映射计数。

MPEG‑4 ASP 使用同命名空间的 XVID 插件、辅助库与解码接口，仅支持 1920×1080 单包 I/P；
不开放 B 帧、packed、qpel、量化矩阵或 resync。原版 FFmpeg 与同流通用 OMX
的 300/300 可见像素一致，越级压力片不计 L5 合规。实测见[对照矩阵](OMX-DECODE-TARGETS.md)。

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
全尺寸 NV12、PTS 和自然 EOF 均通过；无读回三轮吞吐见[快速 HIL 矩阵](OMX-DECODE-TARGETS.md#纯-rust-快速-hil原版-ffmpeg无读回)。
