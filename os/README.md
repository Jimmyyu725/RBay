# RBay OS 1.0 · 安装方式\n\n**在 Intel / AMD 主机或通用 ARM64 UEFI 设备上直接安装**：请使用[裸机安装 ISO 与安装指南](iso/README.md)。下面的双盘流程只适用于虚拟机版。\n\n## 虚拟机版

**系统盘是 QCOW2，登录盘是 CIDATA ISO，启动时要一起接入。** 系统盘自带 Debian 13、RBay 采集端和 Web 控制台。登录盘只带你指定的 SSH 公钥和新用户名，不是安装光盘。不需要云端账号，也没有默认管理员密码。

## Apple Silicon Mac

1. 下载或复制同一版本的 **arm64** 系统盘与工具包，解压工具包。在支持 ARM64 和 QCOW2 的虚拟机软件中创建 Linux 虚拟机，使用 UEFI、VirtIO 磁盘和 DHCP 网络。建议从 2 核、2 GiB 内存起步。保留原始系统盘，给每个实例各用一份新的可写副本。若要扩容，可在首次启动前使用 QEMU 的 `qemu-img resize 实例副本.qcow2 8G`。
2. 在工具包目录打开终端，用 [Mac 工具](MAC-SEED.md) 创建一张供此实例使用的登录盘。下方假设你已持有一对 Ed25519 密钥，且公钥位于示例路径。

```bash
./make-seed-mac.sh rbadm "$HOME/.ssh/id_ed25519.pub" rbadm.iso
```

3. 把实例副本设为第一启动盘，另接入只读的 `rbadm.iso`。首次开机完成后，通过虚拟机软件或控制台查找地址。连接时核对 SSH 主机指纹，按实际网络替换地址：

```bash
ssh -i "$HOME/.ssh/id_ed25519" -o ExitOnForwardFailure=yes \
  -L 127.0.0.1:8791:127.0.0.1:8791 rbadm@VM_ADDRESS
cloud-init status --wait
sudo /usr/local/sbin/rbayctl status
```

4. 保持 SSH 连接。按 [安装说明](INSTALL.md) 在自己的终端查看首次开机生成的管理员令牌。在 Mac 浏览器打开 http://127.0.0.1:8791/console/ 或从 RBay.app 添加同一地址。管理员可以设定成员权限，成员登录 Web 端后只看到获授权的文件。
5. 验证成功后关机，取下登录盘并妥善保管。不要向他人分发用过的实例副本。如果只想试用界面，不需要虚拟机：在 Mac 预览包中运行 `RBay Console.command`。

## 其他场景

- **Intel、AMD 虚拟机**：选择 amd64 镜像。Linux 下准备登录盘、启动 QEMU、从校验过的官方 Debian 基线构建系统盘，见 [镜像说明](IMAGE.md)。
- **已有 Debian 13**：Linux 采集端压缩包内含 `rbay-agent`、其独立校验和及 `os/` 目录。在解压目录核验校验和后，参照 [安装说明](INSTALL.md) 使用 `sudo ./os/rbayctl install ./rbay-agent "$EXPECTED_SHA256"`。这会安装服务，不会重装 Debian。
- **应用升级和站点恢复**：见 [rbayctl](INSTALL.md)。**Debian 软件包维护**与**虚拟机整盘恢复**分别见 [系统更新](UPDATES.md) 与 [关机备份](RECOVERY.md)。
- **存储与网络共享**：默认数据池位于系统盘，生产数据应放在单独备份的数据卷上。可管理已有目录和已挂载的存储池；没有自动分区或创建 RAID 的功能。控制台输出的 SMB/NFS 配置需由管理员安装对应服务、检查文件系统权限并应用。启用控制台并不会自动开放网络共享。

虚拟机系统盘和裸机安装 ISO 是独立的本地候选产物，未提供自动更新源。系统盘中的 Debian 软件包和 Rust 依赖各自遵循上游许可。请在公开分发前另行核对来源、再分发条件与发布签名。

## 开发验证

- 源码根目录运行 `./scripts/check.sh`，检查本地化、Rust、回环 HTTP、站点隔离、安装器和镜像输入。Mac 另测首启盘与原生客户端；可选 `RBAY_TEST_BROWSER=1` 执行浏览器流程。
- `./scripts/test-vm.sh` 在 Apple Silicon 上创建临时 Debian 虚拟机，使用新建磁盘文件测试 Btrfs RAID1、挂载 SMB/NFS 并测试授权；再对真实 Docker 联调。测试不在现有业务主机进行。Btrfs 阵列仅为验收夹具，并非控制台中的建池向导。
- 在隔离 Linux 构建机上，从工具包目录运行 `./test-boot.sh arm64 RBay-OS-1.0.0-arm64.qcow2 1.0.0`；AMD64 替换架构和文件名。脚本对新建的写时复制层开机，使用一次性 SSH 密钥，核对非 root 服务、令牌、文件写入、站点恢复与系统包模拟。需 QEMU、对应架构固件和 xorriso。此测试不会安装或启动真实业务环境。
