# RBay OS：构建和启动第一台虚拟机

成品是基于 Debian 13 的独立 QCOW2 系统盘，不是裸机安装 ISO。内核、引导器及 cloud-init 来自 Debian；RBay 以 systemd 服务运行。系统盘不包含固定的管理令牌或用户密钥。另建一张小型 NoCloud 登录盘，首次开机时一起挂载。

同目录需要保留 `debian-update.sh`、`rbayctl` 和两份 systemd 单元。构建器在隔离 Linux 主机中运行，根分区的临时挂载点使用不含用户目录的随机路径。

## 已有成品系统盘

准备 Python 3、OpenSSH、xorriso、QEMU 及与目标架构相符的固件。下面以 **ARM64**、Debian 13 上的 QEMU 为例；请先核对下载包的校验和。每个实例都从未开机的原盘创建自己的工作副本，避免复制已生成的登录身份。

```bash
sudo apt-get install qemu-utils qemu-system-arm qemu-efi-aarch64 openssh-client xorriso python3
./make-seed.sh rbadmin ~/.ssh/id_ed25519.pub rbadmin.iso
vm=$(mktemp -d ./rbay-instance.XXXXXXXX) || exit 1
cp --sparse=always RBay-OS-1.0.0-arm64.qcow2 "$vm/instance.qcow2" || exit 1
qemu-img resize "$vm/instance.qcow2" 8G || exit 1
qemu-system-aarch64 -machine virt -cpu max -m 2048 -smp 2 -nographic \
  -bios /usr/share/qemu-efi-aarch64/QEMU_EFI.fd \
  -drive "if=none,id=os,file=$vm/instance.qcow2,format=qcow2" \
  -device virtio-blk-pci,drive=os,bootindex=1 \
  -drive if=none,id=seed,file=rbadmin.iso,format=raw,readonly=on \
  -device virtio-blk-pci,drive=seed \
  -netdev user,id=lan,hostfwd=tcp:127.0.0.1:2222-:22 \
  -device virtio-net-pci,netdev=lan -device virtio-rng-pci
```

- 先确认 `instance.qcow2` 是本次的新文件，已有系统盘请勿重复调整容量。AMD64 选用对应镜像、x86-64 虚拟机及其固件，不使用上面的 ARM 固件。
- 登录盘只接受一行标准 OpenSSH Ed25519 **公钥**，自动丢弃注释。请使用自己的新用户名，不使用 Linux 内置账号。登录用户有免密码 sudo 权限；密钥的私钥留在自己的电脑上。登录盘是授权配置，不随系统盘分发。
- 按 [cloud-init NoCloud 规范](https://docs.cloud-init.io/en/latest/reference/datasources/nocloud.html)，登录盘卷标为 `CIDATA`。每次生成新的实例 ID，请勿将别人的登录盘挂到自己的机器上。首次引导后，等 cloud-init 完成即可关机并移除登录盘。

在另一终端连接，首次连接请通过虚拟机控制台核对 SSH 主机指纹：

```bash
ssh -i ~/.ssh/id_ed25519 -p 2222 -L 127.0.0.1:8791:127.0.0.1:8791 rbadmin@127.0.0.1
cloud-init status --wait
sudo /usr/local/sbin/rbayctl status
```

在这条受信任的 SSH 会话中，以管理员权限读取 `/etc/rbay/agent.env` 里的 `RBAY_TOKEN`，只将等号后的值填入本机浏览器的 `http://127.0.0.1:8791/console/`。保持隧道开启，不把令牌写进网址、登录盘或公开日志。应用升级、回滚和备份见 [安装与恢复](INSTALL.md)。

如果无法登录，先核对密钥是否匹配、首次开机有没有挂载登录盘、端口是否冲突。实例已完成首次配置时，换一张 ISO 不等于重置凭证。试验重做应从原始镜像创建新的实例文件，保留旧盘及数据。

## 从可信基线构建

仅在专用、可丢弃的 Debian 13 构建虚拟机中执行。不要在生产 NAS 上操作。预留约 8 GiB 可用空间。准备好同目录的 `build-image.sh`、`rbayctl`、`rbay-init.service`、`rbay-agent.service`，前两个文件须可执行。

1. 从 [Debian 官方 cloud 镜像目录](https://cloud.debian.org/images/cloud/trixie/latest/) 取得 `debian-13-genericcloud-arm64.qcow2` 或 `debian-13-genericcloud-amd64.qcow2`。此处的 `latest` 会变动，保留下载日期、来源和精确 SHA-512。可用 [Debian 另一官方入口](https://cdimage.debian.org/images/cloud/trixie/latest/SHA512SUMS) 复核。若镜像源提供签名，应同时验证其来源；摘要比对本身不等于签名验证。
2. 准备同架构的静态 Linux 采集端及其可信 SHA-256。ARM64 对应 `rbay-agent-linux-aarch64`，AMD64 对应 `rbay-agent-linux-x86_64`。脚本验证的是**解包后可执行文件**，不是发行压缩包。
3. 在构建虚拟机中执行，按提示输入先前记录的两个摘要。以下命令不会覆盖已有输出：

```bash
sudo apt-get install qemu-utils util-linux mount e2fsprogs python3 coreutils
base=debian-13-genericcloud-arm64.qcow2
agent=rbay-agent-linux-aarch64
read -rp 'Agent SHA-256: ' agent_hash
read -rp 'Debian SHA-512: ' base_hash
./build-image.sh --check "$base" "$agent" "$agent_hash" "$base_hash"
sudo ./build-image.sh "$base" "$agent" RBay-OS-1.0.0-arm64.qcow2 "$agent_hash" "$base_hash"
```

`--check` 只验证两个文件的摘要、镜像头和 ELF 头，不挂载也不验证能否开机。完整构建还会：

- 在输出目录创建独立的普通文件，使用 [qemu-img](https://manpages.debian.org/trixie/qemu-utils/qemu-img.1.en.html) 转为临时 raw；不接收块设备、外置数据文件、依赖其他基线的增量镜像或加密镜像。
- 仅把新建的 raw 副本绑定到空闲 loop，查找唯一 ext4 根分区，使用 `nosuid,nodev,noexec` 挂载。核对 Debian 版本、目标架构和首次启动状态，不通过 chroot 执行目标程序。
- 离线安装 RBay，禁用 SSH 密码、键盘交互及 root 远程登录。不会写入固定令牌。构建记录在来宾的 `/etc/rbay-image`，保留 Debian 的 `/etc/os-release`。
- 卸载并解绑后再转为独立的压缩 QCOW2；执行结构检查及与 raw 副本的逻辑内容比对。全部通过后才生成最终文件并打印 SHA-256。若卸载失败，脚本保留临时目录并报错，此时应停止使用该构建环境，检查挂载状态或销毁该临时虚拟机。

## 无特权检查

```bash
python3 test-image.py
```

测试校验参数、静态镜像头、未知架构、摘要不符、外部引用、公钥格式及输出保护。装有 xorriso 时额外生成并重新读取真实的登录盘。测试不挂载磁盘，不等同于完整镜像引导验收。
