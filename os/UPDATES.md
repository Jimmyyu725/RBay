# RBay OS：Debian 13 系统维护

`debian-update.sh` 管理 **Debian 基础软件包**，不替换 RBay 采集端。应用升级和上一个版本的切换见 [安装与恢复](INSTALL.md)。脚本只接受已安装的 RBay OS Debian 13（trixie），并检查镜像标记、归档密钥环、`rbayctl`、服务健康及当前 RBay 二进制身份。

系统镜像中已安装此工具，可直接用 `sudo /usr/local/sbin/rbay-debian-update --dry-run`。下文使用工具包内的同版脚本演示。

## 先看计划

在目标虚拟机中使用管理员终端运行：

```sh
sudo ./debian-update.sh --dry-run
```

省略参数也只做模拟。脚本使用已有索引，不刷新、不安装、不移除包。缓存为空或过期时，空计划**不等于系统没有待修复问题**。只选 Debian 官方 `trixie`、`trixie-updates`、`trixie-security` 的 `main`，要求归档签名验证，不使用滚动的 `stable`、第三方源或测试源。不改写系统的源列表，不做 `dist-upgrade`、发行版跃迁、强制降级或自动重启。需要引入新依赖或更换内核包的更新可能保留待处理。

## 刷新与应用（可选）

1. 在维护窗口停止写入，**关机后**从宿主机备份整机系统盘、关联数据盘、虚拟机配置和必要的引导介质。对差分盘保留完整依赖链或导出独立副本。妥善保管含密钥的备份，重新读取副本并核对 SHA-256，最好先在隔离网络做一次恢复演练。
2. 启动原虚拟机。把已在宿主机核对的系统盘备份 SHA-256（64 个十六进制字符）赋给 `BACKUP_SHA256`。传入这个值只表示**操作者声明自己完成了外部核验**。工具只检查参数格式，不读取、不挂载、也无法核验外部备份，不能证明它可恢复。不要把备份上传到待升级的虚拟机。
3. 先刷新索引并核对新的模拟清单。确认没有未预期的软件包、服务中断或依赖变化后，使用交互式终端明确启用应用步骤。

```sh
sudo ./debian-update.sh --refresh --confirm-offline-backup "$BACKUP_SHA256"
sudo ./debian-update.sh --apply --confirm-offline-backup "$BACKUP_SHA256"
```

两个写操作都先运行 `rbayctl backup`，保存本次站点配置快照并打印备份 ID，再联网更新索引；刷新失败会停止。`--refresh` 只刷新索引和模拟。`--apply` 会重新刷新、模拟，若出现移除计划会退出；实际执行 `apt-get --no-remove upgrade` 时不代替你自动确认。站点快照只含存储池和授权配置，**不能回滚 Debian 或替代数据备份**。软件包维护脚本可能重启个别服务。

## 结果与恢复

即使更新失败，脚本也会尝试复核 RBay 的健康和二进制身份。命令退出码非零或没有 `final_health=healthy` 时，先检查 `sudo /usr/local/sbin/rbayctl status`、`sudo journalctl -u rbay-agent -b` 与 `/var/log/apt/term.log`。请勿因为 RBay 服务仍运行就忽略软件包错误。

- `reboot=required`：系统已置重启标志，按维护计划安排重启；脚本不会重启整机。
- `reboot=not-signaled`：未检测到 `/run/reboot-required`，并不保证无需重启。结合内核、基础库和服务更新提示判断。重启后再次检查服务、挂载点、共享及文件读写。
- 若需恢复整机，先关闭故障实例并保留故障盘。**从已核验的关机备份恢复到新盘**，核对所有数据盘和引导链，在隔离环境启动，确认 SSH、RBay、权限及数据一致后再切换。不要覆盖原盘，不要让新旧实例同时写入同一数据卷。此工具不自动降级系统包，`rbayctl rollback` 也只切换采集端版本。
