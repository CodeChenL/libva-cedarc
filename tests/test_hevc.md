# HEVC Annex B 转换：本机复核

在仓库根目录运行；系统已有 libva 开发头时可不设置 `HOST_VA_CFLAGS`。
下面是纯本地测试，不打开真实 VA 设备：

```sh
make rust-check-hevc HOST_VA_CFLAGS='-isystem .qa/va/usr/include' \
  FFMPEG=/path/to/ffmpeg-7.1.5
```

- 单测覆盖既有 I/P 与 B 头：列表修改后的 L0/L1、L1
  collocated index、保留但不用的正 POC 参考及错误 VA 参数拒绝。
- `test_hevc_reorder.sh` 用 libx265 生成无加权 B、两 GOP 的 Main8
  样片。FFmpeg 8.1.3 的 VA 长格式请求交给仅接收普通文件的假 sink，
  不调用原 VA 驱动。比对原流与重建流的 24 个 VCL EBSP 和按显示顺序的
  24 个唯一 CPU 解码像素 MD5；14 个 B 提交各验证 L0、L1、正参考标志及
  POC 错配会被拒绝。不验证硬件输出或吞吐。
- `cc_hevc_au` 仍为 I/P 低延迟路径；`cc_hevc_au_reordered` 仅支持
  逐行 Main8、单层/单 temporal layer、单 slice，接受无加权 B TRAIL
  及正负 POC 的非预测内联短期 RPS。使用重排入口时整个流（含 IDR/I/P）
  都须使用它；VA 不提供实际的重排深度，VPS/SPS 使用 DPB 上界，可能
  增加输出延迟。本地重排入口未接入驱动。两入口均拒绝 SPS 索引或预测
  RPS、长时参考、tile、加权预测。重建也不保留 VA 未提供的 crop/VUI/timing。
- 文件按 H.265 语法和 libva API 独立实现；FFmpeg 是调用方和验证工具，
  未复制 FFmpeg、HM、x265 或标准默认矩阵。启用 scaling lists 时读取
  VA 提交的有效 IQ 矩阵。

历史 I/P 对照：`test_hevc_capture.sh` 需本机真实 VA 设备；先运行
`make rust-test-binaries`，再将 `CC_TEST_VA_CAPTURE` 指向生成的
`build/rust-check/test_hevc_capture.so`。本次未运行。
此前 FFmpeg 8.1.3 的 3840×2160、无 B 样片逐帧 CPU 解码 hash：
Main 40/40、Main10 4/4 一致。

## CedarC H265 anchor：只读评估

证据是 `.qa/stream/vendor/` 同批本地 SDK 二进制，非上板运行。复核：

```sh
readelf -d .qa/stream/vendor/libawh265.so | grep NEEDED
strings .qa/stream/vendor/libawh265.so | grep -E 'one output|two output|second fbm'
strings .qa/stream/vendor/libfbm.so | grep -i lower2
aarch64-linux-gnu-objdump -d --disassemble=HevcSetNewRef .qa/stream/vendor/libawh265.so
aarch64-linux-gnu-objdump -d --disassemble=GetBufferSize .qa/stream/vendor/libvideoengine.so
```

- H265 `HevcSetNewRef` 有 Primary/Secondary 两条 `FbmCreate`、`FbmRequestBuffer`
  路径（此构建的 `0x9c34`/`0x9d90` 和 `0x9e5c`/`0x9e8c`）。one-output 的
  FBM 数量还受 DPB、reorder 和额外缓冲影响；不能假设只会调用一次 FBM
  hook。代码还有 3840/2160 临界分支，但仅据静态分析不认定目标配置会开
  Secondary。首次 HIL 需确认实际 FBM identity、选择的输出及请求计数。
- `GetBufferSize` 的线性路径在 align=0 用 16，否则按传入的 alignment
  对宽高取整。若确认 Primary 是 3840×2160 的线性 NV12 且实际采用
  32/64 对齐，候选 pitch 为 3840、Y rows 2176、UV offset 8,355,840，
  NV12 最少 12,533,760 字节，不含额外分配开销。这不是 H265
  `VideoPicture` 的实测值。先观察 `nWidth/nHeight/nLineStride/nBufSize`、
  crop、虚拟和物理平面差值；H264 锚点的 32 对齐公式不能直接视为契约。
- `vbasetype.h` 的 `PIXEL_FORMAT_AW_NV12_10BIT` 与 P010 枚举是不同格式；
  `VideoPicture` 有 `b10BitPicFlag` 和 `nLower2BitBuf{Offset,Size,Stride}`。
  带 split10 标志的原始描述符不能直接改标签导出。若同一对象的高 8 位两平面
  实测符合线性 NV12，可显式导出只读视图，保留并验证低位尾区和参考生命周期，不要求 P010。
  已在匹配库的原生短流观察到同对象 split10，但尚未验证 HEVC 的像素与 VA 绑定。

最小迁移（在 H264 HIL 后）：(1) 私有 anchor 加 `libawh265` 依赖并在
同一命名空间按 codec 初始化 `CedarPluginVDInit`；保持现有 H264 行为。
(2) driver 接 HEVC base 长格式 picture/IQ/slice、验证数据 span，调用
`cc_hevc_au`，失败不提交；仅 opt-in Main8，初始化 H265 + frame package，
分别配置 HEVC 大小上限及 VBV/AU 预算（现有 VBV 2 MiB）。
(3) 先验证 Primary 单输出、线性 NV12、无缩放/旋转/AFBC，按实测布局
调整 surface 尺寸/offset；如果存在 Secondary，必须按 FBM identity 区分
重建引用和显示输出，不能复用「下一次 request 就是目标」假设。
(4) 在开能力前验证 IDR→P、多 GOP、reference 生命周期、逐帧 hash、
DMA-BUF 导出和持续吞吐。`cedar.c` 和板环境未修改。
