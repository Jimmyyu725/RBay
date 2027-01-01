# RBay OS · 安装与恢复

面向已安装 Debian 13 的 ARM64 或 x86-64 主机，也可供离线镜像构建器调用。需要 Bash、`/usr/bin/python3`、systemd、`useradd` 及随系统提供的基础工具。以下操作安装和切换 **RBay 采集端与内置控制台**，不改分区、不更新 Debian 内核、不重建用户数据。

## 安装与首启

将 `rbayctl`、`rbay-agent.service`、`rbay-init.service` 放在同一目录。使用与目标架构一致的 Linux 采集端和可信发布清单给出的**解压后二进制** SHA-256。压缩包的校验值与二进制不同；摘要核对不代替来源验证。

```sh
sudo ./rbayctl install ./rbay-agent "$EXPECTED_SHA256"
sudo /usr/local/sbin/rbayctl status
```

离线构建用 `sudo env RBAY_ROOT=/mnt/image-root ./rbayctl install ./rbay-agent "$EXPECTED_SHA256"`。指定已挂载的、可信的独立系统根目录的绝对物理路径。离线阶段只写入目标目录并设置开机启动，不执行目标程序、创建账号或生成令牌。此时 `status` 报告 `state=staged`，不是启动成功的证明。分发镜像前不要启动它。

首次启动时，`rbay-init.service` 创建无登录权限的专用系统用户 `rbay`、私有站点 `/var/lib/rbay/site`、可写数据池 `/var/lib/rbay/data` 和其中的 `Public` 目录。管理员令牌单独生成并保存在仅 root 可读的 `/etc/rbay/agent.env`。后续启动不覆盖已有令牌和配置。若这些名称已用于其他服务，请先处理冲突。默认关闭 Docker；不会主动发布任何 SMB 或 NFS 共享。

采集端使用非 root 身份，仅监听回环地址。通过可信 SSH 登录服务器，在自己的终端用 `sudo cat /etc/rbay/agent.env` 读取等号右侧的令牌。另开终端建立隧道：

```sh
ssh -N -o ExitOnForwardFailure=yes -L 127.0.0.1:8791:127.0.0.1:8791 user@nas.example.org
```

浏览器访问 `http://127.0.0.1:8791/console/`，输入令牌。不要将令牌放入网址。若需要其他挂载点，管理员应核对目录权限，修改站点下的 `pools.json`，并用 systemd 的 `ReadWritePaths=` 明确允许对应写入路径。数据卷需先于采集端挂载。参见 [systemd 执行环境](https://manpages.debian.org/trixie/systemd/systemd.exec.5.en.html)。

## 升级与回滚

在维护窗口操作。先备份实际数据并保存站点配置，避免操作中断正在进行的上传。

```sh
sudo /usr/local/sbin/rbayctl backup
sudo /usr/local/sbin/rbayctl upgrade ./rbay-agent-new "$NEW_SHA256"
sudo /usr/local/sbin/rbayctl status
# 需要时切回上一个版本
sudo /usr/local/sbin/rbayctl rollback
```

- 二进制按摘要保留在 `/opt/rbay/releases/`。校验目标文件后原子切换 `current`；在线检查服务进程、控制台页面和管理员会话。失败时回到原版本并重新检查。升级过程中断后，启动初始化服务会按待处理记录回到旧版本。正常切换后 `previous` 指向原版本；再次回滚会反向切换。
- 升级不替换用户数据、Debian 基础系统或安装工具。只有支持当前站点配置与会话接口的版本才能通过检查。离线切换只做文件检查。
- `backup` 返回 `backup=<ID>`。备份位于仅 root 可读的 `/etc/rbay/backups/`，**仅含 pools.json 和 access.json**，不含管理员令牌、数据文件、回收站、容量策略、宿主机配置或网络服务配置。另行妥善备份这些内容。
- 恢复同一站点的指定配置：`sudo /usr/local/sbin/rbayctl restore "$ID"`。先验证摘要，停止服务，保留当前配置并打印 `before_restore=<ID>`。恢复后若健康检查失败，会尝试还原。恢复旧成员权限可能让已撤销的成员再次获得权限；恢复后请重新核对。不要把配置当作数据迁移手段，存储池的路径或目录身份改变可能使原有授权失效。
- 出错时查看 `sudo journalctl -u rbay-init -u rbay-agent -b`。若提示升级中断，可先执行 `sudo /usr/local/sbin/rbayctl prepare`，再重启 `rbay-agent` 并检查状态。不要直接删除版本目录或在服务运行时手改授权文件。

## 验收边界

`python3 test-rbayctl.py` 在临时目录检查离线安装、摘要拒绝、架构不符、路径隔离、切换与回滚，不启动服务。在线验收另需在隔离 Debian 虚拟机中启动、核对令牌与数据在重启后保留，执行跨版本升级、故障回退和配置恢复。只有在线 `state=healthy` 才代表本次检查已通过。
