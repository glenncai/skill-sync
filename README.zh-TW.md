<p align="center">
  <img src="docs/images/skill-sync-icon.png" width="112" alt="Skill Sync 圖示">
</p>

<h1 align="center">Skill Sync</h1>

<p align="center"><a href="README.md">English</a> · <a href="README.zh-TW.md">繁體中文</a></p>

集中管理全局及項目級別的 **Instructions、Skills 與 Commands**，並同步到 OpenCode、Qoder、Claude Code、Codex 及 GitHub Copilot 的原生目錄。

只需維護一份中央配置。Skill Sync 建立連結或產生受管理的檔案，並透過 Git 在電腦間交換來源配置。

## 開始使用

需要 Git。支援 macOS Apple Silicon、Windows x64 與 Ubuntu 24.04 LTS x86_64。

可使用 GitHub、GitLab 或自架 Git server；請先透過系統 Git 設定認證。

Repository 可包含以下一種或多種內容：

| 內容              | 路徑範例                              |
| ----------------- | ------------------------------------- |
| 全局 Instructions | `AGENTS.md`                           |
| 技能              | `skills/review-pull-request/SKILL.md` |
| 共用命令          | `commands/shared/review-diff.md`      |
| 項目配置          | `projects/backend/AGENTS.md`          |
| OpenCode 命令     | `commands/opencode/review-diff.md`    |
| Qoder 命令        | `commands/qoder/git/review.md`        |

1. 選擇 **Clone a repository** 或 **Use existing repository**。若尚未建立 Library，按 **I don't have a repository yet** 查看建立指南；既有 checkout 須設定 `origin` remote。
2. 在 **Agent configuration** 選擇 **Global**，或按 **Add project** 綁定 Git 項目。選取 Agent，按 **Preview sync** 並套用。
3. 編輯中央配置，重新預覽並套用本機同步，使用 Git 提交後按 **Push commits**。
4. 在另一台電腦 clone 同一個 repository 並設定同步範圍，之後用 **Pull** 取得並套用更新。

Agent 可直接載入已部署的配置，無須 Skill Sync 常駐，部分工具需要重新啟動或重新載入。**Pull** 會自動同步已設定的範圍；沒有背景檔案監聽服務。

遷移流程、原生路徑、命令相容性及衝突處理請見[統一配置指南](docs/unified-configuration.md)。透過 **Skills & commands** 操作既有目錄開關，**Settings** 管理 Git 及自訂技能目錄，請參閱[使用指南](docs/usage.md)。

## 開發

安裝 Node.js 24 LTS、Rust stable、Git 與[對應平台的必要套件](docs/development.md)。

```bash
git clone https://github.com/glenncai/skill-sync.git
cd skill-sync
npm ci
npm run tauri dev
```

完成[檢查環境設定](docs/development.md)後，執行 `npm run check` 檢查程式碼、CSS、未使用程式碼、UI 單元測試與 Rust。

使用 `npm run tauri build` 建置安裝檔，詳見[各平台打包步驟](docs/building.md)。

## 文件

- [統一配置與遷移](docs/unified-configuration.md)
- [使用方式與相容性](docs/usage.md)
- [開發環境與檢查](docs/development.md)
- [本機打包](docs/building.md)
- [OpenCode 命令驗證](docs/opencode-commands.md)
- [Qoder 相容性與驗證](docs/qoder.md)
- [發布流程](docs/releasing.md)
