# libva-cedarc

A733 / Cubie A7A 的纯 Rust VA-API 后端，使用设备已有的 CedarC 2.0 用户态库。
解码直接写线性 NV12 DMA-BUF，支持经验证布局的 PRIME2 导入、导出与表面复用。
项目开发、板测和分发规范统一见 [AGENTS.md](AGENTS.md)。

解码对标见[官方 OMX 实测表](docs/OMX-DECODE-TARGETS.md)，另有[影响 VA-API 达标的性能与接口问题](docs/ALLWINNER-PERFORMANCE.md)。
另见[板端 HIL 数据](docs/HIL-MATRIX.md)、[芯片手册辅助规格](docs/A733-SPEC-PERFORMANCE.md)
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
Debian arm64 的本地 `make deb` 入口见[打包说明](docs/DEBIAN.md)。

固定 VP9 Profile 2 UHD60 IVF 的已验配置在 `-i` 前加 `-nofind_stream_info -threads:v 1`。
完整工况与 `0.1.0-11` 的吞吐见[输入线程对照](docs/OMX-DECODE-TARGETS.md#vp9-p2-的实际提交与输入解码线程)。

### 软件帧上传后编码（可选）

从软件帧输入时，原版 FFmpeg 可用 `format=nv12,hwupload`。在匹配编码库且用户可访问 VE2
和受支持的 CMA heap 时，驱动自动上报 AVC High 和 JPEG Baseline。FFmpeg 通过标准 VA
派生图像把帧直接写入最终 CMA，无需设置编码或上传开关。
输入布局和编码限制见[编码矩阵](docs/ENCODE-TARGETS.md#验收口径)。

```sh
LIBVA_DRIVER_NAME=cedarc_rs LIBVA_DRIVERS_PATH="$PWD/build/rust" \
ffmpeg -nostdin -vaapi_device /dev/dri/renderD128 -i input.mp4 -map 0:v:0 -an \
  -vf 'format=nv12,hwupload' -c:v mjpeg_vaapi -global_quality 50 -f mjpeg output.mjpg
```

这是 MJPEG Q50 的软件上传用法，不是零拷贝。已用原版 FFmpeg 实板验证 320×256 的
60 帧 Q50 正例，核对实际量化表及全帧严格软解；不外推其他尺寸、质量或吞吐。
AVC High `h264_vaapi` 的 720p 与 1080p 软件上传也已通过 [同类功能验收](docs/ENCODE-TARGETS.md)。
3840×2160 High L5.1 的已验配置使用 30 fps、GOP30、单片 I/P、请求 CBR 8 Mbps 和 `-async_depth 1`。
完整命令和实测见 [AVC High UHD 软件上传](docs/ENCODE-TARGETS.md#原版-ffmpeg-软件上传avc-high-uhd-l51)。
3840×2160 MJPEG Q50 软件上传同样不需 UHD 开关，配合 `-async_depth 1`。
见 [MJPEG UHD 实测](docs/ENCODE-TARGETS.md#原版-ffmpeg-软件上传-mjpeg-uhd-q50)。
已有合规 CMA DMA-BUF 的生产者仍应使用原 PRIME2 直导，不用 `hwupload`。

### HEVC Main10 的可选唤醒构建

这是独立的 opt-in 构建；适用码流和资源约束见 [AGENTS.md](AGENTS.md#解码与缓冲区)。
`CEDAR_LIBRARY_DIR` 是匹配的九库 SDK；交叉编译时，`WAKE_RUNTIME_DIR` 必须指向
板上该 SDK 的实际绝对路径（板上原生构建可省略）。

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

## 仓库布局

| 目录 | 内容 |
|---|---|
| `src/` | Rust 码流转译、VA、DMA-BUF、运行库装载及 CedarC 资源管理 |
| `native/`、`native/ffi/` | bindgen 的 ABI 头文件和链接符号表，无 C 实现 |
| `mk/`、`tools/` | Make 构建规则和只读 ABI 校验工具 |
| `tests/`、`docs/` | 离线回归、ABI 测试夹具、实机矩阵和接口边界 |
| `archive/c-reference/` | [已退役 C 对照版的可恢复源码快照](archive/c-reference/README.md)，不参与编译 |
| `archive/pre-pure-rust/` | [迁移前源码、替换的测试与历史客户端](archive/pre-pure-rust/README.md)，不参与编译 |

`make rust-check` 运行离线回归。另见[五项解码快速 HIL](docs/OMX-DECODE-TARGETS.md#纯-rust-快速-hil原版-ffmpeg无读回)
和[第三方来源](docs/THIRD_PARTY.md)。
