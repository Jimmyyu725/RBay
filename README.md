<p align="center">
  <img src="assets/mark.svg" width="104" alt="RBay">
</p>

# RBay

[English](docs/README.en.md) · **简体中文** · [繁體中文](docs/README.zh-Hant.md) · [日本語](docs/README.ja.md) · [한국어](docs/README.ko.md) · [Deutsch](docs/README.de.md) · [Español](docs/README.es.md) · [Français](docs/README.fr.md) · [Italiano](docs/README.it.md) · [Nederlands](docs/README.nl.md) · [Polski](docs/README.pl.md) · [Português (Brasil)](docs/README.pt-BR.md) · [Русский](docs/README.ru.md)

RBay 是用 Rust 编写的 NAS 监控与管理工具。可直接连接已有主机，也可以从[基于 Debian 13 的 RBay OS 虚拟机镜像](os/README.md)启动。原生 macOS 客户端基于 GPUI 构建，可实时查看 CPU 和内存使用率、磁盘读写、网络流量及 Docker 容器状态。采集端支持 Linux 和 macOS，默认只读。无需云端账号，打开应用即可体验离线演示。

## 三种启动方式

### 1. 只看界面

如果已有 Mac 应用包，双击 **RBay.app**。从源码构建时，在装有 Xcode 和 Rust stable 的 Mac 上运行：

```sh
./scripts/build.sh
open dist/RBay.app
```

默认显示虚拟主机 **Atlas**。指标在本地生成，演示页不会请求远程主机，也不会挂载目录。重新打开应用时仍从演示开始。程序为本机架构构建，采用本地临时签名，未经过 Apple 公证。

### 2. 在 Mac 上查看真实数据

在源码目录执行：

```sh
./scripts/try-local.sh
```

脚本会在缺少二进制时构建客户端和采集端，生成一次性令牌，启动本机采集端并连接。关闭此窗口后临时采集端退出。不会安装系统服务。端口冲突时可运行 `RBAY_PORT=18791 ./scripts/try-local.sh`。

### 3. 连接自己的 NAS

1. 确认主机可以运行 Linux 独立程序、具备 SSH 访问条件。普通 SMB 共享地址或厂商管理页不能直接提供监控指标。在主机上使用对应架构的 `rbay-agent`，或在源码根目录编译：
   ```sh
   cargo build --release --locked --manifest-path agent/Cargo.toml
   ```
2. 在主机上准备一个随机令牌（例如用密码管理器生成 48 个英数字符）。在 Bash 中输入同一个令牌并启动采集端。此过程不回显令牌：
   ```bash
   read -rsp 'RBay token: ' RBAY_TOKEN; echo
   export RBAY_TOKEN
   ./agent/target/release/rbay-agent
   ```
   使用已编译的 Linux 包时，进入解压目录，将最后一行替换为 `./rbay-agent`。采集端只监听主机的 `127.0.0.1`，默认端口 8791。
3. 在 Mac 新开一个终端，替换 SSH 登录名与地址，保持会话运行：
   ```sh
   ssh -N -o ExitOnForwardFailure=yes -L 127.0.0.1:8791:127.0.0.1:8791 user@nas.example.org
   ```
4. 打开 RBay，点 **连接设备 → 添加设备**，保留 `RBay Agent` 模式和 `http://127.0.0.1:8791`，填入令牌，点 **验证并连接**。若连接第二台主机，请为它选择不同的本地端口。也可以使用自己的 HTTPS 反向代理地址。

## 可以看什么

| 快捷键 | 页面 | 功能 |
| --- | --- | --- |
| ⌘1 | 系统概览 | CPU、内存、温度与磁盘 I/O。点卡片查看各核心和 5 分钟、15 分钟、1 小时历史 |
| ⌘2 | 存储空间 | 系统卷、挂载卷已用空间；兼容门户可额外返回存储池与数据集 |
| ⌘3 | 网络流量 | 速率和按小时、天、月的收发总量。采集端按 UTC 统计，不区分内外网 |
| ⌘4 | Docker 容器 | 按运行状态筛选，展开查看镜像。主机需显式设置 `RBAY_DOCKER=1`，不会代为提权 |
| ⌘5 | 共享文件 | 点击用户添加的 SMB 地址交给访达，不接管账号或文件操作 |
| ⌘6 | 服务中心 | 浏览器打开自定义 HTTPS 链接和来自同源 HTTPS 服务目录的链接 |
| ⌘7 | 设备与连接 | 添加、切换、编辑、移除或重连主机；可随时返回演示模式 |

⌘R 手动刷新，⇧⌘P 暂停或继续，⌘W 退出。传感器缺失显示“—”。历史和流量存在采集端内存中，重启后重新积累。实时速率约每 2 秒刷新，存储容量可能延迟一分钟。不同卷可能共用一块盘，不要把显示值直接相加。

**Web 控制台、文件和存储**：启动采集端时加上 `RBAY_WEB=1`，通过本机或 SSH 隧道访问 `http://127.0.0.1:8791/console/`，输入同一令牌。也可从 Mac 的「共享文件」「存储空间」或设备页打开。文件功能默认关闭；将 `RBAY_FILES_ROOT` 设成已有专用目录的绝对路径后，可只读浏览和下载。仅当需要让持有管理员令牌的用户上传、新建目录、重命名、移入回收站、恢复文件或设置容量预警和保留空间时，才加 `RBAY_FILES_WRITE=1`。这些权限与 Docker 管理相互独立。

