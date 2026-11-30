# 迁移前的 C 对照版

`cedarc-pre-rust-mainline.tar.gz` 是整理主树前的完整项目源码快照（119 个文件），
包括原 C 实现、同时期 Rust 迁移源码、Makefile、测试和归属声明。
当时仓库尚无 Git 提交，故不用无法复现的分支名作归档。未包含厂商 SDK/库、板端样片、
本地配置、测试日志、`.git` 或编译产物。快照及清单不参与当前驱动的链接。

在本目录执行，恢复到一个**新目录**而不是覆盖主树：

```sh
sha256sum -c SHA256SUMS
out=$(mktemp -d)
tar -xzf cedarc-pre-rust-mainline.tar.gz -C "$out"
(cd "$out" && sha256sum -c -) < SOURCES.sha256
```

安装或指定与旧版相同的开发依赖后，`make -C "$out" all` 构建 C 版
`cedarc_drv_video.so`。归档时在干净目录校验了每个文件并重新交叉链接出
AArch64 ELF。源码包 SHA-256：`7980174ef7f8a0e4d27279dc802120bc1a8816c17f5d095e01e96d429d34912a`。
