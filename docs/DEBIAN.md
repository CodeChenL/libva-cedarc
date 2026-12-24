# Debian 打包

以本地 `../rsdk` `a5af215` 运行 `infra-package-update --dry-run --devcontainer-image trixie libva-cedarc`
生成的模板为底稿。此次只在暂存目录渲染；RSDK 原生 dry-run 仍会尝试克隆及本地提交，未在工作区直接运行。
生成的 `make deb` hooks 放到 [`mk/debian.mk`](../mk/debian.mk)，不覆盖项目的 Rust Makefile。
`debian/rules` 保留 debhelper 入口和 `.github/local/rules.local` 的项目规则。发布工作流及生成的项目许可证未导入。

## 构建

在准备好依赖的项目 Debian Trixie 开发容器中执行：

```sh
make deb
```

目标包架构为 **arm64**，不是要求构建机为 arm64。amd64 容器运行本机的 Cargo、rustc、bindgen 和
debhelper；Rust 使用 AArch64 标准库，GNU 交叉工具链链接目标库。Debian 工具将未签名的包写到源码目录上一级。构建与运行均依赖
A733 本地供应的 `libcedarc-dev-2.0.0-arm64`；其中 `2.0.0` 是包名的一部分，
`1.0.7` 是已验的 Debian 包版本，也是打包依赖的下限，不锁定精确修订。新修订仍须兼容目标 ABI，
不自动算作通过板验。该包同时提供头和运行库，不在 Debian 官方仓库中。完整依赖见
`debian/control`。`make deb` 不会自动下载厂商库、安装软件或更改默认 VA 驱动。

## 开发容器

[项目开发容器](../.devcontainer/devcontainer.json)沿用 RSDK 的 `make devcontainer_setup` 入口，不强制镜像平台，也不需要 QEMU。
该目标注册 arm64 架构、更新 apt 索引，再执行 `apt-get build-dep --host-architecture=arm64 .`；
依赖只在 [`debian/control`](../debian/control) 声明。只挂载源码和接收产物的 `build/packages/`，不挂载 Docker socket 或宿主上级目录。
离线回归调用构建机上的 FFmpeg。Trixie 的 `ffmpeg` 带有 `Multi-Arch: foreign`，
在 amd64 容器中交叉构建 arm64 时由 apt 选择 amd64 可执行文件。

若容器内的 apt 源已提供 CedarC SDK，在宿主的仓库根目录执行 `devcontainer up --workspace-folder .` 即可准备依赖。
若 SDK 只有本地 `.deb`，首次启动先跳过生命周期命令，以便在解析构建依赖**之前**提供它：

```sh
devcontainer up --workspace-folder . --skip-post-create
devcontainer exec --workspace-folder . dpkg --print-architecture   # x86_64 宿主应为 amd64
```

将 `CID` 设为 `up` 输出的 `containerId`，`SDK` 设为你已有的厂商 arm64 `.deb` 路径：

```sh
devcontainer exec --workspace-folder . sudo dpkg --add-architecture arm64
docker cp "$SDK" "$CID:/tmp/local-cedarc-sdk.deb"
devcontainer exec --workspace-folder . sudo dpkg -i /tmp/local-cedarc-sdk.deb
devcontainer exec --workspace-folder . sudo rm /tmp/local-cedarc-sdk.deb
```

随后仍在宿主运行：

```sh
devcontainer exec --workspace-folder . make devcontainer_setup
devcontainer exec --workspace-folder . make deb
```

新建容器会把 `/workspaces` 的产物写到宿主 `build/packages/`，包括主包、调试包和 `.buildinfo`。
已运行的旧容器不会自动增加该挂载。仍可从主树运行上述命令，
再用 `docker cp "$CID:/workspaces/libva-cedarc_VERSION_arm64.deb" build/packages/`
取回主包，将 `VERSION` 替换为 `dpkg-parsechangelog -SVersion` 的输出。
构建依赖只安装到容器，产物不含厂商 SDK。

上述 SDK 安装步骤仅用于开发容器。Tina 1.5.5 的整包还包含系统 OMX、编码库和 `/etc/cedarc.conf`；
`preinst` 和 `postinst` 有移动、还原现有配置的分支。不要为了核对 HEVC 九库在共享板上重装 SDK。
候选整包及其与板端的差异见[九库对照](OMX-DECODE-HISTORY.md#hevc-main10-元数据-abi)。

## 二进制内容

包内是纯 Rust 驱动、六个普通 FBM anchor 和 `h265-matched`，安装在
`/usr/lib/aarch64-linux-gnu/dri/`。普通包的 HEVC anchor 固定指向
`/usr/lib/aarch64-linux-gnu/libva-cedarc/hevc-matched/`，该目录只包含九个指向外部 SDK 的相对链接。
驱动核对目录中的九个链接及其目标、anchor 的绝对 RPATH、所需接口和实际加载的闭包；
符合这些条件时自动上报 HEVC Main8/Main10，按已验的语法子集提交。Main10 的 A1 单片重排子集及功能、性能测点见[能力表](CAPABILITIES.md)。不按厂商文件 SHA 放行，也不回退到任意系统库。

`make deb` 会在构建结束后自动运行以下最终包复核。已有包也可单独检查：

```sh
devcontainer exec --workspace-folder . make deb-audit DEB=build/packages/PACKAGE.deb
```

审计核对包名、架构、八个 AArch64 ELF、驱动唯一导出、七个 anchor 的
`DT_NEEDED`、SONAME、RPATH、导出符号及 HEVC 九库相对链接。
`make deb` 还核对包版本与 changelog 一致。每次审计只清理自己在
`DEB_AUDIT_DIR` 下创建的临时子目录。

厂商库、SDK 头、样片、归档和 HEVC wakeup anchor 均不入包。
`pkg.conf.template` 仅记录 RSDK 的 `trixie-test` 目标，不代表已发布。项目许可证未声明；
本地打包不授予分发权。

向原厂提供源码时，先确认共享范围和授权，再从已审查的提交导出，例如
`git archive --prefix=libva-cedarc/ --format=tar.gz -o ../libva-cedarc-source.tar.gz HEAD`。
不要打包整个工作目录：被 Git 忽略的 `.qa/` 含本地 SDK、媒体和板测日志，并非可分发源码。
