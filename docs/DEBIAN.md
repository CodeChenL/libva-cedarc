# Debian 打包

以本地 `../rsdk` `a5af215` 运行 `infra-package-update --dry-run --devcontainer-image trixie libva-cedarc`
生成的模板为底稿。此次只在暂存目录渲染；RSDK 原生 dry-run 仍会尝试克隆及本地提交，未在工作区直接运行。
生成的 `make deb` hooks 放到 [`mk/debian.mk`](../mk/debian.mk)，不覆盖项目的 Rust Makefile。
`debian/rules` 保留 debhelper 入口和 `.github/local/rules.local` 的项目规则。发布工作流及生成的项目许可证未导入。

## 构建

在已有依赖的 Debian Trixie arm64 环境中执行：

```sh
make deb
```

这会执行未签名的二进制包构建，产物由 Debian 工具写到源目录上一级。构建与运行均依赖
A733 本地供应的 `libcedarc-dev-2.0.0-arm64`；其中 `2.0.0` 是包名的一部分，
`1.0.7` 是已验的 Debian 包版本，也是打包依赖的下限，不锁定精确修订。新修订仍须兼容目标 ABI，
不自动算作通过板验。该包同时提供头和运行库，不在 Debian 官方仓库中。完整依赖见
`debian/control`。`make deb` 不会自动下载厂商库、安装软件或更改默认 VA 驱动。

已用 Debian Trixie arm64 开发容器的 Rust 1.85.1、bindgen 0.71.1 和 debhelper 13 完成
一次完整的 `make deb`，生成主包和 `-dbgsym` 包。该检查不涉及安装产物或访问板端设备。

## 开发容器

[`.devcontainer/devcontainer.json`](../.devcontainer/devcontainer.json) 来自同一次 RSDK 生成，
保留 Trixie 基础镜像和依赖准备 hook，不挂载 Docker socket 或宿主工作区的上一级目录。
请在原生 arm64 主机打开容器。缺少匹配 CedarC 包时，准备脚本只给出提示，不安装厂商包。
在容器内从本地软件源或已有 `.deb` 提供该依赖后，运行：

```sh
sh .devcontainer/setup.sh
make deb
```

准备脚本只在容器内安装 Debian 构建依赖；不把本地 CedarC 包写进镜像或构建产物。

## 二进制内容

包内是纯 Rust 驱动、六个普通 FBM anchor 和 `h265-matched`，安装在
`/usr/lib/aarch64-linux-gnu/dri/`。普通包的 HEVC anchor 固定指向
`/usr/lib/aarch64-linux-gnu/libva-cedarc/hevc-matched/`，该目录只包含九个指向外部 SDK 的相对链接。
驱动核对目录中的九个链接及其目标、anchor 的绝对 RPATH、所需接口和实际加载的闭包；
符合这些条件时自动上报 HEVC Main8/Main10 I/P。不按厂商文件 SHA 放行，也不回退到任意系统库。

厂商库、SDK 头、样片、归档和 HEVC wakeup anchor 均不入包。
`pkg.conf.template` 仅记录 RSDK 的 `trixie-test` 目标，不代表已发布。项目许可证未声明；
本地打包不授予分发权。

向原厂提供源码时，先确认共享范围和授权，再从已审查的提交导出，例如
`git archive --prefix=libva-cedarc/ --format=tar.gz -o ../libva-cedarc-source.tar.gz HEAD`。
不要打包整个工作目录：被 Git 忽略的 `.qa/` 含本地 SDK、媒体和板测日志，并非可分发源码。
