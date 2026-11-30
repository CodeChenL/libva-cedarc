# 纯 Rust 迁移前的 C 源码存档

`native-and-build.tar.gz` 冻结迁移前的 `native/`、`Makefile` 和 `mk/`。
只保存项目自有源码与构建规则，不含厂商库、SDK 原件、媒体或构建产物。
这是只读参考，正常构建不会从存档编译 C 回退实现。

在本目录用 `sha256sum -c SHA256SUMS` 核对存档；可用
`tar -xOzf native-and-build.tar.gz native/driver.c` 查阅单个文件。
`NATIVE.SHA256SUMS` 记录归档时各文件的原始字节哈希。
`replaced-c-tests.tar.gz` 保存改用 Rust 测试前、通过文本包含驱动实现的 C 测试。
`legacy-clients.tar.gz` 保存四个历史板测客户端；它们不再是构建目标。
`pruned-driver-before-port.tar.gz` 保存最终切换前、去掉旧回退分支后的 `native/driver.c`。
