# A733 当前缺陷和验证缺口

**2026-12-25 主树复核**详见[原版 FFmpeg 同板比较](HIL-MATRIX.md)。
163 板本次启动运行 `6.6.98-35+mmul0-aw2511`，缺少 `/dev/g2d`。
在这一环境中，VideoProc 不上报缩放和旋转标志，非等尺寸缩放返回
`VA_STATUS_ERROR_UNIMPLEMENTED`。下文 G2D 裁切、缩放、旋转和 CSC
数据来自此前有该设备的环境。普通解码和 PRIME2 导出不要求 G2D。
本次[直接导出与等尺寸处理](HIL-MATRIX.md#prime-导出与-videoproc)分别通过
4,314 帧 DRM_PRIME 输出和 96 帧真实 VideoProc 调用。仍缺独立 GPU 生产者的
写入 fence 与消费时序验证，不能用无显示吞吐判定 mpv 的实际呈现。

编码仍有两处性能风险。与 v56 相比，[1080p HEVC 的 600 帧连续组](HIL-MATRIX.md#1080p-编码尾速)
中位尾速低 5.56%，逐对变化中位为 −2.36%。全部 18 对的中位低 2.41%，
1,800 帧长片六对则高 0.97%。[UHD AVC 编码](HIL-MATRIX.md#uhd-上传与直接导入)
的普通上传与直接导入最慢分别为 28.238 和 29.985 fps，仍未稳定达到 30 fps。
HEVC 的三项 SDK 参数替换和 UHD HEVC 尚未开放的限制继续保留。
完整历史见[解码对照](OMX-DECODE-TARGETS.md)和[编码对照](ENCODE-TARGETS.md)。

**此前实测（2026-12-11）** 当时 KWin 会话的 VA PRIME2 + `dmabuf-wayland`
零拷贝播放已闭合；历史 external-only 拆分失败不再适用。其余基础能力边界维持结论；
GstVA 解码环境问题已校正，GstVA 编码默认请求仍有一项客户端/SDK 边界，
pure Baseline UHD另有一项FFmpeg/mpv客户端profile边界。
VP9 P0已覆盖1080p60长流和精确UHD60，并在600帧UHD60上达到
**77.533／77.084 fps**尾速，另有一项stock`vavp9dec`/IVF协商边界。
VP9 P0／MPEG‑2 Simple 的只读 `vaDeriveImage` 已在离线门禁闭合。
单对象线性 NV12 PRIME2 imported surface 的原对象同步读写 derive 与
PRIME2 export 也已在 v40 闭合；不分配替代 backing，CPU image
READ/WRITE 均直接映射原可读写 DMA-BUF，READ_ONLY、WRITE_ONLY 与
READ_WRITE 导出均保持原对象。
MPEG‑2 Simple 320×256 全 I 的 96 帧标准 mpv `dmabuf-wayland` 播放门也已通过。
2026-12-10 起 MPEG‑2 Simple 默认开放 ≤704×576 的逐行连续 I/P；
原版 FFmpeg 704×576 60 帧通过，Y/UV 对软件参考最大绝对差均为 2。
HEVC Main10 old-GOP reset 的返回证据已闭合，600 帧 IOVA 由
`100/100/501` 降为 `3/3/598`，同 boot 尾速提升 8.04%／9.44%。
标准 VPP 的线性 NV12 crop/scale 已由 G2D 打开，stock FFmpeg、
GStreamer 和 mpv 显式 `scale_vaapi` 均通过，VPP 输出可只读 PRIME2
导出。NV12 的 90／180／270 度旋转和 H/V 镜像也已通过 G2D rotate
engine，1080p 七方向与同源硬件解码后的软件变换逐字节相同。显式
SDR BT.601/709/2020 non-constant matrix+range CSC 已通过 direct、
VA C ABI、stock FFmpeg 四象限和 mpv `dmabuf-wayland`。
rotation/mirror+CSC 已由 C ABI 通过，路径增加第三个缓存 NV12 pass。
HDR transfer、primaries、tone mapping 和 metadata 转换仍拒绝。四个独立
VideoProc context 现可并存，stock FFmpeg 连续串接四个 VA VPP filter
已完成门禁，第五个 context 仍明确返回 `MAX_NUM_EXCEEDED`。
4K→1080p 缩放和 UHD 同尺寸 rotate/flip 仍受 G2D scaler 同步完成
成本限制；mapping cache 已启用，记录见 `../linux-aw2511/mpv.md`。
H.264 的精确 3840×2160 和4096×2304 Baseline／Constrained Baseline／Main／High解码
已开放，精确 UHD 的已归还 IOVA 映射复用也已默认启用，最终采用8槽。
pure Baseline UHD已通过stock GStreamer全像素门；原版FFmpeg/mpv
在自身profile66 hardware表中拒绝。UHD Main/High B2和High四切片已通过
完整硬软framemd5与PTS；4096最大值也通过CB、Main B2、High B2。其它
4096宽高、更多slice、High10和PRIME2输入仍不在已验范围。
出现新的 SDK 能力、标准客户端或可验收显示环境时再重新评估。

## 当前缺陷优先级

当前工作优先推进标准客户端播放、DMA-BUF 零拷贝、查询/ABI 语义和
画面稳定性。编码覆盖继续作为未来能力缺口保留，当前普通播放验收不要求
编码功能。新片源短测按用户给定口径以无花屏、错面或色块为通过条件，
逐帧 bit-exact、PSNR 和 SSIM 继续用于新 codec/profile 开放与回归诊断。

- **P0 编码覆盖。** 标准客户端默认可以使用 H.264 Baseline／CB／Main／High、
  JPEG Baseline 和 HEVC Main。HEVC Main 已按可播放门限开放，但 stock 请求仍有
  strong-intra、picture QP 和 CU-QP-depth 三项已知 SDK 固定输出差异，
  GstVA 默认 `vah264enc`／`vajpegenc` 请求仍有客户端/SDK 合同差异。
- **P1 10-bit 表面。** 生产 RT format 只有 8-bit NV12，Main10／VP9 P2
  以同一 DMA-BUF 的高 8 位视图输出。需要原生 10-bit 协商的 GstVA path
  不可用，H.264 High10 还受 SDK 输出损坏阻断。
- **P1 decode 吞吐。** H.264 1080p 短片最终中位高 `0.046%`、最慢只低
  `0.392%`。B 帧重排长片最终中位只低 `0.89%`、最慢轮高
  `3.40%`，旧候选的 `3.28%／1.87%` 和 `7.81%／7.82%` 落后均已消失；
  MJPEG 低
  `23.75%／23.84%`。这些工况的 stock 客户端 parser 或同步 SDK 等待占主导，
  项目驱动自身不是主要热点。
- **P2 API 完整性。** `vaPutSurface`、显式 VPP filter 和 subpicture 仍未实现。
  其中 `vaPutSurface` 的 drawable 参数属于窗口系统接口，当前 DRM display
  路径没有可赋值的通用 DRM/Wayland drawable，不能在不新增窗口系统后端的
  情况下伪造展示。
  display attrs 现在广告一个 GETTABLE 的 `VADisplayAttribCopy`，值为
  `DEFAULT`／`POWER_SAVING`／`PERFORMANCE` 三个 mode bit；零长度
  get/set 成功，对其它属性返回
  `ATTR_NOT_SUPPORTED`。VPP 已默认提供 `VAProfileNone /
  VAEntrypointVideoProc` 的单个 source 到单个 destination，范围至
  4096×3840。Identity 走精确 surface copy；非 identity 走
  `/dev/g2d` 的线性 NV12 DMA-BUF crop/scale/transform。`DEFAULT`／`FAST`／`HQ`／
  `NL_ANAMORPHIC` 与四个标准 interpolation flag 都接受并映射到同一个
  G2D scaler。Pipeline caps 广告 NV12、14 个标准 color-standard、
  四个 rotation 和 H/V mirror；输入输出相同的标准可用于 metadata，
  显式 SDR matrix/range 转换使用一个缓存的精确输出尺寸 ARGB8888
  system DMA-BUF 做 NV12→RGB→NV12 两次 G2D pass。H.273 matrix
  1（BT.709）、5/6（BT.601）与 9（BT.2020 non-constant）互转及
  limited/full 转换通过；当前
  KMD 把两张 crossing-range YUV2RGB 系数表存反，驱动只在
  limited→full 第一 pass 交换 selector range。primaries、transfer、
  chroma sample location 必须相同；HDR transfer/tone mapping 和真
  10-bit CSC 明确拒绝。rotation/mirror+CSC 使用第三个缓存的预旋转 NV12，再由
  G2D rotate engine 写目标，90/270 的 CSC 中间尺寸交换轴。90/270 度要求
  source region 宽高交换，180 度和
  mirror 保持尺寸。Rotate+scale 在 post-rotate 尺寸不同时使用一个
  精确等于最终输出尺寸的缓存 system DMA-BUF，先缩放再旋转/镜像；
  两次 G2D ioctl 同步完成，CPU 不做整帧像素拷贝，context destroy
  归还临时 backing。全局 surface allocation 在
  16×16–4096×3840、宽高偶数时可创建，实际 decode/encode context
  仍按各自已验证尺寸拒绝错误绑定。输出必须保持目标
  宽度，只允许顶部对齐的高度 padding；更窄输出会触发 G2D UV 横向
  padding 写入，因此拒绝。C ABI 另以四象限 2D 图案验证非零 x/y crop
  origin，stock GStreamer `videocrop` 的 320×180→160×90 五帧也与软件
  参考达到 PSNR 36.793 dB／SSIM 0.994780。filter 列表仍返回
  0，filter caps 返回 `UNSUPPORTED_FILTER`；像素格式转换、去交错、
  合成、HDR metadata 和第二输出明确拒绝。成功的 VPP 上传输出
  支持精确布局的只读 PRIME2 导出。拒绝 pipeline、VPP begin 或 G2D
  后端失败时各输出一次诊断，包含 status、flags、filter 数量、几何、
  颜色属性和 target 所有权字段。C ABI 对八种 rotation/mirror 和
  64×32→32×64 非方形
  rotation 做全 Y/UV 逐字节检查，并以 `32×32+16,16` 的非零源
  origin 叠加 90 度/H mirror，确认 32×64 目标的底部 Y/UV padding
  保持 0；组合路径以同一源经 16×32 scale 再转 32×16，输出象限
  `32/96/160/224`、UV 128。板端 stock GStreamer `vapostproc` 没有
  `video-direction` 属性，单元素 rotate+scale 客户端门仍缺，不能改
  客户端规避。stock FFmpeg `transpose_vaapi` 七方向
  在 1080p 各 120/120，首帧与同源硬件解码后的软件变换 7/7 相同。
  UHD 七方向也各 120/120，90/270 成功输出 2160×3840；1080p 与
  UHD 首帧均与同源硬件解码后的软件变换逐字节相同。直接 system
  DMA-BUF UHD rotation 为 8.35 ms、零 mismatch，证明旧2304限制
  来自VA能力声明，不在GPU/KMD。显式 CSC 的 stock FFmpeg
  四象限门输出 `Y=16/234/62/31`，64×64→32×32 缩放组合也通过；
  真实 UHD Main8 BT.709→BT.601 limited 的 4K→1080p 首帧两 pass
  分别约 31.39／10.16 ms。stock mpv 该路径完成 untimed 30/30 和
  实时120/120，保持 `dmabuf-wayland 1920x1080 vaapi[nv12]`。
  rotation/mirror+CSC 的 C ABI 覆盖 rot90、rot180、V mirror、
  rot90+H 和 64×64→16×32→32×16 轴交换，颜色与方向均通过。
  stock FFmpeg 将 `scale_vaapi` 与 `transpose_vaapi` 连续串接时，
  四个 VideoProc context 均成功创建并执行，输出象限和颜色正确。
  第五个连续 VPP filter 返回 `MAX_NUM_EXCEEDED`，失败退出后下一进程
  可立即重用槽位。组合路径新增第三个同步 G2D pass，已用 stock
  600 帧链测量最后300帧尾速。三轮中位／最慢为
  `14.997／14.925 fps`，比 no-transform CSC 低 4.93%／5.06%。
  三份 Jellyfin 新片源中，8bit Main 与 10bit Main10 high-8 的
  bt709/tv 输入各完成 2/2 两-pass CSC。HDR10 的
  bt2020nc/PQ/bt2020 输入现可由 matrix 9 转到 BT.601/BT.709，
  保留原 PQ/primaries；C ABI 的硬件输出与标准 BT.2020 推导仅有
  ±1 量化差。stock FFmpeg 和 mpv 的实际 HDR10 VPP 路径均出现
  `gamut=2`，mpv 保持 `dmabuf-wayland 1920x1080 vaapi[nv12]`、
  decoder/frame drop 0，截图无可见崩坏。PQ/HLG transfer、tone
  mapping、primaries 和 HDR metadata 转换仍拒绝。
  VA VideoProc `VAProcPipelineParameterBuffer` 的 `output_region` 支持任意
  偶数目标宽高，当前 G2D 路径执行非整数多相缩放。默认 stock mpv 的
  `dmabuf-wayland` 窗口缩放由 KWin/libplacebo 完成，不会自动插入
  `scale_vaapi`；显式 VA filter 只能使用固定过滤尺寸。因此窗口化或
  非点对点显示不属于当前 VA VPP 可利用范围，也不作为后处理尾速目标。
  当前 stock mpv 的 `gpu-next` Vulkan 在 PVR 上返回
  `VK_ERROR_INITIALIZATION_FAILED`，OpenGL 只有 2.1、低于
  libplacebo 要求的 3.0。旧 `vo=gpu` 能通过 EGL DMA-BUF interop
  零拷贝运行，但120帧untimed首帧到EOF约`7.98 fps`，不能用于4K60。
  当前非点对点显示只能由默认 `dmabuf-wayland`/KWin 路径消费。
  三条4K源片的
  首帧与软件 bicubic 对照为 PSNR 37.46–40.03 dB、SSIM
  0.99137–0.99389，HQ 与 FAST 输出相同。一个主
  decode/encode context 可与最多四个 VideoProc context 并存，buffer
  和临时 backing 所有权按创建 context 分离。旧式
  `vaLockSurface`／`vaUnlockSurface` 已复用
  `vaDeriveImage` 的 DMA-BUF CPU sync 生命周期实现，并阻止锁定期间
  context destroy、PRIME2 export 和 legacy handle acquire。`vaCopy` 已提供
  同步、同类型、同元素大小/count/capacity 的普通 buffer-to-buffer 子集，
  接受 `DEFAULT`／`POWER_SAVING`／`PERFORMANCE` 执行模式提示并复制完整
  `size * count` 逻辑范围；copy 期间以 mapped 状态阻塞并发
  map/submit/destroy。单一 composed NV12 PRIME2 import 接受经过校验的
  非默认 pitch/UV offset。surface copy 支持同尺寸、不同合法
  pitch/UV offset 的线性 NV12 backing，逐可见 Y/UV 行复制并保留目标
  padding。buffer-to-buffer `VA_EXEC_ASYNC` 使用
  后台线程，`vaSyncBuffer` 对任意已知 buffer 等待在途复制并遵守
  zero/finite timeout，map、destroy 与 terminate 也会等待。surface
  async 使用同一 worker 模型，`vaSyncSurface`、export、derive/get/put
  image 与 destroy 会等待任务结束，若 async 尚未完成则重叠的同步
  surface copy 返回 BUSY。external copy 的 active VideoProc source/target
  也纳入所有权冲突，VPP identity copy 使用受控内部豁免。imported
  source→destination 的 VPP identity 与 G2D 180° rotation 均使用原
  DMA-BUF，Y/UV 和 padding 通过。显式 VPP
  filter、像素格式转换和 coded
  buffer 仍不支持。subpicture formats
  查询要求有效 display 并明确返回空集合，实际 subpicture 创建/关联仍未实现。
  唯一 image format 为 NV12，palette 请求现在返回
  `INVALID_IMAGE_FORMAT`。surface attributes 容量不足时只返回所需数量。
  `vaQueryImageFormats` 和 `vaQueryDisplayAttributes` 的计数都是纯输出，
  调用方按各自的 `vaMaxNum*()` 提供数组。无条目的
  subpicture／VPP filter 查询要求有效 display／context 并返回计数 0。
  `vaQueryVideoProcPipelineCaps` 保留一项与头文件
  描述不同的兼容行为：stock FFmpeg 传入未初始化的
  `VAProcPipelineCaps`，并把色彩标准与 NV12 格式指针当作驱动输出，
  因此驱动在读取调用方字段前清空整个结构并安装只读静态列表。改成严格
  的“`num_*` 为输入容量”语义会破坏未修改的 FFmpeg。非空 filter 列表
  缺少对应数组时明确返回 `INVALID_PARAMETER`。
  v42 已通过 `91/91` 离线门和 `deb-audit`。同 boot 的 stock FFmpeg
  HDR10 10 帧 rc=0，VE0 `+19`、VE2 不变；stock mpv untimed 120 帧
  decoder/frame drop 0，实时腿 decoder drop 0、显示侧 drop 99。
  Main8、Main10 high-8、HDR10 三条 untimed 截图均无可见崩坏，
  SHA-256 为 `ea496056…`、`529eb8ae…`、`70b82505…`。证据在
  `.qa/query-semantics-20261211-v42/`。
  线性 NV12 imported surface 可直接以
  `vaDeriveImage` 只读映射原 DMA-BUF，也可以 READ_ONLY
  `vaExportSurfaceHandle` 返回原对象的新 fd；ReadOnly、WriteOnly 与
  ReadWrite 导出均保持 fd identity。CPU image 的 READ、WRITE 和
  READ|WRITE 映射使用同对象 DMA 同步。64×32、pitch 128、UV offset
  4096 的 C ABI 门完成 READ 全对象核对，并通过默认写映射修改可见 Y
  首字节和 padding，由外部 fd 读回后恢复。
  `vaCreateImage`／`vaGetImage` 也从 imported source 逐行验证可见
  Y/UV，active decode/VPP、锁、derived mapping 或 encoder
  reconstruction 所有权存在时返回 BUSY。
  `vaPutImage` 可向 imported destination 写小矩形，并通过外部 fd
  核验请求内像素更新、请求外 Y/UV 与 padding 保持。
  旧式 `vaLockSurface`／`vaUnlockSurface` 也返回同一 NV12 backing，
  元数据和完整对象一致，unlock 后其它 image/export 路径继续可用。
  已弃用的 `vaGetSurfaceAttributes` 回调现在复用
  当前 surface attribute 表。真实解码失败会输出一次进程级 warning，
  说明 CedarC 只有帧级错误。`vaQuerySurfaceError` 对失败 surface
  返回 `status=0/type=VADecodeMBError/num_mb=0`，不伪造 MB 范围；
  成功 surface 仍返回空明细。目标 `dmabuf-wayland` 播放不依赖这些旧接口。
- **P2 G2D VPP 性能。** 4K→1080p 的单次 `G2D_CMD_BITBLT_H` 实测
  30.5–36.3 ms。旧无缓存包的 600 帧 Main8 仅解码三轮最后300帧
  中位／最慢为 `69.153／68.546 fps`；显式 CSC 的 4K→1080p FAST
  路径使用两次 G2D pass，三轮尾速中位／最慢为
  `15.775／15.720 fps`；同尺寸不做 CSC 的 FAST scale 为
  `20.502／20.365 fps`，CSC 各慢 **23.06%／22.81%**。历史同包
  HQ／FAST 单轮为20.3／20.5 fps，
  两模式没有质量或速度档位差异。1080p
  rotate/flip ioctl 为3.1–6.3 ms，七方向短跑约70–79 fps；UHD
  同尺寸 rotate/flip 为11–18 ms，短跑约32–33 fps。
  v28 内核已启用 `CONFIG_G2D_BUF_CACHED=y`，同源 HDR10 单线程
  600 帧最后300帧为仅解码 `63.086 fps`、4K→1080p scale
  `22.574 fps`、scale+BT.2020→BT.709 `19.377 fps`。缓存相对旧
  scale 配置约提高10%，但 4K→1080p 仍受 G2D scaler 同步 ioctl
  限制。默认 stock mpv 的窗口缩放由 KWin/libplacebo 完成，
  不会自动插入 `scale_vaapi`；显式 filter 使用固定尺寸，因此窗口化
  或非点对点显示不属于当前可优化范围，不作为 4K60+10% 目标。
  画面与资源清理已通过，性能边界记录在
  `../linux-aw2511/mpv.md`。证据在
  `.qa/g2d-scale-candidate-20261210/` 与
  `.qa/g2d-transform-candidate-20261210/`，CSC 三轮尾速在
  `.qa/g2d-csc-20261210/tail.log` 与 `tail-repeats.log`。
- **P2 端到端呈现。** Main10 UHD 实时播放常见 decoder drop 0，但
  KWin/PVR 显示侧 600 帧丢 `300–500`。`va-copy-modes` 验证包
  120 帧实时复核的显示侧 drop 为 HDR10 `99`、Main10 `98`、Main8 `61`，
  三路 decoder drop 均为 0，untimed frame/decoder drop 均为 0。
  该边界不由当前 VA 解码块闭合。独立 KWin DMA-BUF demo 不经过 VA，
  在 3840×2160@60 Hz 上用单对象双平面线性 NV12 连续提交 120/120 帧，
  presentation 间隔中位 `16646 µs`、p95 `16765 µs`、discarded 0；
  300 帧长跑同样 presented 300/discarded 0。4K ARGB 对照只有
  `14.719 fps`。因此当前 KWin/PVR 的 NV12 导入、合成和呈现本身可达
  60 Hz，实时 mpv 剩余成本位于其 VO 排队、surface 生命周期和呈现消费链。
  同一 stock mpv Main8 600 帧诊断中，实时显示侧 drop 99、全屏 84、
  GPU performance governor 110，untimed 为 0，所有腿 decoder drop 均为
  0；KWin 主线程约 37% CPU，GPU 1008 MHz。全屏和固定高频没有消除
  drop，继续支持该边界位于呈现消费链。
  该 demo 没有复现 VA surface backing，不能把 mpv 每次显示丢弃都单独归给
  GPU 执行单元。
- **P2 验证覆盖。** Imported H.264 High 已通过 stock FFmpeg 600 帧门，
  JPEG 已通过 120 帧重复门，legacy `vaAcquireBufferHandle`／PRIME 1
  也已通过 stock fallback。2026-12-10 起 UHD PRIME/PRIME2 默认开放，
  VE2 IOMMU 路径接受通用 DMA-BUF exporter；stock FFmpeg 的
  `renderD128` round-trip 在未设置 UHD 开关时通过 65/65 与 600/600。
  独立于 system heap 的 GPU producer 和显式 fence 仍缺注明 exporter
  与 fence 时序的单独实板记录。
- **mpv 截图的历史瞬时失败。** 一个早期候选 untimed 首次尝试在
  11 槽解码池活跃时遇到 `VA_STATUS_ERROR_MAX_NUM_EXCEEDED` 并触发
  回退。最终 v40 随后无 trace 连跑 **3/3** 均 rc=0 并生成可读截图，
  trace 的成功序列为 `vaSyncSurface → vaCreateImage → vaGetImage →
  vaMapBuffer2 → vaUnmapBuffer → vaDestroyImage`，无错误码。当前不将其
  作为持续缺陷；截图仍属于额外客户端 surface 请求，不进入正常
  播放/性能门。实时 HDR10 最终包本轮显示侧 drop 为 94，记录在
  `../linux-aw2511/mpv.md`。

**性能判定只使用尾速。** GStreamer 在 fakesink 首个输出之后取固定最后窗口，
FFmpeg 从 `-progress` 的最后 300 帧窗口计时。初始化、首帧建立、EOS 后
teardown 均不进入尾速分母。旧进程墙钟数据只作历史追溯。

同客户端 GStreamer 尾速如下，三轮取中位／最慢：

| codec | VA `VAMemory NV12` | OMX `DMABuf YV12` | VA 差 |
| --- | ---: | ---: | ---: |
| AVC High 1080p60 当前8槽 | `122.055／120.897 fps` | `121.999／121.373 fps` | **+0.046%／−0.392%** |
| AVC High 1080p60 三B长片 | `114.624／114.566 fps` | `115.656／110.795 fps` | **−0.89%／+3.40%** |
| AVC CB UHD30（300 帧） | `52.411／51.141 fps` | `43.724／43.419 fps` | **+19.87%／+17.79%** |
| AVC High 4096×2304@30（300 帧） | `48.326／46.758 fps` | `39.439／39.101 fps` | **+22.53%／+19.58%** |
| HEVC Main8 UHD60 | `69.610／69.481 fps` | `56.455／56.288 fps` | **+23.30%／+23.44%** |
| VP8 v0 1080p60 | `118.533／118.394 fps` | `121.637／112.789 fps` | **−2.55%／+4.97%** |
| VP8 当前包 | `118.062／117.940 fps` | `112.597／112.578 fps` | **+4.85%／+4.76%** |
| MJPEG 1080p60（当前最终包） | `72.699／72.380 fps` | `95.346／95.041 fps` | **−23.75%／−23.84%** |

AVC 1080p 的新多 picture 显示归还标记把短片 baseline
`108.228` 提高到 `118.135 fps`；旧同boot VA/OMX为
`119.349／119.242`对`123.393／121.507 fps`，低 **3.28%／1.87%**。
600帧三B长片由 `93.214／92.801` 提高到 `104.488／104.294 fps`，
对OMX差距由约18%缩到旧候选的 **7.81%／7.82%**。实现保留selected回退，
仅对≤1920×1088 H.264额外标记精确重排slot；IOVA在短片中由
`56/56/94`降为`9/9/141`。2026-12-10 把quiescent显示归还证据从
verbose审计中解耦后，600帧三B长片4→8槽尾速中位／最慢由
`107.565／106.792`提高到`115.249／114.822 fps`，IOVA由
`144/144/456`降为`8/8/592`；11/12/16/32槽没有继续改善，最终默认
8槽。最终同boot三对VA为`114.624／114.566 fps`、OMX为
`115.656／110.795 fps`，VA中位只低**0.89%**、最慢轮高**3.40%**。
最终150帧短片六对为VA`122.055／120.897 fps`、OMX
`121.999／121.373 fps`，VA中位高**0.046%**、最慢只低**0.392%**。
exact UHD保留不同picture-marking语义，并通过默认8槽像素门禁。
HEVC Main8 取 boot `c800398e…` 的11槽交错三对，VP8 取 boot
`e068dcb9…` 的最终8槽交错三对，AVC 1080p取 boot `5153d07e…`。
H.264 exact UHD最终性能和最终包默认门禁分别取boot `ccc078c3…`、
`74b507b4…`，
当前最终包 MJPEG 取 boot `caeaf310…` 的交错三对；同 boot 旧包/当前包
A/B 的逐对中位为 `−0.25%`、最慢轮为 `+0.37%`，没有当前包回归。
boot `08c5fde8…` 的历史为 `−11.89%／−9.88%`，旧跨 boot
`−24.14%／−24.50%` 仅保留历史。
4096 profile的driver self为2.30%，最大驱动节点0.42%；stock parser
6.39%、libc25.68%，没有超过1%的可修驱动热点。
2026-12-10 的同族 Jellyfin UHD60 40M 文件补出了 Main10 缺口：BT.709
10bit 的 FFmpeg 600帧尾速为 **57.996／57.578 fps**，同参数 8bit Main
为 **69.348／69.345 fps**，HDR10 Main10 为
**58.023／58.001 fps**。三文件 mpv 实时显示侧 drop 为 474／228／483，
decoder drop 均为0；`--untimed` 均为 frame/decoder drop 0。10bit perf
的 IOVA 为 `100/100/501`，smooth=2/3 不扩大有效池，尾速中位／最慢仅
提高 **0.17%／0.64%**，已撤回。同源原装OMX AFBC的10bit/HDR10
尾速仅`58.180／57.078`和`57.015／56.502 fps`，VA已持平或略快，
所以约58 fps上限并非VA独有；8bit解码相对OMX领先约17.9%。
原装 OMX 对 HDR10文件使用`display=4/smooth=3`
和AFBC10bit，但当前线性NV12合同只改FBM为`4/3`时，三对全部变慢，
组中位／最慢为`−1.05%／−0.69%`，同样不采用。
reset-return 修复前的 H.264 显示归还最终包在 boot `caeaf310…` 的同 boot 尾速为
Main10 VA `57.091／56.877 fps` 对 OMX `57.258／56.962 fps`，
Main8 VA `69.000／68.880 fps` 对 OMX `58.489／58.318 fps`。两条
`--untimed` mpv frame/decoder drop均为0；实时三轮显示侧drop为
Main10 `442／372／348`、Main8 `12／10／10`，两路decoder drop全为0。
历史 Main10 I/P 空闲映射上限审计显示，11/12/16/32槽都保持
`get=100/free=100/hits=501`，尾速为`56.8–57.2 fps`。拒绝原因稳定为
`disp_ret=98`、`failed_dropidle=2`，cache扩容没有作用。补充HEVC
display-return证据的候选未改变IOVA和600帧framemd5，已撤回。
单picture显示队列排空候选也未命中：目标Main10实际走已有B/重排路径，
日志`batches=0`。后续旧 GOP 的 quiescent reset 在 reset 前证明
`display=0`、decoder所有权完整，在 reset 后证明
`[0,0,expected_empty]` 且全部 mapping identity不变，因此这些从未进入
显示队列的参考picture获得了安全归还证据。正式路径IOVA降为`3/3/598`，
同boot尾速中位／最慢提高到`63.016／62.889 fps`，600帧framemd5与基线
完全相同。旧`100/100/501`候选继续作为历史证据保留在
`.qa/hevc-display-drain-ab-20261210/`，闭合证据在
`.qa/hevc-main10-reset-return-20261210/`。
MPEG‑4 ASP 的单输入线程当前最慢轮为 VA `110.215 fps`、OMX
`113.013 fps`，只低 **2.48%**。perf 的389个样本中驱动单点最高约0.28%，
剩余主要位于FFmpeg线程内参数缓冲重建，标准VA接口内没有新的驱动侧
优先项。旧约14–30%差距来自不同线程和客户端口径，不再用于当前排序。
VP9 P0的1080p60长流在FFmpeg默认／单线程下尾速为136.008／190.443 fps。
精确3840×2160的600帧UHD60样片用全新映射复用默认路径完成，最后300帧
尾速**77.533／77.084 fps**，完整硬软`framemd5`相同。620个AU的IOVA账本
为`get=26/free=26/hits=594/free_errors=0`。同源原装OMX AFBC YV12
绝对尾速为59.913／59.779 fps；客户端路径不同，不计算严格倍速。
目标mpv的UHD60 untimed为零drop，实时decoder drop为0、显示侧drop 112。
stock`vavp9dec`仍在该IVF的`ivfparse`阶段not-negotiated。
VP8 的三轮 OMX 尾速为 `121.637／112.789／121.880 fps`，第二轮形成最慢值；
VA 为 `118.394／118.936／118.533 fps`。当前正式包在同 boot 复跑为 VA
`118.062／117.940 fps`、OMX `112.597／112.578 fps`，VA 领先
**4.85%／4.76%**。OMX 两批分别落在约 112.6 与 121–125 fps 两个相位，
旧包 2.55% 差距不是稳定驱动缺口。当前 VP8 剖面驱动 self 约 3.1%，
`vp8_control` 与 `Vp8Bits::uint` 合计约 1.36%。VA VP8 参数没有
refresh/copy 字段，control partition 仍必须解析以维护 last/golden/alt
表面。证据在 `.qa/vp8-current-20261209/`。

显示归还优化前的AVC 600帧、三帧重排长片在 boot `08c5fde8…` 上旧包为
VA `92.229／91.799 fps`、OMX `113.156／112.991 fps`。保留 length4
CABAC熵尾交给VE后，boot `5153d07e…` 的当前包为
VA `94.235／93.665 fps`、OMX `115.035／113.467 fps`，差距由
`18.49%／18.76%` 缩小到 **18.08%／17.45%**。旧正式包到新正式包的
6对600帧长片自动路径对照全部为正，逐对中位约 **+2.69%**，最慢轮约
**+2.27%**。600/600帧NV12/PTS `framemd5` 完全相同，驱动 self 从
10.93%降到2.52%。目标mpv 120帧两腿decoder drop均为0，
`--untimed` frame drop为0，实时腿仅显示侧5 drop。证据在
`.qa/avc-cabac-tail-20261209/`、
`.qa/avc-cabac-short-va-omx-20261209/` 与
`.qa/avc-cabac-final-mpv-20261209/`。

随后对成功从SDK显示队列归还的每个重排picture精确标记slot，同时保留
原selected回退，仅用于≤1920×1088 H.264。150帧短片由`108.228`提高到
`118.135 fps`；旧候选同boot对OMX低**3.28%／1.87%**；600帧三B长片由
`93.214／92.801`提高到`104.488／104.294 fps`，对OMX差距缩到
**7.81%／7.82%**。最终perf驱动self约2.18%、最大单点0.31%。
在此候选上继续解耦quiescent显示归还后，4→8槽同boot尾速中位／最慢
由`107.565／106.792`提高到`115.249／114.822 fps`，IOVA由
`144/144/456`降为`8/8/592`；11/12/16/32槽没有继续改善，最终默认8槽。
证据在
`.qa/avc-display-return-reordered-ab-20261210/`、
`.qa/avc-display-return-short-ab-20261210/` 与
`.qa/h264-idle-slot-curve-20261210/`、
`.qa/h264-idle8-final-gate-20261210/`。

H.264 UHD30 的原始 CB 与 4K Main／High 各 72/72，硬软逐帧 hash 和
`framemd5` 完全相同。最终默认包再通过3840 CB、Main B2、High B2、
High四切片和4096 CB/Main B2/High B2，完整软硬输出一致。Annex B零搜索
的8对复用前4K尾速把组中位／最慢由 **35.953／35.206 fps** 提高到
**37.100／36.756 fps（+3.19%／+4.40%）**。随后精确UHD默认复用已归还
IOVA映射，300帧CB同包A/B由 **38.712／38.463 fps** 提高到
**55.434／52.970 fps**，中位为关闭时的 **143.19%**。最终同客户端VA
对OMX在CB领先 **19.87%／17.79%**，在4096 High I/P领先
**22.53%／19.58%**。2026-12-10 的最终8槽门禁中，3840×2160 High B2
的默认与4槽`framemd5`均与软件参考相同，IOVA由`45/45/27`降为
`23/23/49`。目标mpv的
3840 CB两腿和4096 untimed腿frame/decoder drop均为0；4096实时腿
decoder drop为0、仅显示侧drop 1，保持`dmabuf-wayland vaapi[nv12]`。
证据在
`.qa/avc-uhd-cb-20261209/`、
`.qa/avc-uhd-profiles-20261209/`、
`.qa/avc-uhd-cb-long-va-omx-20261209/`、
`.qa/avc-uhd-cb-mpv-20261209/` 与
`.qa/avc-uhd-cb-final-regression-20261209/`、
`.qa/avc-uhd-memchr-ab-20261209/` 与
`.qa/h264-uhd-memchr-final-validation-20261209/`、
`.qa/avc-pure-baseline-uhd-20261209/` 与
`.qa/avc-uhd-bframes-20261209/` 与
`.qa/avc-4096x2304-20261209/`、
`.qa/avc-uhd-iova-reuse-ab-20261209/`、
`.qa/avc-uhd-iova-slot-curve-20261209/`、
`.qa/avc-uhd-iova-reuse-final-20261209/` 与
`.qa/avc-uhd-final-default-gate-20261209/`。

JPEG `memchr` 的尾速 A/B 为 baseline 中位 **63.177 fps**、候选
**73.231 fps**，组中位 **+15.91%**，逐对提升中位 **+10.30%**，
最慢轮 **+6.01%**。最终包尾速阶段 trace 的单 AU 中位为 8.748 ms，
其中 SDK `DecodeVideoStream` 为 **8.156 ms**，映射 0.029 ms、入队
0.504 ms、取图归还 0.025 ms，空读和显式休眠均为 0。相邻输出间隔
14.206 ms，扣除驱动内阶段后约 **5.46 ms** 位于公共 VA 调用之外，
主要是 GstVA JPEG parser 与管线侧。`LIBVA_CEDARC_DEC_FINE_POLL=1`
累计九对尾速 A/B 为组中位 **+0.50%**、逐对中位 **+0.45%**、7/9 为正，
收益不足，继续默认关闭。

**用户已明确禁止修改 VA 客户端。** GstVA marker/tag/NEON 预加载只保留为
只读诊断，不生成、不交付客户端补丁。当前最终包在 boot `caeaf310…` 的
完全 stock 同客户端结果为 VA `72.699／72.380 fps` 对 OMX
`95.346／95.041 fps`，VA 中位／最慢低 **23.75%／23.84%**。boot
`08c5fde8…` 的历史为 **11.89%／9.88%**。诊断曾把该差缩到
`6.37%／6.06%`，但不能作为实现。

当前 final 包完全 stock 的999 Hz profile（1554样本、丢失0）中，
`gst_jpeg_parse` self 占 **55.65%**，项目驱动全部 self 样本仅
**1.63%**，最大驱动单点0.16%。历史 boot 的1175样本 profile 为
46.53%／1.64%。主要剩余成本位于禁止修改的客户端 parser 和同步等待，
不能让驱动局部优化兜底。证据在
`.qa/mjpeg-current-final-20261210/`、`.qa/mjpeg-package-ab-20261210/` 与
`.qa/mjpeg-current-perf-20261210/`。

只允许在驱动的后续实验中处理剩余热点。999 Hz、746样本 profile 的顶层为
libc `memcpy`／`memchr`。缓存 picture/IQ/Huffman 三类不变 buffer 的逐对
中位为 `−0.30%`、最慢轮 `−1.41%`；JPEG slice pin 为约
`−9.3%／−9.3%`；assembler 直写最终 C 缓冲为 `+1.74%／+1.74%`，第三对
`−8.40%`。三项均未保留。

HEVC Main8 的原版 FFmpeg 尾速为默认线程中位／最慢
**52.562／52.519 fps**、`-threads:v 1` **71.541／69.862 fps**，
逐对提升 **30.84%～37.10%**，120 帧像素哈希相同。单线程尾速超过 60 fps。
最终包的 HEVC Main8 阶段 trace 中，SDK `DecodeVideoStream` 中位
**11.414 ms**，尾窗 60 帧有 33 帧重新映射。新映射中位 **4.409 ms**、
均值 2.386 ms，`reap` 中位 **2.310 ms**、均值 1.716 ms。整轮
`MAIN8_IOVA get=69/free=69/hits=51/free_errors=0`。FBM 池有 11 个
表面。4、6、8、9、10、11槽三轮尾速中位依次为
**54.105／61.662／70.740／69.852／69.543／69.656 fps**。
GStreamer native-memory 在8槽达到 `get/free/hit=9/9/591`，
FFmpeg hwdownload 继续受益到11槽，因此正式默认采用完整11表面池。
正式11槽包对旧4槽包的逐对提升为
**30.04%／28.19%／29.05%**。正式包与同boot OMX 交错三对为 VA
**69.610／69.481 fps**、OMX **56.455／56.288 fps**，VA 领先
**23.30%／23.44%**。120帧和600帧旧4槽/11槽 `framehash` 分别完全相同
`f9b96ffe…`、`61982ad3…`，PTS 一致，零释放错误。目标 mpv 路径也通过120帧
零拷贝 smoke，保持
`hwdec-current=vaapi`、`current-vo=dmabuf-wayland`、`vaapi[nv12]`，
decoder/frame drop 均为0。证据在
`.qa/tail-speed-20261209/remote-hevc-stream-trace/`、
`.qa/tail-speed-20261209/remote-main8-idle11-ab/` 与
`.qa/tail-speed-20261209/remote-main8-idle11-pixels/`、
`.qa/tail-speed-20261209/remote-main8-idle11-pixels600/`、
`.qa/tail-speed-20261209/remote-main8-slot-curve/`、
`.qa/tail-speed-20261209/remote-main8-default4-vs11/`、
`.qa/tail-speed-20261209/remote-main8-slot11-final-mpv/` 与
`.qa/tail-speed-20261209/remote-main8-final-va-omx/`。

HEVC Main10 I/P 的普通构建也已把已归还映射上限从4提高到11。
上一正式包 `65e0f51d…`／驱动 `398fd5c0…` 在同一 boot `59db682d…`
的120帧样片取最后60个输出间隔，三对交错中的尾速中位／最慢由 **48.095／47.071 fps** 提高到
**64.348／63.374 fps（+33.79%／+34.64%）**，IOVA 由
`80/80/40` 降为 `11/11/109`。120/120高8位 NV12、PTS和自然 EOF
通过；目标 mpv 120帧保持 `dmabuf-wayland vaapi[nv12]`，
decoder/frame drop均为0。A1 重排随后在600帧片按最后300帧完成4→11槽
三代交错，尾速中位／最慢由 **41.234／40.844 fps** 提高到
**53.050／52.839 fps（+28.66%／+29.37%）**，IOVA 由
`392/392/208` 降为 `41/41/559`；600/600像素、PTS、自然 EOF和清理
通过，因此重排也采用11槽。目标 mpv 的 `--untimed` 无drop，实时腿
decoder drop为0、显示侧drop为85。外部重启后 boot `f669b99e…` 的正式包
复跑为 `--untimed` 两路 drop 0、实时 decoder drop 0／显示侧 drop 87，
仍保持 `dmabuf-wayland vaapi[nv12]` 且无 copy。FFmpeg `-extra_hw_frames 4/8/16`
没有改变 `41/41/559` 的IOVA计数，未扩大有效表面池。证据分别在
`.qa/main10-idle11-final-20261209/` 与
`.qa/hevc-reordered-idle11-ab-20261209/`、
`.qa/hevc-reordered-idle11-mpv-20261209/`、
`.qa/hevc-reordered-idle11-mpv-f669-20261209/`、
`.qa/hevc-reordered-pool-probe-20261209/`。

同一 boot 的标准 FFmpeg 功能矩阵覆盖 AVC、HEVC Main8、HEVC Main10 I/P、
VP8、MJPEG、VP9 P2 和 MPEG‑4，每条取120帧并与既有参考逐帧比较，
合计 **840/840** 匹配。七轮均 rc=0、VE2 不变，退出后 `refcnt=0`，
两引擎 suspended且无媒体进程。证据在
`.qa/current-boot-codec-smoke-f669-20261209/`。

SDK 的 `nDecodeSmoothFrameBufferNum=3` 可以实际建出12面，短测
120帧像素路径相同。新 boot `f669b99e…` 的600帧尾窗三对中，
12面相对11面的逐对中位仅提高 `1.57%`，最慢轮仅 `0.45%`，
且每面增加 `15,644,160 B`。默认不启用12面，证据在
`.qa/hevc-a1-smooth3-pool-20261209/` 与
`.qa/hevc-a1-smooth3-idle12-ab-20261209/`。
2026-12-10 进一步确认 smooth `2/3/4/6` 实际建出 **11/12/13/15面**，
所以11不是硬件或SDK池硬上限。但Main10六轮untimed中smooth3对2的逐对
中位只提高 **1.496%**、组中位 **1.594%**，smooth4更低；实时HDR10
drop中位`480/475/474`、Main10`429/455/432`（2/3/6），没有一致收益。
首次压力曾见smooth2一次surface max-exceeded，但交叉批2/3/4各6/6通过，
不能稳定归因于池大小。默认继续smooth2和11个空闲映射，诊断代码已撤回，
`af91b44e…`为上一显示归还包；后续H.264 8槽正式包为
`1c14d4be…`。证据在
`.qa/hevc-smooth-slots-display-20261210/`。
对此前两次surface错误码11又做了30个独立Main10进程的压力审计，全部通过，
473条`vaCreateSurfaces2`记录的最高在用槽为 **18/64**，没有接近耗尽。
该间歇错误暂不能归因于固定surface槽上限，扩大`MAX_SURFACES`没有依据；
审计代码已撤回。证据在`.qa/surface-limit-audit-20261210/`。
正式包相位诊断显示，尾窗VE等待占70.52%、SDK占73.53%，
IOVA GET/FREE合计仅1.32%，映射已不是主瓶颈。

CedarC 当前公开接口没有异步解码提交或完成查询。板上与构建 SDK 的
`libvdecoder.so`、`libvideoengine.so` SHA 相同，`DecodeVideoStream` 仍是
同步入口，`VeOpsS.waitInterrupt` 只有内部回调，SBM/FBM getter 也不能证明
当前 AU 完成。因此剩余同步 VE 等待不能通过现有 SDK 旋钮消除。证据在
`.qa/sdk-async-api-audit-20261209/`。

boot `7385b406…` 的 frame-pointer callgraph 进一步把 A1 尾窗驱动 self 成本
定位到 `has_start_prefix` **7.41%**、`reordered_mapping` **2.18%** 和
`parameter_sets` **1.20%**。缓存已完成的映射验证只把最慢尾速提高
`0.37%`，逐对还出现 `-2.20%`，已撤回。证据在
`.qa/hevc-a1-fp-perf-20261209/` 与
`.qa/hevc-reordered-mapping-verified-ab-20261209/`。

针对同一 `has_start_prefix` 热点的128-byte双向量循环也通过了600/600像素，
但尾速中位仅 `+0.22%`、最慢 `+0.40%`，逐对出现 `-2.23%`，已撤回。
证据在 `.qa/hevc-prefix128-ab-20261209/`。

同包10秒600帧实播中，实时腿 `frame-drop-count=485`、
`decoder-frame-drop-count=0`，同 boot `--untimed` 腿两者均为0；
两腿 VE0/VE2 都是 `+600/+0`，保持 `dmabuf-wayland vaapi[nv12]`。
丢帧计数出现在显示侧，仍需关联 VA 表面归还、mpv 排队和 KWin/PVR 呈现时序。
命令及问题描述见 `../linux-aw2511/mpv.md`。

VP8 的已归还映射上限按边际效应设为8。boot `e068dcb9…` 上4槽与8槽
三轮交错尾速中位由 **108.217 fps** 提高到 **118.401 fps（+9.41%）**，
最慢由 **107.830 fps** 提高到 **118.364 fps（+9.77%）**，三对逐对提升为
`+9.77%／+10.21%／+9.41%`。GStreamer 的 IOVA 计数由
`204/204/396` 降为 `7/7/593`，零释放错误。历史诊断已把上限继续试到
12、16、20、24槽，尾速均落在约117–119 fps，8槽已是边际点。
600 帧 `hwdownload,format=nv12` 的旧4槽/最终8槽 framehash 完全相同，
SHA-256 为 `364dd0ce…`，PTS一致；该 FFmpeg 路径的 IOVA 由
`468/468/132` 降为 `337/337/263`。最终包的目标 mpv 路径也通过120帧，
保持 `hwdec-current=vaapi`、`current-vo=dmabuf-wayland`、`vaapi[nv12]`，
decoder/frame drop 均为0。证据在
`.qa/tail-speed-20261209/remote-vp8-idle4-vs8/`、
`.qa/tail-speed-20261209/remote-vp8-final-va-omx/`、
`.qa/tail-speed-20261209/remote-vp8-idle4-vs8-pixels/` 与
`.qa/tail-speed-20261209/remote-vp8-final-mpv/`。

以 60 fps 播放门槛判断，AVC、VP8、MJPEG 与 HEVC Main10 I/P 的 VA 尾速
均超过 60 fps，VA 与 OMX 的相对差距不影响这些码流的 60 fps 播放。
HEVC Main8 的 GStreamer 原生内存结果仍低于 60 fps；FFmpeg单线程达到
71.541 fps，表明 VA/VE 服务端在减少客户端并发后具备 UHD60 能力。

目标 mpv `dmabuf-wayland` 仍约 48～54 fps 且实时显示侧掉帧，但
`decoder-frame-drop-count=0`。新内核未闭合 UHD60。公共 libva trace 中
601 次 `vaEndPicture` 全部成功，3 次 Sync 都是初始化探针，
status/query 为 0，未发现逐帧重导出或逐帧 Sync。

尾速证据在 `.qa/tail-speed-20261209/remote-gst/`、
`.qa/tail-speed-20261209/remote-gst-avc-vp8/`、
`.qa/tail-speed-20261209/remote-jpeg-ab/` 与
`.qa/tail-speed-20261209/remote-ffmpeg/`。mpv/KWin 尾差记录在
[`linux-aw2511/mpv.md`](../../linux-aw2511/mpv.md)。

AVC `Reader::skip_plain` 的 1080p `memchr(0x00)` 历史候选累计 12 对，
8/12 为正、逐对中位仅 **+0.81%**，差值跨 `+7.68%～−6.00%`；16-byte
扫描候选逐对中位 **−0.69%**，两者当时撤回。重新采样 4K Annex B 后，
同一函数占整轮 **20.22%**。最终有界 `memchr(0x00)` 在 8 对 4K 尾速中
把组中位／最慢提高 **3.19%／4.40%**，1080p 三对为
**+0.76%／+0.27%**，因此保留。4K profile 中 driver self 由 28.80% 降到
4.40%，`skip_plain` 由 20.22% 降到 1.40%；等价测试已进入 41 项聚合门禁。
最终4K profile中项目驱动self为4.40%，最大驱动节点1.40%；stock
GStreamer parser占10.80%、libc合计31.91%。剩余差距不在一个可继续
单独削减的驱动热点上，仍受同步SDK等待和禁止修改的客户端路径限制。
UHD length4在CB/Main/High功能通过，但CB三对组中位／最慢仅
`+0.76%/+1.11%`，Main/High五对为`+0.36%/+0.61%`，instructions未下降，
默认仍是Annex B。当前1080p短路与600帧重排的driver self为2.35%/3.78%，
最大单节点只有0.53%/0.64%。
历史证据在 `.qa/tail-speed-20261209/remote-avc-ab/`、
`.qa/tail-speed-20261209/remote-avc-memchr-current-ab*/` 与
`.qa/tail-speed-20261209/remote-avc-skip16-ab/`；最终 UHD 证据在
`.qa/avc-uhd-memchr-ab-20261209/`、`.qa/avc-uhd-memchr-confirm-20261209/`、
`.qa/avc-uhd-cb-perf-20261209/` 与 `.qa/avc-uhd-memchr-perf-20261209/`。

AVC 尾速阶段 trace 的相邻输出间隔为 9.415 ms，单 AU 驱动内中位
8.161 ms，其中 SDK `DecodeVideoStream` 为 **7.579 ms**，映射 0.024 ms、
入队 0.410 ms、取图归还 0.018 ms。每帧固定一次 `NO_BITSTREAM`，随后
25 µs `nanosleep` 实测 0.131 ms。历史 `sched_yield` 自旋实验没有稳定
收益。最后 Render 到 End 仅 0.026 ms，提前提交无法覆盖客户端阶段。
证据在 `.qa/tail-speed-20261209/remote-avc-stream-trace/`。

VP8 的最终 Build ID perf 短采样有 349 个样本、238.174M cycles，其中
27 个顶层驱动样本合计 17.681M cycles，占整轮 **7.42%**。最大单点
`vpx::vp8_control` 占整轮 **2.03%**，其余分散在提交、取图和归还路径。
旧文档里「单点最高不足 1%」的结论已撤回。该短采样只用于 CPU 归因，
不替代尾速 A/B。尾速阶段 trace 的单 AU 中位为 7.230 ms，其中 SDK
`DecodeVideoStream` 为 **6.567 ms**，映射 0.028 ms、入队 0.457 ms、
取图归还 0.022 ms，空读和显式休眠均为 0。细轮询三对没有收益。证据在
`.qa/tail-speed-20261209/remote-vp8-perf/`、
`.qa/tail-speed-20261209/remote-vp8-stream-trace/` 与
`.qa/tail-speed-20261209/remote-vp8-pacing/`。

## 一览

| # | 缺口 | 现在被挡住什么 | 为何不能闭合 | 若闭合能得到什么 |
| --- | --- | --- | --- | --- |
| 1 | **HEVC Main 编码参数兑现**（能力已默认开放） | stock FFmpeg `hevc_vaapi` 已在 v56 输出可播放 HEVC，60/60 严格软解通过；stock mpv 软件解码经 `vo=gpu` 实际播放 60 帧通过 | SDK 固定替换 strong-intra 0→1、picture QP 30→26、CU-QP-depth 2→1。直接改写 PPS QP/depth 会使 CABAC `cu_qp_delta` 解析失步，严格软解失败，因此当前发布策略接受 SDK 实际参数并由 warning 和文档记录。VA caps 无法单独表达/修正这三项 | 标准客户端可编 H.265并播放；质量参数合同仍与请求不完全一致。完全兑现需要 SDK 旋钮或上游客户端/编码器改造 |
| 2 | **`vaPutSurface` 旧显示接口** | 只影响直接调用 `vaPutSurface` 的旧客户端。mpv `--hwdec=vaapi --vo=dmabuf-wayland --profile=fast` 已通过标准 `vaExportSurfaceHandle` 零拷贝播放 | libva 将 `draw` 定义为窗口系统 drawable；当前 DRM display 没有可赋值的通用 DRM/Wayland drawable。实现该回调需要新增窗口系统展示后端，当前 PRIME2 零拷贝路径不使用它 | 增加旧 VA 显示 API 兼容性；目标播放路径已不依赖它 |
| 3 | **H.264 High10**（不开放 VLD） | **10‑bit H.264 片源无法硬解**（回退软件或失败） | 2026-12-11 同源 3840×2160 60 AU 复核中，原生 CedarC `completed_statuses=0 shown=0 returned=0`；原装 OMX 虽有 58 次 chain，但 38 次报首片不为 0，首帧亮度与软件 `>>2` 参考 `0/3600` 匹配、MAE 130.166667 ⇒ 厂商 SDK 侧即坏，split‑10／高 8 位布局不可推进 | 能硬解 10‑bit H.264（较少见；主流 10‑bit 是 HEVC Main10，**已支持**）；代价：需厂商修 SDK |
| 4 | **MPEG‑2 Main**（负结果） | **含 B 帧的 MPEG‑2 Main 无法硬解**（DVD／广播／相机）。`MPEG2Simple` 已默认开放 ≤704×576 的逐行 I/P；1080p30 Main 私有候选在首 I 绑定后未从 SDK 得到当前图完成 | `VAPictureParameterBufferMPEG2` **无 `temporal_reference`**、FFmpeg 只传 slice、含 B 帧时**锚点显示位置不可知** ⇒ 标准接口给不出 SDK 所需锚点 | 能硬解 DVD/广播 MPEG‑2；代价：需非标准接口或 SDK 侧锚点推断（超出标准 VA‑API） |
| 5 | **GstVA 默认编码请求**（`vah264enc`／`vajpegenc`） | 发行版 GstVA 元素已注册，但默认管线首帧即失败、VE2 IRQ 不变。FFmpeg 的 H.264／JPEG 标准编码主路径不受影响 | `vah264enc` 固定请求 slice alpha/beta deblocking offset `2/2`，当前 `VencH264Param`、`VENC_IndexParamH264*` 和库字符串表都没有对应旋钮，实际 Cedar H.264 产物中的所有 slice 都是 `0/0`；`vajpegenc` 请求 `VAEncPackedHeaderRawData`。2026-12-09 的 Q50 NV12 逐字节探针确认客户端 SOS 写 `Se=0`，而 Cedar AC 熵流必须使用 `Se=63`，客户端头不能直接拼接。静默忽略会违反客户端请求合同 | 可用 GStreamer 编码生态；代价：需 GstVA 暴露可配置 offset／修正 raw header，或厂商 SDK 增加对应能力 |
| 6 | **FFmpeg/mpv pure Baseline UHD** | 驱动已接受真实 `VAProfileH264Baseline` 3840×2160，stock GStreamer 72 帧全像素通过。原版 FFmpeg 7.1.5 与 mpv 在代码内 `profile 66 not supported for hardware decode` 检查处停止，未调用驱动 | FFmpeg `h264_vaapi` 的 client profile 表不含 Baseline UHD 映射。用户禁止修改 VA 客户端，驱动也不能把 Baseline 伪装成另一种 profile而不改变码流语义 | 更新标准客户端 profile 表后可由目标 mpv 使用；当前 GStreamer 已可用 |
| 7 | **stock GStreamer VP9 P0 IVF** | FFmpeg/mpv 的 VP9 Profile 0 1080p60 长流及精确 UHD30/UHD60 已通过，但 stock `vavp9dec` 在 `ivfparse` 处 `not-negotiated`，解码器未建立 | 发行版 GstVA 1.26.2 的 caps/元素协商不接受该 P0 IVF 组合。用户禁止修改 VA 客户端 | 可补 GStreamer P0 覆盖和 VA/OMX 同客户端尾速；当前 FFmpeg/mpv 已可用 |
H.264 `0/0` 的只读码流解析证据在
`.qa/h264-deblock-offset-audit-20261209/`。

## 已关闭

- **VA PRIME2 + `dmabuf-wayland` 当前会话零拷贝播放。** AVC 1080p60、
  HEVC Main8 UHD60、HEVC Main10 UHD60 各 120 帧均保持 VAAPI 硬解和
  `dmabuf-wayland` 输出，无协议 7、无 copy 回退。已完成 surface 在
  `vaDestroyContext` 后仍保留可导出状态，收尾 `vaExportSurfaceHandle()` 不再失败。
  证据在 `.qa/dmabuf-wayland-lifecycle-fix-20261209/`；较早的 KWin 失败证据
  `.qa/playback-dmabuf-fast-20261208/` 仅作为历史记录。
- **HEVC Main10 old-GOP 映射归还。** 旧 GOP reset 已核对 reset 前
  `display=0`、decoder 所有权完整，reset 后为 `[0,0,expected_empty]` 且
  全部 fd/IOVA/VE 身份不变。从未进入显示队列的 decoder-returned picture
  因此获得 reset-return 证据并进入 idle cache。600 帧 IOVA 由
  `100/100/501` 降到 **`3/3/598`**。同 boot 三对 600 帧尾速中位／最慢
  由 **58.325／57.465** 提升到 **63.016／62.889 fps**，提升
  **8.04%／9.44%**。基线/候选 600 帧 framemd5 完全一致，SHA-256
  `4acd4bdb…`，PTS 字段相同。证据在
  `.qa/hevc-main10-reset-return-20261210/`。
- **H.264 quiescent 显示归还与8槽边际。** vendor ledger在
  `display=0`且decoder持有数与本地未归还mapping数一致时，为从未进入
  显示队列的picture补齐显示归还证据。600帧三B长片4→8槽尾速中位／最慢
  由**107.565／106.792**提高到**115.249／114.822 fps**，IOVA由
  `144/144/456`降为`8/8/592`。8/11/12/16/32槽的IOVA相同，8槽即边际
  点。最终与原装OMX同boot三对为VA`114.624／114.566 fps`、
  OMX`115.656／110.795 fps`，VA中位只低**0.89%**、最慢轮高
  **3.40%**。150帧短片六对为VA`122.055／120.897 fps`、OMX
  `121.999／121.373 fps`，VA中位高**0.046%**、最慢只低
  **0.392%**。600帧和3840×2160 High B2 `framemd5`分别保持
  `5cae840c…`、`0dfb3db4…`；目标mpv两腿decoder drop为0，保持
  `dmabuf-wayland vaapi[nv12]`。证据在
  `.qa/h264-idle-slot-curve-20261210/`与
  `.qa/h264-idle8-final-gate-20261210/`。
  另试关闭 verbose 时跳过第三 FBM 计数和纯日志 slot 扫描，六对短测
  逐对中位 `-0.75%`、组中位 `-0.76%`，只有 2/6 对为正，候选已撤回。
  证据在 `.qa/h264-lazy-ledger-short-ab-20261210/`。
- **stock FFmpeg UHD imported encode producer。** 显式设置
  `-init_hw_device drm=gpu:/dev/dri/renderD128`、
  `-init_hw_device vaapi=enc@gpu` 和 `-filter_hw_device gpu`，再用
  `hwupload=derive_device=vaapi`，即可完成
  `VAAPI→DRM_PRIME→VAAPI`。UHD imported PRIME/PRIME2 自 2026-12-10
  起默认开放，`LIBVA_CEDARC_ENC_UHD_IMPORTED=0` 仅作诊断关闭。
  最终候选在未设置该开关时用 stock FFmpeg 完成65/65与600/600，
  码流 SHA-256 分别为 `4253391c…`、`29d03b2c…`，严格软解通过，
  VE2分别为`+65`、`+600`，`CmaFree`保持不变。
  VE2 encode/fetch 隔离默认启用；600帧四臂同码流，最终默认臂尾速
  **29.290 fps**，`CmaFree`不变。JPEG Q50 的3帧、三对60帧及修复后
  120帧全通过，正常与imported的120帧码流SHA相同。
  历史CMA-only imported尾速`18.513–18.738 fps`与隔离失败只作为旧构建证据。
  `LIBVA_CEDARC_ENC_UHD_FORCE_PRIME1=1` 另验了 ABH/PRIME1 fallback：
  2帧与两对60帧和PRIME2逐字节一致，120帧完整输出同为
  SHA-256`6dab32f2…`、严格软解120/120、CMA回差0、VE2+120。
  证据在 `.qa/render-dmabuf-default-20261210/`、
  `.qa/system-imported-uhd-isolate-20261210/`、
  `.qa/renderd128-imported-uhd-20261210/`、
  `.qa/imported-transient-binding-20261210/`与
  `.qa/legacy-prime1-fallback-20261210/`。
- **DMA-BUF exporter 绑定。** VE2 位于 IOMMU group 0 时，编码输入不再
  要求 exporter 名称属于 CMA/system 白名单。system heap 的30段SG输入已
  实测经IOMMU映射并正常编码；其他未列名exporter首次使用输出一次运行时
  warning。KMD仍只返回首个`sg_dma_address`，但Linux 6.6
  `iommu_dma_map_sg()`把完整SG表映射到一段连续IOVA。无IOMMU时继续只接受
  CMA或其他可证明连续对象。证据在
  `.qa/dma-buf-import-audit-20261210/`与
  `.qa/system-dmabuf-encode-20261210/`。
- **纯 DMA-BUF 解码的输出对象无整帧 CPU 同步。** HEVC Main8 120 帧
  `wrapped_avframe -f null` 对 12,533,760 B 输出 backing 为 0 次
  `DMA_BUF_IOCTL_SYNC`；同源 10 帧 `hwdownload` 正对照出现 60 次同步。
  VE 直接写 VA backing，未发现项目驱动的 CPU 像素复制。当前 FBM 仍会创建
  内部 picture 池；其内存占用和首次建池成本存在，但稳态没有测得整帧 DRAM
  复制。证据在 `.qa/dmabuf-purity-20261209/`。
- **VP9 P0／MPEG‑2 Simple 只读 `vaDeriveImage`。** 两条已完成解码路径现在与
  H.264、HEVC 等路径相同，只接受已完成、未在构造中的原生线性 NV12 表面，
  并以 `vaMapBuffer2(READ)` 映射。不可写、导入面、上传面和未完成表面仍拒绝。
  `vaQueryImageFormats()` 也纳入 `CC_CAP_VP9`／`CC_CAP_MPEG2`，避免仅启用
  这两类解码时错误返回零格式。当前完整 `make rust-check` 为 87 passed；
  AArch64 候选包为
  `build/packages/derive-vp9-mpeg2.deb`。板端原版 FFmpeg 初始化探测已实见
  `vaDeriveImage` 成功，但其通用 `hwmap` 的 DRM 派生与同设备 direct map
  均在该客户端层返回 `ENOSYS`；发行版 GstVA 也无可用 CPU sink／postproc
  路径。该支路当前没有可执行的逐帧标准客户端验收。
  MPEG-2 Simple 的既有 `vaCreateImage`／`vaGetImage` 读回已用原版 FFmpeg
  复验 1/1 帧与 PTS，Y/UV 最大绝对差均 1，VE0 `+3`、VE2 不变。
- **MPEG‑2 Simple 标准 mpv 播放。** 320×256 全 I MKV 96 帧在
  `LIBVA_CEDARC_MPEG2=1` 和进程私有
  `--hwdec-codecs=mpeg2video --hwdec=vaapi --vo=dmabuf-wayland`
  下通过实时与 `--untimed` 两腿，rc=0、decoder/frame drop 均 0，
  VE0 各 `+288`。libva trace 的 96 次 `vaEndPicture` 全部成功，
  16 次视频 export 覆盖全部帧，形式均为单对象线性 NV12。
  证据在 `.qa/mpeg2-mpv-dmabuf-20261209/remote/`。
- **MPEG‑2 Simple 连续 I/P 与默认上报。** 驱动现保留上一 I 参考和同一
  解码器实例，P 的 forward surface 必须匹配已接受 token、结果和 backing；
  v57 通过重复序列头及扩展让每个完整 VA AU 在 `eos=0` 下同步完成，
  两条原片与一条压力片均验证通过，见[逐帧对照](HIL-MATRIX.md#mpeg-2-simple-单帧完成)。
  早期版本的原版 FFmpeg 在未设置
  `LIBVA_CEDARC_MPEG2` 时加载默认包，704×576、5 I＋55 P 共 60/60 帧，
  VE0 `+125`、VE2 0、`CmaFree` 回差 0。原始 NV12 的 Y/UV 对软件参考
  最大绝对差均为 2，不作为 bit-exact 结果。`vainfo` 默认列出
  `VAProfileMPEG2Simple: VAEntrypointVLD`。证据在
  `.qa/mpeg2-simple-ip-20261210/`。
- **动态 decoder reference binding 回归。** 编码 transient-surface 修复曾
  在 decoder `n=0` context 的第二 AU 清掉 `bound`，导致 VP8、VP9 P2 和
  MPEG‑4 首帧后参考拒绝。当前仅在 encoder 的 non-context target 上释放
  transient binding，decoder surface 保留到 `vaDestroyContext`。最终包
  七码流 **840/840**，imported H.264 65/65、600/600 严格软解通过。
  证据在 `.qa/decode-reference-binding-final-20261210/`。
- **DMA-BUF 表面递送节奏。** MPEG‑2 96 帧 trace 为 96 次成功 End、
  2 次初始化 Sync、16 次视频 export，没有逐帧重新 export 或 Sync。
  HEVC Main8 新内核 600 帧 trace 仍为每 AU 在 End 等待完成、VO 按表面池
  export，status/query 为 0。证据分别在
  `.qa/mpeg2-mpv-dmabuf-20261209/remote/` 与
  `.qa/va-call-pacing-kernel-20261209/untimed-600/`。
- **当前 KWin 的 UHD DMA-BUF 消费。** 新内核 boot `f51f8f33…` 的 240 帧
  Wayland 协议记录含 19 个线性 NV12 buffer、46 次 video-surface attach、
  43 次 buffer release、12 次 presented 和 4 次 discarded。Y/UV offset、
  pitch 和 modifier 一致，没有协议 7。KWin 正常消费并归还缓冲，当前尾差
  来自上游持续吞吐与 mpv 实时调度。证据在
  `.qa/kernel-wayland-feedback-20261209/remote/` 与
  `.qa/kernel-wayland-feedback-20261209/remote-untimed/`。
  同内核 `--untimed` 对照把 video-surface attach 提高到 241 次、
  buffer release 240 次，frame/decoder drop 均为 0。

## 已校正的环境问题

- **libva 1.22 forced PRIME 1 trace crash。** 当
  `vaExportSurfaceHandle` 返回 `UNIMPLEMENTED` 时，libva trace 仍按
  `VADRMPRIMESurfaceDescriptor` 打印 FFmpeg 未初始化的输出结构，可能遍历
  伪造的 `num_objects` 并 SIGSEGV。ABH/PRIME 1 诊断因此必须关闭
  `LIBVA_TRACE`。这不影响无 trace 的 stock FFmpeg fallback。
- **GstVA 并非 0 features。** GStreamer 默认按厂商字符串筛选 VA 驱动；CedarC 未在默认白名单内。
  设置 `GST_VA_ALL_DRIVERS=1` 后，发行版 `libgstva.so` 注册 **9 features**，包括
  `vah264dec`、`vajpegdec`、`vavp8dec`、`vavp9dec`、`vah265dec` 及对应编码元素。
- 性能包 `8513be08…` 已用同源矩阵验证 AVC High 150/150、MJPEG 300/300、VP8 600/600，自然 EOS、可用源 PTS、
  可见像素和 VE IRQ 全部一致。HEVC Main8 另以 UHD60 120/120 验证。
- GstVA 的剩余限制是 Main10/P2 仍按 10-bit RT format 协商，当前驱动只接受 8-bit NV12 RT format。
  标准 CPU 读回和像素验收继续由 FFmpeg／`vaGetImage` 覆盖。
- **GstVA 的原生内存 feature 是 `VAMemory`。** `libgstva.so` 声明
  `video/x-raw(memory:VAMemory)`，不直接把 decoder 输出暴露成
  `video/x-raw(memory:DMABuf)`。只要求普通 `video/x-raw` 会触发 system-memory
  下载，HEVC Main8 UHD60 仅约 **42.5～43.5 fps**，不能据此判断 VA 零拷贝能力。
  对 native-memory 性能必须显式协商 `VAMemory`，OMX 对照则协商 `DMABuf`。
- **mpv 默认 `hwdec-codecs` 不含 MJPEG。** 目标
  `--hwdec=vaapi --vo=dmabuf-wayland` 命令对 MJPEG 会软件解码并在上传阶段
  失败。进程私有加 `--hwdec-codecs=mjpeg` 后 120 帧通过，保持
  `hwdec-current=vaapi`、`dmabuf-wayland vaapi[nv12]` 和 VE0 按帧增长。
- **mpv/FFmpeg 的 MPEG‑4 MP4 容器初始化时序。** 显式
  `--hwdec-codecs=mpeg4` 后，mpv 0.40 对 MP4 中的 Simple Profile 以
  `coded_width=0` 调用 VAAPI config，被驱动约束 `min_width=176` 拒绝。
  进程私有加 `--demuxer-lavf-probe-info=yes` 后，1080p 原始 MP4 的实时
  300 帧显示侧掉 9 帧，`--untimed` 为 0，两腿 decoder drop 均为 0，
  保持 `hwdec-current=vaapi`、`dmabuf-wayland vaapi[nv12]`、VE0/VE2
  `+300/+0`。因此 MP4 初始化边界已有标准客户端选项。
  同一压缩码流无损 remux 为 AVI 或 MKV 后均通过 100 帧
  `dmabuf-wayland vaapi[nv12]`、VE0 `+102`；1080p ASP AVI 也通过，
  VE0 `+103`。因此同一 VA 解码和零拷贝路径可用，边界在 MP4
  容器的客户端初始化时序。同一包的 FFmpeg CLI MP4 300 帧 rc=0。
  2026-12-09 的 `0x0` 最小尺寸候选越过了 VA 约束检查，但 FFmpeg 随后在
  `av_image_check_size(0,0)` 拒绝，未创建 context、surface 或 VE IRQ。
  候选已撤回，确认需由 `--demuxer-lavf-probe-info=yes` 等客户端行为
  在解析出真实 coded dimensions 后再初始化 VA。
  证据在 `.qa/mpeg4-zero-min-mp4-20261209/`。
  720×576 MP4/MKV 在 VA 初始化后仍有 KWin/PVR display-fd 错误，单独记录在
  `../linux-aw2511/mpv.md`。
- **stock GstVA 没有 MPEG‑4 decoder 元素。** 板上 1.26.2 未注册
  `vampeg4dec` 或 `vaapimpeg4dec`，MPEG‑4 native-memory 管线在 caps link
  阶段失败且 VE0 不增长。MPEG‑4 功能与性能验收继续使用原版 FFmpeg。
- 解码配置现在由独立属性校验处理，不再误走编码 rate-control 校验；请求不支持的真 10-bit
  RT format 时，驱动会打印一次 warning，提示使用高 8 位 NV12 的 8-bit VA config。
- 标准 `VAConfigAttribEncJPEG` 已按 3 components／1 scan／2 Huffman／2 quantisation tables 上报。
  `vajpegenc` 因此通过 reconfiguration；后续 raw packed-header 请求属于上表第 5 项。
  2026-12-09 的逐字节复核对同一 320×256 NV12 Q50 取得客户端 815 B 头和 Cedar 815 B
  比较前缀。DQT 0/1、DHT 0/1、SOF 相同，但客户端额外发送 DHT 2 DC/AC，APP0 minor
  version 与 marker 分组不同，SOS 尾字节为 `000000` 对 `003f00`。因此当前驱动继续
  拒绝 `VAEncPackedHeaderRawData`，不能靠简单拼接或静默丢弃闭合。证据在
  `.qa/jpeg-packed-header-20261209/comparison.json`。

## 对当前目标的影响汇总

- **解码吞吐对齐（六行＋ASP）：无影响**——这些行都是已开放能力。
- **编码**默认可用 H.264 Baseline／CB／Main／High、JPEG Baseline 和
  HEVC Main。HEVC Main 只接受已验证的请求和 SDK 参数替换，详见上表。
  `vah264enc`／`vajpegenc` 的默认请求仍未通过，按第 5 项处理。
- **显示**：无 `vaPutSurface` 旧 VA 上屏路径；`dmabuf-wayland` 已通过标准
  `vaExportSurfaceHandle` 完成零拷贝上屏。
- **4K60+10% 调度前提**：HEVC Main10/HDR10 的 v44 最终包在
  `taskset -c 6-7` 下达到 Main10 `69.451 fps`、HDR10
  `67.830 fps`；默认调度约 63–65 fps。CPU 6/7 为 2.002 GHz，
  CPU 0–5 为 1.794 GHz。驱动不修改客户端全局亲和性，性能验收命令需
  显式使用 `taskset -c 6-7`。
- **实时呈现**：同一 CPU 6/7 播放中 decoder drop 为 0，但 KWin/PVR
  实时显示侧仍有 Main10 129、HDR10 414 drop；只绑定 CPU 6 会让
  Main10 增至 343。显示侧问题继续记录在
  `../linux-aw2511/mpv.md`，本轮不修改 GPU 栈。
- **片源覆盖**：10‑bit H.264、含 B 帧的真实 MPEG‑2 不可硬解。
- **验收口径**：FFmpeg 是主性能口径；GstVA 在设置 `GST_VA_ALL_DRIVERS=1` 后可用于补充功能与同客户端对照。

## 相关章节（`docs/OMX-DECODE-TARGETS.md`；行号会随追加变化，用 grep 定位）

- 「能力缺口固化清单」`grep -n "能力缺口固化清单"`
- 「能力缺口的影响说明」`grep -n "能力缺口的影响说明"`
- 「GstVA 标准客户端打通」`grep -n "GstVA 标准客户端打通"`
- 「六行差距的定稿归因」`grep -n "六行差距的定稿归因"`
- 「隔离产物审计：主树缺失的已验证能力仅 3 项」`grep -n "隔离产物审计"`