**只想试用？** 在源码根目录运行 `./scripts/try-console.sh`，或在解压后的 Mac 包里双击 `RBay Console.command`。自定一个至少 24 位的临时令牌，等终端出现 `listening` 后打开 `http://127.0.0.1:18791/console/`，输入同一令牌。每次新建两个演示池：`Team` 可读写，`Archive` 只读；不连接 Docker。按 Ctrl+C 停止，演示文件会保留。

**可选容器管理**：在主机上启动采集端时同时设置 `RBAY_DOCKER=1` 和 `RBAY_MANAGE=containers`。请先核对 `DOCKER_HOST` 和当前 Docker 上下文。开启后，**持有管理员令牌的人可以启动、停止和重启列表中的任意可管理容器**。在「Docker 容器」页展开一行即可操作；停止和重启会中断服务，客户端会再次确认。采集端拒绝停止或重启使用 `--rm` 的容器，避免 Docker 自动删除它。只需监控时，去掉 `RBAY_MANAGE` 并重启采集端。演示和门户模式始终只读。

## 多存储池与 RBay OS

在 `RBAY_WEB=1` 模式下，用 `RBAY_SITE` 代替 `RBAY_FILES_ROOT`，指向包含 `pools.json` 的私有目录。每个存储池对应一个已有目录或挂载点。管理员可在 Mac 的「共享文件」页打开「成员管理」或「网络共享」。成员用独立令牌登录 Web 控制台，只能按各池权限访问文件。SMB/NFS 规则只生成配置草稿，核对后须在服务器上手动应用。

RBay OS 支持 ARM64 与 AMD64。要直接安装在物理机上，请查看[裸机安装 ISO 指南](os/iso/README.md)。可先阅读[虚拟机快速上手](os/README.md)，也可以将服务[安装到已有 Debian 主机](os/INSTALL.md)。应用回滚、[系统包维护](os/UPDATES.md)和[关机整盘备份恢复](os/RECOVERY.md)是三种不同操作。

## 界面语言

默认跟随 macOS 的首选语言。点击侧栏底部的地球图标、按 **⌘,** 或打开菜单栏的「语言」菜单，随时切换语言。选择会立即生效并保存在本机。可选择「跟随系统」恢复自动选择。用 `--lang ja` 或 `--lang zh-Hant` 等参数启动，只对本次运行生效。

## 数据与连接

- Mac 只把设备名称、地址、连接模式、共享路径和服务链接保存在 `~/Library/Application Support/RBay/servers.json`。这些字段请勿放入密钥。访问令牌单独处理，只在进程内使用；重新启动后需重新输入。移除设备只影响 Mac 上的配置。
- 除本机回环 IP 外，接口只接受 HTTPS。客户端不跟随跳转。SMB 路径示例：`smb://nas.local/Shared`。服务链接示例：`https://photos.example.org`。多个地址用逗号分隔，均应省略登录信息、查询参数和片段。
- “兼容门户”只面向已经实现相同 JSON 协议、由网络或反向代理控制访问的 HTTPS 服务，不发送令牌。门户模式按互联网和局域网分别显示流量，时间按门户标签。字段和接口见 [采集端说明](agent/README.md) 和 [数据模型](src/model.rs)。
- 连接超时请检查隧道。提示“采样已过期”时检查采集端与两台主机的系统时钟。仅显示离线演示时，请先添加或选中设备，勿将模拟值用作真实诊断。

## 开发与验证

Mac 客户端与采集端各自锁定依赖。Linux 只需进入 `agent/` 编译和测试，不需要图形库。Mac 上可从根目录运行：

```sh
./scripts/check.sh
./scripts/build.sh
./scripts/build-agent.sh
dist/RBay.app/Contents/MacOS/RBay --probe
./scripts/try-local.sh --probe
```

`./scripts/check.sh` 还会用临时目录和本机端口测试文件和存储接口，不访问现有 NAS。安装 Playwright 和 Chrome 后，可加 `RBAY_TEST_BROWSER=1` 运行桌面与窄屏浏览器用例。Apple Silicon Mac 还可运行 `./scripts/test-vm.sh`，在不挂载宿主目录的临时 Debian 13 虚拟机中验证文件、存储和真实 Docker 操作。

第一个探测读取离线演示；第二个启动真实本机采集端。连接已有采集端时先在环境变量中设置令牌，再传 `--probe --url http://127.0.0.1:8791`。探测失败退出码为 1，参数错误为 2。源码中的 [MIT 许可证](LICENSE) 适用于本项目代码，第三方依赖沿用各自许可。

## 本地打包

在干净的 Git 检出目录里用 Python 3.11+ 运行 `python3 scripts/package.py`。脚本从当前提交导出不含 Git 历史的源码包；如果已构建应用和本机采集端，同时生成 Mac 压缩包。已有 `dist/rbay-agent-linux-{x86_64,aarch64}` 交叉构建文件时也会打包 Linux 版本。打包前须从同一提交重新构建所有程序，避免误用旧产物。可在构建和打包前设置 `RBAY_DIST=dist/preview.noindex` 并导出该变量，将预览版与正式版分开。脚本不上传任何内容。
