<p align="center">
  <img src="../assets/mark.svg" width="104" alt="RBay">
</p>

# RBay

[English](README.en.md) · [简体中文](../README.md) · **繁體中文** · [日本語](README.ja.md) · [한국어](README.ko.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md)

RBay 是一款以 Rust 語言編寫的 NAS 監控與管理工具。原生 macOS 用戶端採用 GPUI，可即時查看 CPU 與記憶體使用率、磁碟讀寫、網路流量及 Docker 容器狀態。採集端支援 Linux 與 macOS，預設為唯讀。無須雲端帳號，開啟 App 即可體驗離線示範。

## 三種啟動方式

### 1. 建置與離線示範

若已有 Mac 應用程式封裝，直接按兩下 **RBay.app** 即可。若從原始碼建置，請在已安裝 Xcode 與 Rust stable 的 Mac 上執行：

```sh
./scripts/build.sh
open dist/RBay.app
```

啟動後預設顯示虛擬主機 **Atlas**。所有指標皆於本機模擬產生，示範模式不會連線遠端主機，也不會掛載目錄；重新開啟應用程式時仍會從示範開始。本機建置對應目前 Mac 架構並採用臨時簽署，未經 Apple 公證。

### 2. 在 Mac 上檢視本機真實資料

於原始碼根目錄執行：

```sh
./scripts/try-local.sh
```

此指令稿會在缺少執行檔時自動建置用戶端與採集端、產生一次性權杖、啟動本機暫時採集端並自動連線。關閉視窗後暫時採集端即自動結束，不會安裝系統服務。若連接埠衝突，可改執行 `RBAY_PORT=18791 ./scripts/try-local.sh`。

### 3. 連線至自己的 Linux NAS

1. 確認主機可執行 Linux 獨立執行檔且具備 SSH 存取條件。一般 SMB 共用位址或廠商管理網頁無法直接提供監控指標。請在主機上使用對應架構的 `rbay-agent`，或於原始碼根目錄編譯：
   ```sh
   cargo build --release --locked --manifest-path agent/Cargo.toml
   ```
2. 準備一組隨機存取權杖（24 至 1024 個非空白 ASCII 字元，例如以密碼管理器產生 48 碼英數混合字元），於 Bash 中不回顯輸入並啟動採集端：
   ```bash
   read -rsp 'RBay token: ' RBAY_TOKEN; echo
   export RBAY_TOKEN
   ./agent/target/release/rbay-agent
   ```
   若使用預先編譯的 Linux 壓縮檔，解壓縮後將最後一行改為 `./rbay-agent`。採集端預設只監聽主機的 `127.0.0.1`，連接埠為 `8791`。
3. 在 Mac 開啟新終端機，替換 SSH 使用者名稱與主機位址，並保持通道開啟：
   ```sh
   ssh -N -o ExitOnForwardFailure=yes -L 127.0.0.1:8791:127.0.0.1:8791 user@nas.example.org
   ```
4. 開啟 RBay，點選 **連線裝置 → 新增裝置**，保留 `RBay Agent` 模式與 `http://127.0.0.1:8791`，填入權杖後點選 **驗證並連線**。若需連線第二台主機，請改用不同的本機連接埠；也可改填自行設定的 HTTPS 反向代理網址。

## 頁面功能與快捷鍵

| 快捷鍵 | 頁面 | 說明 |
| --- | --- | --- |
| ⌘1 | 系統概覽 | CPU、記憶體、溫度與磁碟 I/O；點選卡片可檢視各核心負載與 5 分、15 分、1 小時歷史 |
| ⌘2 | 儲存空間 | 系統卷宗與掛載卷宗已用空間；相容門戶模式可額外回報儲存池與資料集 |
| ⌘3 | 網路流量 | 即時速率與每小時、每日、每月收發總量（採集端依 UTC 統計，不區分內外網） |
| ⌘4 | Docker 容器 | 依執行狀態篩選，展開檢視並複製映像檔名稱 |
| ⌘5 | 共用檔案 | 點選自行新增的 SMB 路徑交由 Finder 開啟，不接管帳號或檔案操作 |
| ⌘6 | 服務中心 | 以瀏覽器開啟自訂 HTTPS 連結與裝置同源 HTTPS 服務目錄連結 |
| ⌘7 | 裝置與連線 | 新增、切換、編輯、移除或重新連線主機，隨時可返回示範模式 |

其他快捷鍵：`⌘R` 手動重新整理、`⇧⌘P` 暫停或繼續自動重新整理、`⌘W` 關閉／結束。

感測器缺失時會顯示「—」。歷史與流量資料僅存於採集端記憶體中，重新啟動採集端後會重新累計。即時速率約每 2 秒更新一次，儲存容量可能延遲約 1 分鐘。不同卷宗可能共用同一顆實體磁碟，請勿直接將顯示數值相加。

### Docker 監控

採集端預設不讀取 Docker。若要在主機上啟用容器資訊，啟動時須明確設定環境變數 `RBAY_DOCKER=1`，採集端不會代為提升權限。

