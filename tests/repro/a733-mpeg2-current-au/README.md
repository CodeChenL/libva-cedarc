# 请协助确认 A733 CedarC 的 MPEG‑2 单 AU 完成接口（`eos=0`）

全志 CedarC / 视频解码团队：

我们在 Cubie A7A（A733）上通过 VA-API 对接 CedarC。希望在 `vaEndPicture` 返回前，确认当前访问单元（AU）已由硬件解码到指定的目标表面。此时调用方只交付了当前 AU，后续图片还需继续解码。请问 A733 的 MPEG‑2 Main 解码器支持按**当前 AU 的长度**确定图像边界并完成这次解码吗？

若现有 SDK 支持，烦请提供接口名、所需版本、初始化参数和最短调用示例，包括如何在 `eos=0` 下等待或查询该 AU 的完成状态，如何识别对应的 FBM 图，以及何时可归还或重用表面。I/P/B 的显示重排可以延后，我们需要确认的是当前目标的解码完成。如果需更新 SDK，请提供配套的 arm64 头文件、解码器与 SBM/FBM 运行库版本和获取途径。如果该型号的 MPEG‑2 插件必须读取下一图起始码，也请明确说明。

纯 I/P 的 Simple 子集已能通过重复序列头和序列扩展在 `eos=0` 下完成。
[ITU-T H.262 的视频序列语法](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-H.262-201202-T%21Amd4%21PDF-E&lang=e&type=items#page=21)
要求序列头后的第一张图是 I 或 P，因此这条路径无法覆盖下一张图为 B 的通用 Main 码流。
下面的复现保留 Main 原始包，便于核对 SDK 对包边界的处理。

## 两包实测

环境为 A733、arm64 Linux `6.6.98-16+edid1-aw2511`、板端 `libcedarc-dev-2.0.0-arm64` 包版本 `1.0.7`。输入是 1920×1080p30 MPEG‑2 Main@High。使用一个原生解码器实例、SDK 自有 FBM、YV12 主输出。`bIsFramePackage=1`，两包均一次提交，`bIsFirstPart=bIsLastPart=bValid=1`。从首包到次包之间保留同一实例和 FBM，每次 `DecodeVideoStream` 的 `eos` 均为 0。

| 步骤 | 板端实际结果 |
| --- | --- |
| 提交 AU1，228,735 B，SDK PTS 33,333 µs | 提交成功。首次解码返回 `OK (0)`。下一次调用已取得非空 FBM 图，扫描返回 `next=NULL`，解码返回 `NO_BITSTREAM (5)`。FBM 总数 2、空闲 1、可显示 0。 |
| 保持输入不变，再解码一次 | 扫描仍返回 `next=NULL`，解码返回 `5`，可显示 0。 |
| 提交真实 AU2，606,529 B，SDK PTS 133,333 µs | 下一次扫描命中 AU2 偏移 0 的序列头 `00 00 01 b3`。同次解码返回 `KEYFRAME_DECODED (3)`，可显示 1。 |
| `RequestPicture` 并归还 | 取得第一阶段的同一张 FBM 图，PTS 33,333 µs，裁剪为 1920×1080，图像错误标志为 0。`ReturnPicture` 返回 0。 |

上述扫描结果来自板上对 `Mpeg2JudgeNextStartCode` 的独立观测。附件客户端用公开调用打印 `decode`、`picture_request`、`picture_return` 和 `result` 事件，可直接复现输入与输出的对应关系。判断当前 AU 能否独立完成，请看 **`submitted_aus=1` 时的返回值**。整个进程退出 0 表示两包实验成功执行到停止点。

## 如何复现

**1. 在开发机生成两个输入包。** 需要 Python 3、FFmpeg 和 ffprobe。脚本用 `testsrc2` 和固定种子生成输入，然后按 MP4 的实际包位置提取原始字节并校验 SHA-256。已验证的生成环境是 x86_64 Linux、FFmpeg 8.1.3、GCC 15.3.0。使用 Nix 时可通过 `nix shell 'github:NixOS/nixpkgs/0f719c36e041c09407811aca0c4a4af29d5beaa7#ffmpeg-full^bin'` 进入对应环境。

```sh
python3 prepare_input.py
```

已有原片时也可运行 `python3 prepare_input.py --source mpeg2-main-hl-1080p30-180f.mp4`。实测原片 SHA-256 为 `275eae1bbef47ef2b77b9f92d0b8dadf2f13f02502e36d6b17fc1354b2951d81`。两个包分别位于文件偏移 44 和 228,779，由脚本校验以下摘要。

```text
27a04aa9d4cb0e1ad3228ed59508620f1158a5faeb3c659a2c981f8817c5d033  au1.bin
e0efd3f4f1d7ceffcd252b046961861004ac7f12ec4047d0e73c54e7c9d719e9  au2.bin
```

**2. 用匹配的 CedarC 开发头和 arm64 库编译。** 在有交叉工具链的开发环境执行 `make`。在装有开发头的 arm64 板上可执行 `make CC=cc`。`SDK_INC`、`SDK_LIB` 可在 `make` 命令行指定。客户端按实测 ABI 检查结构体，以系统的 `/usr/lib/aarch64-linux-gnu/libawmpeg2.so` 注册插件。

**3. 在空闲 A733 板上运行。** 将 `replay`、`au1.bin` 和 `au2.bin` 放在同一目录。使用具备 VE 和内存分配设备权限的账号。

```sh
./replay au1.bin au2.bin > replay.stdout 2> replay.stderr
grep -E '^\{"event":"(decode|picture_request|picture_return|result)"' replay.stdout
```

回复时请附两包各阶段的解码返回值、对应表面的完成信号和实际加载的运行库版本。用于核对现有环境的部分库 SHA-256 如下。

```text
ec47b638c4f3880689d2b148579a32548edcd371d9ff8ff4dcbee82ca9473f9e  libvdecoder.so
f93ffabbb28c314769fbaaa0b2432b1cca4f4f5f160a9767fba00a76a37863de  libawmpeg2.so
0bba9af82a6ed76a06ee5c5894ebf75bef6c42aeea0a9026035331aa6f808151  libsbm.so
711db0ea30a1a04a43fb95cc6f91cc4a301bb074d03a5270c52b8669ed5e29a7  libfbm.so
abfea1fa75f6a3ca5413d16eb69fcb87692f3e3b6552d83a222a998e909cef82  libvideoengine.so
```

## 收到接口后的验收

目前板上原版 FFmpeg 7.1.5 走 `VAProfileMPEG2Main / VAEntrypointVLD` 时，首个 `vaEndPicture` 返回 `VA_STATUS_ERROR_DECODING_ERROR`，交付 0/180 帧。相同 SDK 允许继续供包、只在真实流末排空时，原始流与 VA 重建流各自的 180 个显示 PTS 和全部可见 Y/U/V 样本均与原装 OMX 匹配。

收到单 AU 完成接口后，我们将先验证单独提交 AU1 时的硬件完成和目标绑定，再用原版 FFmpeg 通过标准 VA 路径自然解码至 EOF。功能验收按原始 PTS（时基 1/15360）比较 180/180 帧的显示顺序和 1920×1080 可见 Y/U/V。这段 180 帧短片只用于功能验收。测吞吐时另选同类、足够覆盖末 300 个输出间隔的完整片源，先复核像素与帧序，再在同一 boot 上按 VA/OMX、OMX/VA、VA/OMX 交错测试。VA 用 `wrapped_avframe -f null` 和实时 `-progress`，原装 `omxmpeg2videodec` 用 `fakesink sync=false` 的输入 buffer 单调时钟。分别报告各自三轮尾速、中位数和最慢轮，保留不同消费路径的说明。
