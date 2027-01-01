# RBay OS 1.0.0 裸机安装指南

这张安装盘基于 Debian 13 netinst。它从 U 盘启动，把 Debian 和 RBay 装进你选定的系统盘。**安装前备份重要数据，关机断开所有数据盘和备份盘，只保留一块准备重装的系统盘。** 先不要接入已有的 NAS 阵列。

## 1. 选镜像，制作启动 U 盘

- **AMD64**：Intel 或 AMD 的 64 位主机，支持 BIOS 或 UEFI 启动。
- **ARM64**：能通过通用 UEFI 启动 Debian 的 64 位 ARM 主机。不是树莓派专用镜像，也不适用于 Apple Silicon Mac 原生裸机安装。想在 Mac 上体验，请用[虚拟机版](../README.md)。

裸机安装不需要 QCOW2 或 CIDATA 登录盘。实际启动、网卡和磁盘控制器支持取决于硬件与固件；不保证 Secure Boot 兼容。这是基于 Debian 的 RBay 定制介质，不是 Debian 官方原盘。

1. 在存放 ISO 的目录里核对 SHA-256。macOS 用 `shasum -a 256 "镜像文件名.iso"`，Linux 用 `sha256sum "镜像文件名.iso"`。替换为实际文件名，与同版**RBay** 校验清单中对应文件的摘要逐字比较；不一致就停止。原版 Debian 的摘要不适用于定制 ISO。
2. 用 balenaEtcher 等图形工具，选择 ISO，再按型号和容量核对目标 U 盘。写入并等待校验结束，随后安全弹出。**此操作会清空 U 盘**。应将镜像写到整个 U 盘，而不是把 ISO 复制进某个分区。参见 [Debian 制作启动盘说明](https://www.debian.org/releases/trixie/amd64/ch04s03.en.html)。

## 2. 在目标主机上安装

1. 接好显示器、键盘和有线网络，准备可访问 Debian 软件源的网络环境。插入 U 盘，开机进入一次性启动菜单，选择该 U 盘，再选 **RBay OS Install**（文本界面）或 **RBay OS Install (graphical)**（图形界面）。标有 **Debian only** 的选项不安装 RBay。
2. 按提示选择语言、键盘、网络和时区。创建个人管理员账号，**不要取名为 `rbay`**，该账号留给系统服务。RBay 安装项默认禁用 root 直接登录，首个普通账号通过 `sudo` 管理系统。为这个普通用户设置独立的强密码。参见 [Debian 账号设置说明](https://www.debian.org/releases/trixie/amd64/ch06s03.en.html#di-user-setup)。
3. 在分区界面手动选择系统盘。新装可用「向导式分区 — 使用整个磁盘」。**此选项会清空所选磁盘。** 在最终写入前再次核对型号、容量和分区变更；如果分不清系统盘和 U 盘，请返回，不要确认写入。若询问引导器安装位置，同样选系统盘。
4. 等待安装完成。按提示拔出 U 盘并重启，从系统盘启动。先不要接回数据盘。

## 3. 首次登录与验证

用刚创建的用户登录主机，在本机终端执行：

```sh
hostname -I
sudo /usr/local/sbin/rbayctl status
sudo cat /etc/rbay/agent.env
```

记下主机的局域网地址，确认输出包含 `state=healthy`。最后一条命令只在自己的终端查看，取 `RBAY_TOKEN=` 右侧的值。**这是控制台令牌，不是 Linux 登录密码。** 不要把令牌写进网址、命令行参数或截图。

在管理电脑上打开另一个终端，将 `用户名` 和 `主机地址` 替换为实际值：

```sh
ssh -p 22 -N -o ExitOnForwardFailure=yes -L 127.0.0.1:8791:127.0.0.1:8791 用户名@主机地址
```

首次连接先核对主机指纹。隧道建立后保留终端，打开 [Web 控制台](http://127.0.0.1:8791/console/)，输入令牌。RBay 只监听主机回环地址，直接访问局域网 IP 的 8791 端口不会打开控制台。

在「文件」中上传一个小测试文件，下载核对内容。默认数据池在系统盘的 `/var/lib/rbay/data`。确认能独立启动和读写后，再关机接回数据盘，核对启动顺序，按[多存储池与网络共享说明](../../agent/README.md)配置已有挂载点。已有数据盘不需要重新分区或格式化。

## 故障排查

- **没有安装菜单**：确认镜像架构、固件启动模式和 U 盘写入校验。重启又回到安装菜单时，拔掉 U 盘并选系统盘启动，不要重复分区。
- **安装器找不到系统盘或网卡**：核对控制器与驱动支持。不要把其他盘当成目标，也不要随意切换已有 RAID 控制器的工作模式。
- **SSH 连不上**：在主机上检查 `hostname -I` 和 `sudo systemctl status ssh`。若管理电脑的 8791 已被占用，将转发参数改为 `127.0.0.1:18791:127.0.0.1:8791`，访问 `http://127.0.0.1:18791/console/`。
- **RBay 服务异常**：查看 `sudo journalctl -b -u rbay-init -u rbay-agent --no-pager`。若找不到 `rbayctl`，先确认是否从 RBay 安装菜单进入，以及安装最后阶段是否报错。可参考[在现有 Debian 上安装与恢复](../INSTALL.md)，无需先清空系统盘。

## 从源码构建

在隔离 Linux 环境中准备 Python 3.11+、xorriso、gpgv 和 Debian 角色公钥环（Debian 包名为 `debian-keyring`）。用普通账号执行构建。以 AMD64 为例，在本说明所在目录下运行：

```bash
base=https://cdimage.debian.org/debian-cd/current/amd64/iso-cd
iso=debian-13.8.0-amd64-netinst.iso
mkdir upstream
for f in "$iso" SHA256SUMS SHA256SUMS.sign; do
    curl --proto '=https' --proto-redir '=https' -fLsS "$base/$f" -o "upstream/$f" || exit 1
done
# 使用独立核对过的本版 Linux agent 二进制 SHA-256，而非压缩包摘要
agent=../../dist/rbay-agent-linux-x86_64
read -rp 'Agent SHA-256: ' sha
python3 build-iso.py amd64 "upstream/$iso" "$agent" "$sha" RBay-OS-1.0.0-amd64.iso
python3 verify-iso.py amd64 RBay-OS-1.0.0-amd64.iso
```

ARM64 使用对应架构的上游目录、文件名、`arm64` 参数与 `rbay-agent-linux-aarch64`。工具包解压后要把示例中的 agent 路径改为实际路径。

构建器锁定 Debian 13.8.0 与 [Debian CD 签名公钥指纹](https://www.debian.org/CD/verify)，同时检查上游签名、文件摘要、静态 ELF 架构。若 `current` 已更新，从 [Debian 历史镜像](https://cdimage.debian.org/mirror/cdimage/archive/) 取得同一版本的 ISO、清单与签名。不要直接跳过校验。上游签名只证明原盘，定制盘须另行校验。

- 构建不需要挂载磁盘。xorriso 保留启动结构和原内核、initrd，增加两个 RBay 入口和独立的负载目录。预置文件只配置基础软件、账号策略和安装收尾步骤，磁盘选择与写入确认仍由 Debian 安装器完成。管理员令牌在安装完成后的首次启动生成。
- 运行 `python3 test-iso.py` 校验菜单、预置策略与负载错误处理。`verify-iso.py` 只做离线结构检查，不代表硬件可用性或发行签名。
- 再在装有 QEMU、相应架构系统固件、cpio、gzip、OpenSSL、OpenSSH 客户端的独立 Linux 测试机上，以普通用户运行以下测试。将 `bios` 替换成 `x64` 可测 AMD64 UEFI；改用 ARM64 ISO 和 `aa64` 则测试通用 ARM64 UEFI。

```bash
python3 test-boot-menu.py RBay-OS-1.0.0-amd64.iso bios usb menu.png --wait 35 --enter 45
./test-install.sh bios RBay-OS-1.0.0-amd64.iso
```

第一条通过实际固件引导只读介质，需人工核对菜单与语言界面。第二条从 ISO 提取内核与安装 initrd，仅在临时副本追加自动应答及一次性测试凭据，使用同一 ISO 作只读安装源，对一块全新 12 GiB 虚拟磁盘自动分区和安装；随后不带安装盘或测试 initrd 启动并核对服务、登录与文件。测试脚本只接收 ISO，不接收目标设备路径。测试文件不写入交付 ISO。