**Web 控制台、檔案與儲存空間**：啟動代理程式時設定 `RBAY_WEB=1`，透過本機或 SSH 通道開啟 `http://127.0.0.1:8791/console/`，輸入相同的權杖。預設不開放檔案。將 `RBAY_FILES_ROOT` 設為既有專用目錄的絕對路徑後，即可唯讀瀏覽與下載。僅在所有管理員權杖持有人都可上傳、新增資料夾、重新命名、移至垃圾桶、還原及調整容量警示與保留空間時，才設定 `RBAY_FILES_WRITE=1`。Docker 權限另行設定。

**選用的容器管理功能**：先確認 `DOCKER_HOST` 與目前的 Docker 環境，再於主機啟動採集端時同時設定 `RBAY_DOCKER=1` 和 `RBAY_MANAGE=containers`。啟用後，持有管理員權杖的人可啟動、停止或重新啟動清單中所有可管理的容器。展開容器即可操作，停止和重新啟動前須再次確認。為避免 Docker 自動刪除容器，採集端拒絕停止或重新啟動帶有 `--rm` 的容器。移除 `RBAY_MANAGE` 並重新啟動採集端即可恢復唯讀。示範和門戶模式一律為唯讀。

## 多個儲存池與 RBay OS

啟用 `RBAY_WEB=1` 後，改用 `RBAY_SITE` 取代 `RBAY_FILES_ROOT`，指定含有 `pools.json` 的私有目錄。每個儲存池對應一個現有目錄或掛載點。管理員可從 Mac 的「共用檔案」頁開啟「成員管理」與「網路共用」。成員使用個人權杖登入 Web 控制台，只能依各儲存池的權限存取檔案。SMB/NFS 規則僅產生設定草稿，確認後須在伺服器上手動套用。

在 Mac 上執行 `RBay Console.command`，可試用可讀寫的 `Team` 與唯讀的 `Archive`。RBay OS 以 Debian 13 為基礎。ARM64 與 amd64 的可開機虛擬磁碟映像製作方式見 `os/IMAGE.md`；安裝、升級、回滾與復原見 `os/INSTALL.md`。

實機安裝請使用 AMD64（BIOS/UEFI）或 ARM64（UEFI）安裝 ISO。請先備份所有資料，再手動確認目標磁碟。 [ISO · 简体中文](../os/iso/README.md)

## 介面語言

可隨時於側邊欄語言選項或選單列 **Language** 切換介面語言，支援 **跟隨系統** 與 13 種地區語言選項，設定會儲存在本機 Mac 上。若只想在單次啟動時指定語言，可加上命令列參數（例如 `--lang ja`）。

## 驗證、隱私與資料說明

- **僅儲存在本機：** Mac 端僅將裝置名稱、端點位址、連線模式、SMB 共用路徑與服務快速連結儲存在 `~/Library/Application Support/RBay/servers.json`。請勿在這些欄位填入任何機密資訊。移除裝置只會影響本機 Mac 設定。
- **工作階段限定權杖：** 存取權杖僅存於目前執行中的處理程序記憶體，不會寫入磁碟；重新啟動 RBay 後需重新輸入。
- **傳輸安全：** 除本機迴環 IP 外，端點一律要求使用 HTTPS，且用戶端不跟隨 HTTP 重新導向。SMB 路徑格式如 `smb://nas.local/Shared`，服務連結如 `https://photos.example.org`，多個項目以逗號分隔，且皆須省略帳號密碼、查詢參數與片段。
- **相容門戶模式：** 僅適用於已實作相同唯讀 JSON 協定的 HTTPS 服務，並由你的網路或反向代理控管存取，此模式不傳送權杖，且會分別顯示網際網路與區域網路流量並採用門戶時間標籤。端點與資料格式請見 [採集端說明](../agent/README.md) 與 [資料模型](../src/model.rs)。
- **疑難排解：** 若發生連線逾時，請檢查 SSH 通道或反向代理；若提示「取樣已過期」，請確認採集端狀態與兩台主機的系統時鐘。若畫面仍停留在離線示範，請先新增或選取裝置，勿將模擬數值當作真實診斷。

## 開發與驗證命令

Mac 用戶端與採集端各自鎖定相依套件。Linux 主機只需在 `agent/` 目錄下編譯與測試，不需任何圖形介面函式庫。在 Mac 上可於根目錄執行：

```sh
./scripts/check.sh
./scripts/build.sh
./scripts/build-agent.sh
dist/RBay.app/Contents/MacOS/RBay --probe
./scripts/try-local.sh --probe
```

第一個 `--probe` 會檢查離線示範模式；第二個會啟動真實本機採集端進行測試。若要測試現有採集端，請先在環境變數設定 `RBAY_TOKEN`，再傳入 `--probe --url http://127.0.0.1:8791`。探測失敗退出碼為 `1`，參數錯誤為 `2`。

### 本機打包

於乾淨的 Git 檢出目錄使用 Python 3.11+ 執行 `python3 scripts/package.py`。指令稿會從目前提交匯出不含 Git 歷史的原始碼壓縮檔；若已建置應用程式與本機採集端，會一併產生 Mac 壓縮檔；若已有 `dist/rbay-agent-linux-{x86_64,aarch64}` 交叉編譯檔案，也會打包 Linux 版本。打包前請先以同一提交重新建置所有程式，避免混用舊產物。指令稿不會上傳任何內容。

本專案原始碼採用 [MIT 授權條款](../LICENSE)，第三方套件沿用各自授權條款。
