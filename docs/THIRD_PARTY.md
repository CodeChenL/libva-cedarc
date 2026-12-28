# 第三方来源与分发范围

本文区分**使用外部接口**、**阅读过的实现**和**复制或改写的代码**。列出某个项目不表示它的作者参与了本项目，也不表示该项目的许可证覆盖本仓库或授予厂商库的分发权。

| 来源 | 在此项目中的用途 | 分发边界 |
|---|---|---|
| [Intel libva 2.22.0](https://github.com/intel/libva/tree/2.22.0/va)：`va.h`、`va_backend.h`、`va_drmcommon.h`、编解码参数头 | 编译时包含 VA 驱动 ABI、profile 和 PRIME 描述符声明 | 由系统开发包提供；不复制头文件。各头中的 Intel 等原作者声明及许可保留在原包。 |
| [FFmpeg n7.1.5](https://github.com/FFmpeg/FFmpeg/tree/n7.1.5)：`libavcodec/vaapi_h264.c`、`libavutil/hwcontext_vaapi.c` 及公开 API | 核对客户端提交行为；验收客户端链接发行版 FFmpeg；测试调用本机 `ffmpeg` 和 `libx264` 编码器 | 不随本项目分发库、可执行文件或 FFmpeg/x264 示例代码。各组件以对应版本和构建的许可为准。 |
| [GStreamer 1.26.2](https://github.com/GStreamer/gstreamer/tree/1.26.2/subprojects/gst-plugins-bad/sys/va) | 历史只读诊断曾检查 GstVA HEVC/VP9 输出格式协商。按现行规则不得修改 VA 客户端，客户端补丁已移除，不随仓库分发，也不作为当前方案 | `sys/va` 原文件保留 Igalia、Collabora 及 Víctor Jáquez、Nicolas Dufresne 的声明。 |
| Debian `gst-plugins-bad1.0 1.26.2-3+deb13u3` 的 `gst-libs/gst/codecparsers/gsth265parser.c` | 本地候选补丁调整 H.265 Annex B 识别的两处起始码扫描，源码校验、构建和差分命令见 `.qa/hevc-main8-first-read/nal-scan/candidate/README.md` | 原文件保留 Intel Corporation 和 Sreerenj Balachandran 的版权声明及 `LGPL-2.0-or-later` 许可。候选源码包、补丁副本和库留在本地实验目录。 |
| [GStreamer VA-API 1.26.2](https://github.com/GStreamer/gstreamer/tree/1.26.2/subprojects/gstreamer-vaapi) | 历史只读诊断曾检查 `vaMapBuffer2(READ)` 和输出协商。按现行规则不得修改 VA 客户端，客户端补丁已移除，不随仓库分发，也不作为当前方案 | 原文件保留 Splitted-Desktop Systems、Intel Corporation 及 Gwenole Beauchesne 的声明。 |
| [Allwinner G2D UAPI usage guide](https://github.com/Ronin-1124/allwinner-g2d-usage-guide) 与本地 A733 Linux BSP 的 `sunxi-g2d.h`、`g2d_rcq` KMD | 只读核对 `G2D_CMD_BITBLT_H`、NV12 格式、pixel-alpha、DMA-BUF fd 和同步 ioctl 语义；Rust 侧结构和调用为本项目实现 | 不复制该指南或 BSP/KMD 源码，不随仓库分发内核实现。内核 UAPI 头保留其 GPL-2.0-or-later WITH Linux-syscall-note 声明，本说明不授予其它实现的分发许可。 |
| libdrm 2.4.124、Linux DMA-BUF / DMA-HEAP UAPI | 使用系统头；测试通过 PRIME 导入、DMA-BUF CPU 读同步验证互操作 | 不复制 libdrm 或 Linux 实现。 |
| Allwinner Tina `platform/allwinner/multimedia/libcedarc_v2.0`（本地 SDK `243f2cb`）、A733 `libcedarc-dev-2.0.0-arm64`（Debian 包版本 `1.0.7`） | SDK 头用于编译；链接或加载设备上已有的用户态库；参考厂商 FBM 接口、布局和释放顺序 | 不随仓库分发 SDK 源码、头、`.deb`、`.so` 或反编译所得代码。`vdecoder/fbm/fbm.c` 明示 © 2008–2016 Allwinner Technology Co. Ltd.、All rights reserved，作者栏为 xyliu；不能把能读到源码解释为获准移植或分发。 |
| [libva-v4l2-request](https://xff.cz/git/libva-v4l2_request)，本地基线 `cac6ece0e23ac1f944dd3af266680aff0c3184df`，另有本地改动 | 对照驱动加载和 PRIME 行为；其板端测试记录用于识别 Chromium 预先导出 surface 的要求 | 上游 `src/driver.c`、`src/surface.c` 声明 © 2026 Ondrej Jirman，`GPL-3.0-or-later`。这是参考实现，不应把其实现复制进本驱动后仅在此署名。 |
| ITU-T H.264 / H.265 | 码流语法和术语依据 | 不分发标准文档、参考编解码器或样例实现。 |
| ITU-T H.263、T.81 / ISO/IEC 10918-1、H.262 / ISO/IEC 13818-2、[VP8 RFC 6386](https://www.rfc-editor.org/rfc/rfc6386)、VP9 Bitstream Specification | H.263 短头、JPEG、MPEG‑2、VP8、VP9 适配的语法依据；libvpx 用于生成测试流和验证解码参考状态 | [JPEG 编码校验](../src/va_encode.rs)使用 T.81 Annex K 的两张示例量化表，历史源码归档也含这些数值。不附标准文档、参考编解码器或外部测试工具。本说明不授予这些表的再分发许可。 |
| [RadxaOS-SDK/rsdk](https://github.com/RadxaOS-SDK/rsdk)，打包基线 `a5af21587631136fc0860791a923c81178defaea`，模板更新 `ed21ac197bc387d94bfcff540e0176dfb1a24ec5` | 使用 `src/share/rsdk/infra-package/template.jsonnet` 及其 `common` 引用生成已有仓库的六个工作流、Dependabot、开发环境和打包配置。分支、SDK、交叉构建及发布适配见[打包说明](DEBIAN.md)。 | 未采用生成器给新项目填写的发布许可证；该模板的来源记录不构成本项目或其依赖的发布授权。 |

**样片：** 板端 Big Buck Bunny / Jellyfin 文件仅用作用户提供的本地测试输入。原片、截取的码流和解码图像不随仓库发布。可复现的小型合成测试使用 `tests/make-fixture.sh` 在本地生成。

**流式实现：** Rust FBM 适配层只链接设备已有的厂商 ABI。Makefile 构建项目自己的动态库；它不复制厂商 FBM 源码，也不改写或重新打包厂商二进制。H.264/H.265 转译按码流语法和 VA 参数编写；FFmpeg/x264 仅用于接口对照、制备测试或验证，未移植其编解码器实现。已归档的旧板测客户端通过公开 FFmpeg、libva、libdrm 接口实现测试。

**引入与分发规则**统一见 [AGENTS.md](../AGENTS.md#第三方与分发)。本项目自身的发布许可证尚未指定，本文不授予额外许可。

**Rust 构建：** `src/` 是本项目的用户态逻辑；bindgen 从本地 SDK 和 libva 头生成 Rust ABI
声明，不包含 Allwinner 的 codec 实现，生成文件不随仓库分发。Cargo 无外部 crate
依赖。动态库使用 Rust 工具链的标准库，发布二进制时仍须按实际链接版本保留
[Rust 工具链的许可证及第三方声明](https://github.com/rust-lang/rust/tree/master/LICENSES)；
“无外部 crate”不等于“产物无第三方许可义务”。
