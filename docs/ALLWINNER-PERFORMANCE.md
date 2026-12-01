# A733 VA-API 实现与最新板测

`libva-cedarc` 是 A733 的 Rust VA-API 后端。原版 FFmpeg 通过标准 VA-API 调用驱动，驱动使用系统 CedarC 用户态 SDK，通过 VE0 解码、VE2 编码。

## 当前实现

- HEVC Main10 解码开放已验证的 UHD I/P 子集。驱动根据 VA 图像参数和切片数据组装访问单元（AU），默认按四字节 NAL 长度提交。驱动在 CedarC 帧缓冲管理器（FBM）的取图回调中绑定 VA 表面。`vaEndPicture` 确认当前 AU 实际解码完成并核对绑定后才返回成功。
- 解码直接写入单个主输出 DMA-BUF。驱动将 Main10 对象中的高 8 位 Y 和交错 UV 作为全尺寸线性 NV12 通过 PRIME2 只读导出，低 2 位保留给参考图。驱动核对实际裁剪、步长和偏移，并在 SDK 和显示侧均归还表面后复用同一对象的 IOVA 映射。
- 编码开放 AVC High 和 JPEG Baseline 的已验子集。满足布局与连续性要求的外部线性 NV12 CMA DMA-BUF 经 PRIME2 直接导入，VE2 读取同一个对象。软件输入通过 FFmpeg `hwupload`，经 VA 派生图像直接写入最终的 CMA 缓冲。

## 最新板测

2026-11-30，Cubie A7A 使用 Tina 1.5.5 的 A733 Debian 系统 SDK（arm64，包版本 `1.0.7`）、`libva-cedarc 0.1.0-13` 和板上原版 FFmpeg 7.1.5。

HEVC Main10 I/P 样片为 3840×2160p60，视频净荷平均 95.45 Mbps、1 秒峰值 98.81 Mbps。VA-API 硬解输出 **120/120 帧**全尺寸线性 NV12，逐帧匹配软解高 8 位参考，PTS/DTS 与源一致，自然 EOF。

`wrapped_avframe -f null` 从进程启动计至退出，三轮分别为 **47.600、47.582、48.536 fps**，中位 **47.600 fps**、最慢 **47.582 fps**，低于 60 fps 目标。

## 当前问题

1. 请提供上述 Main10 工况在全尺寸线性 NV12 输出下达到 UHD60 的原厂复现命令，注明 SBM 模式和 AU 提交方式。调用方可能在提交下一 AU 前同步当前图，驱动在 `DecodeVideoStream(eos=0)` 返回 `NO_BITSTREAM` 时进行有界重试。SDK 是否提供等待或查询当前 AU 完成的接口？
2. Main10 B 帧仍需解决重排和表面归还。标准 VA 提交缺少原 SPS 的精确重排上限。请说明推荐的重排配置、真实流末的排空顺序，以及如何确认解码和显示两侧均已归还同一表面。
3. SDK 头中的 `VideoPicture.pMetaData` 是 `void *`。当前 SDK 是否提供接口，在首次解码前查询指针所指对象的元数据 ABI 版本或容量？
4. 请提供 AVC High UHD30 的原厂复现命令，注明输入布局、是否计入软件上传、在途帧数和取包方式，以及哪个返回值或 fence 表示输入 DMA-BUF 可以复用。
