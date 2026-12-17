//! 在庫 DB を git リポジトリ（GitHub の非公開リポジトリなど）と同期する。
//!
//! - リポジトリには `parts.json` と `stock_log.json` を置く（差分が読めるように JSON）
//! - git はこの PC に入っている `git` コマンドを使い、認証も PC の設定（SSH 鍵・gh auth setup-git）に任せる
//! - 両方で変更があったら自動では上書きせず `Conflict` を返す。どちらを残すかは `resolve` で決める
//! - 「この PC を残す」は相手の履歴の上に新しいコミットを重ねる（force push はしない）

use inventory::Snapshot;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;

/// GUI から外部コマンド（git・adb）を起動する。Windows では黒いコンソール窓を出さない
pub fn background_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

pub const BRANCH: &str = "main";
const PARTS_FILE: &str = "parts.json";
const LOGS_FILE: &str = "stock_log.json";
const LOCATIONS_FILE: &str = "locations.json";
const README: &str = "# Tanaoroshi のデータ\n\n\
Tanaoroshi（電子パーツの在庫管理アプリ）が同期に使うリポジトリです。アプリが書き換えるので、手で編集しないでください。\n\n\
- `parts.json` … パーツ（ID はラベルの QR と対応）\n\
- `stock_log.json` … 在庫の増減の記録\n\
- `locations.json` … 保管場所の一覧（並び順）\n";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("git を実行できません（インストールされていますか）: {0}")]
    Spawn(std::io::Error),
    #[error("git {args} に失敗しました: {msg}")]
    Git { args: String, msg: String },
    #[error("ファイル: {0}")]
    Io(#[from] std::io::Error),
    #[error("リポジトリの JSON を読めません: {0}")]
    Json(#[from] serde_json::Error),
}
pub type Result<T> = std::result::Result<T, Error>;

/// 同期の結果
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Outcome {
    /// 変わりなし
    UpToDate,
    /// この PC の変更を送った
    Pushed,
    /// 相手の変更を受け取った。DB をこの内容に置き換えること
    Pulled { snapshot: Snapshot },
    /// 送れなかった（オフラインなど）。コミットは手元に残っていて、次の同期で送る
    PushFailed { message: String },
    /// 両方で変わっている。`resolve` でどちらを残すか決める
    Conflict { local_parts: usize, remote_parts: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Keep {
    /// この PC のデータを残して送る
    Local,
    /// リポジトリのデータを残して、この PC を置き換える
    Remote,
}

pub struct Repo {
    dir: PathBuf,
    url: String,
    /// コミットの名前（git の設定が無いときに使う）。例 "Tanaoroshi (desk-pc)"
    pub author: String,
}

impl Repo {
    /// `dir` は手元の作業用クローンの場所（アプリのデータフォルダの中など）
    pub fn new(dir: impl Into<PathBuf>, url: impl Into<String>) -> Repo {
        Repo { dir: dir.into(), url: url.into(), author: "Tanaoroshi".into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn git_in(&self, dir: &Path, args: &[&str]) -> Result<String> {
        let out = background_command("git")
            // Windows の Git は既定で改行を CRLF にする。PC ごとに改行が変わって差分にならないよう、変えさせない
            .args(["-c", "core.autocrlf=false", "-c", "core.safecrlf=false"])
            .args(args)
            .current_dir(dir)
            // GUI から呼ぶので、パスワードの入力待ちで止まらないようにする
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes")
            .env("LC_ALL", "C")
            .output()
            .map_err(Error::Spawn)?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
        } else {
            Err(Error::Git {
                args: args.join(" "),
                msg: String::from_utf8_lossy(&out.stderr).trim().to_string(),
            })
        }
    }

    fn git(&self, args: &[&str]) -> Result<String> {
        self.git_in(&self.dir, args)
    }

    /// 手元のクローンを用意する。作ったばかりなら true
    fn ensure_clone(&self) -> Result<bool> {
        if self.dir.join(".git").exists() {
            if self.git(&["remote", "get-url", "origin"]).ok().as_deref() != Some(self.url.as_str()) {
                self.git(&["remote", "set-url", "origin", &self.url])?;
            }
            return Ok(false);
        }
        let parent = self.dir.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)?;
        let name = self.dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or("repo".into());
        self.git_in(parent, &["clone", "--quiet", &self.url, &name])?;
        // 空のリポジトリでもブランチ名をそろえる
        self.git(&["symbolic-ref", "HEAD", &format!("refs/heads/{BRANCH}")])?;
        // 名前が設定されていない PC でもコミットできるように
        if self.git(&["config", "user.email"]).is_err() {
            self.git(&["config", "user.email", "tanaoroshi@localhost"])?;
        }
        if self.git(&["config", "user.name"]).is_err() {
            self.git(&["config", "user.name", &self.author])?;
        }
        Ok(true)
    }

    fn has_ref(&self, r: &str) -> bool {
        self.git(&["rev-parse", "--verify", "--quiet", r]).is_ok()
    }

    fn remote_ref() -> String {
        format!("origin/{BRANCH}")
    }

    /// 作業フォルダのファイルを読む（無ければ None）
    fn read_files(&self) -> Result<Option<Snapshot>> {
        let p = self.dir.join(PARTS_FILE);
        if !p.exists() {
            return Ok(None);
        }
        let parts = serde_json::from_str(&std::fs::read_to_string(p)?)?;
        let l = self.dir.join(LOGS_FILE);
        let logs = if l.exists() { serde_json::from_str(&std::fs::read_to_string(l)?)? } else { Vec::new() };
        let loc = self.dir.join(LOCATIONS_FILE);
        let locations = if loc.exists() { Some(serde_json::from_str(&std::fs::read_to_string(loc)?)?) } else { None };
        Ok(Some(Snapshot { parts, logs, locations }))
    }

    fn write_files(&self, s: &Snapshot) -> Result<()> {
        std::fs::write(self.dir.join(PARTS_FILE), serde_json::to_string_pretty(&s.parts)? + "\n")?;
        std::fs::write(self.dir.join(LOGS_FILE), serde_json::to_string_pretty(&s.logs)? + "\n")?;
        if let Some(l) = &s.locations {
            std::fs::write(self.dir.join(LOCATIONS_FILE), serde_json::to_string_pretty(l)? + "\n")?;
        }
        let readme = self.dir.join("README.md");
        if !readme.exists() {
            std::fs::write(readme, README)?;
        }
        Ok(())
    }

    /// ファイルに書いて、変わっていればコミットする。コミットしたら true
    fn commit_snapshot(&self, s: &Snapshot, message: &str) -> Result<bool> {
        self.write_files(s)?;
        self.git(&["add", "-A"])?;
        if self.git(&["status", "--porcelain"])?.is_empty() {
            return Ok(false);
        }
        self.git(&["commit", "--quiet", "-m", message])?;
        Ok(true)
    }

    fn push(&self) -> Outcome {
        match self.git(&["push", "--quiet", "-u", "origin", BRANCH]) {
            Ok(_) => Outcome::Pushed,
            Err(e) => Outcome::PushFailed { message: e.to_string() },
        }
    }

    /// 同期する。`local` はいまの DB の中身、`message` はコミットのメッセージ。
    pub fn sync(&self, local: &Snapshot, message: &str) -> Result<Outcome> {
        let fresh = self.ensure_clone()?;
        self.git(&["fetch", "--quiet", "origin"]).ok(); // オフラインでも手元だけは進める
        let remote = Self::remote_ref();
        let remote_exists = self.has_ref(&remote);

        if !remote_exists {
            // 相手は空：この PC のデータで始める
            if local.parts.is_empty() {
                return Ok(Outcome::UpToDate);
            }
            self.commit_snapshot(local, message)?;
            return Ok(self.push());
        }

        if fresh {
            // 初めてのクローン：作業フォルダ＝相手の最新
            let theirs = self.read_files()?.unwrap_or_default();
            if local.parts.is_empty() {
                return Ok(if theirs.parts.is_empty() { Outcome::UpToDate } else { Outcome::Pulled { snapshot: theirs } });
            }
            if theirs.parts.is_empty() || &theirs == local {
                self.commit_snapshot(local, message)?;
                return Ok(self.push());
            }
            return Ok(Outcome::Conflict { local_parts: local.parts.len(), remote_parts: theirs.parts.len() });
        }

        // いつもの同期：手元の HEAD が前回の同期の位置
        self.commit_snapshot(local, message)?;
        let has_head = self.has_ref("HEAD");
        let local_ahead = has_head
            && !self.git(&["rev-list", "--count", &format!("{remote}..HEAD")])?.trim().eq("0");
        let remote_ahead = !has_head || self.git(&["merge-base", "--is-ancestor", &remote, "HEAD"]).is_err();

        match (local_ahead, remote_ahead) {
            (false, false) => Ok(Outcome::UpToDate),
            (true, false) => Ok(self.push()),
            (false, true) => {
                if has_head {
                    self.git(&["merge", "--quiet", "--ff-only", &remote])?;
                } else {
                    self.git(&["reset", "--quiet", "--hard", &remote])?;
                }
                Ok(Outcome::Pulled { snapshot: self.read_files()?.unwrap_or_default() })
            }
            (true, true) => {
                let theirs = self.snapshot_at(&remote)?;
                Ok(Outcome::Conflict { local_parts: local.parts.len(), remote_parts: theirs.parts.len() })
            }
        }
    }

    /// あるコミットのファイルを読む
    fn snapshot_at(&self, rev: &str) -> Result<Snapshot> {
        let parts = self.git(&["show", &format!("{rev}:{PARTS_FILE}")]).unwrap_or_else(|_| "[]".into());
        let logs = self.git(&["show", &format!("{rev}:{LOGS_FILE}")]).unwrap_or_else(|_| "[]".into());
        let locations = match self.git(&["show", &format!("{rev}:{LOCATIONS_FILE}")]) {
            Ok(t) => Some(serde_json::from_str(&t)?),
            Err(_) => None,
        };
        Ok(Snapshot { parts: serde_json::from_str(&parts)?, logs: serde_json::from_str(&logs)?, locations })
    }

    /// 食い違いを片付ける。
    /// - `Keep::Local`：相手の最新の上に、この PC の中身を新しいコミットとして重ねて送る（相手の履歴は残る）
    /// - `Keep::Remote`：手元を相手の最新に合わせ、その中身を返す（呼び出し側で DB を置き換える前にバックアップすること）
    pub fn resolve(&self, keep: Keep, local: &Snapshot, message: &str) -> Result<Outcome> {
        self.ensure_clone()?;
        self.git(&["fetch", "--quiet", "origin"])?;
        let remote = Self::remote_ref();
        match keep {
            Keep::Local => {
                if self.has_ref(&remote) {
                    // 作業フォルダはそのまま、HEAD だけ相手の最新へ
                    if self.has_ref("HEAD") {
                        self.git(&["reset", "--quiet", "--soft", &remote])?;
                    } else {
                        self.git(&["reset", "--quiet", &remote])?;
                    }
                }
                self.commit_snapshot(local, message)?;
                Ok(self.push())
            }
            Keep::Remote => {
                self.git(&["reset", "--quiet", "--hard", &remote])?;
                Ok(Outcome::Pulled { snapshot: self.read_files()?.unwrap_or_default() })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inventory::{Db, PartInput};

    /// 一時フォルダに bare リポジトリ（GitHub の代わり）を作る
    struct Env {
        root: PathBuf,
        url: String,
    }

    impl Env {
        fn new(name: &str) -> Env {
            let root = std::env::temp_dir().join(format!("tana-sync-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            let bare = root.join("remote.git");
            let out = Command::new("git")
                .args(["init", "--quiet", "--bare", "-b", BRANCH])
                .arg(&bare)
                .output()
                .unwrap();
            assert!(out.status.success());
            Env { url: bare.to_string_lossy().to_string(), root }
        }
        fn pc(&self, name: &str) -> Repo {
            Repo::new(self.root.join(name), &self.url)
        }
    }

    impl Drop for Env {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn db_with(names: &[&str]) -> Db {
        let mut db = Db::open_in_memory().unwrap();
        for n in names {
            db.create(&PartInput { name: (*n).into(), qty: 10, ..Default::default() }).unwrap();
        }
        db
    }

    #[test]
    fn first_push_then_other_pc_pulls() {
        let env = Env::new("first");
        let a = env.pc("a");
        let db_a = db_with(&["抵抗", "NE555"]);
        assert_eq!(a.sync(&db_a.export_all().unwrap(), "a").unwrap(), Outcome::Pushed);
        // 変わらなければ何もしない
        assert_eq!(a.sync(&db_a.export_all().unwrap(), "a").unwrap(), Outcome::UpToDate);

        // 新しい PC（空）→ 取得だけ。空で上書きしない
        let b = env.pc("b");
        let mut db_b = Db::open_in_memory().unwrap();
        match b.sync(&db_b.export_all().unwrap(), "b").unwrap() {
            Outcome::Pulled { snapshot } => db_b.replace_all(&snapshot).unwrap(),
            o => panic!("{o:?}"),
        }
        assert_eq!(db_b.export_all().unwrap(), db_a.export_all().unwrap());
    }

    #[test]
    fn changes_flow_both_ways() {
        let env = Env::new("flow");
        let (a, b) = (env.pc("a"), env.pc("b"));
        let mut db_a = db_with(&["抵抗"]);
        a.sync(&db_a.export_all().unwrap(), "a").unwrap();
        let mut db_b = Db::open_in_memory().unwrap();
        if let Outcome::Pulled { snapshot } = b.sync(&db_b.export_all().unwrap(), "b").unwrap() {
            db_b.replace_all(&snapshot).unwrap();
        }
        // B で使って送る → A が受け取る
        db_b.adjust(1, -3, "", "phone").unwrap();
        assert_eq!(b.sync(&db_b.export_all().unwrap(), "b").unwrap(), Outcome::Pushed);
        match a.sync(&db_a.export_all().unwrap(), "a").unwrap() {
            Outcome::Pulled { snapshot } => db_a.replace_all(&snapshot).unwrap(),
            o => panic!("{o:?}"),
        }
        assert_eq!(db_a.get(1).unwrap().qty, 7);
    }

    #[test]
    fn locations_sync_and_old_data_without_them() {
        let env = Env::new("loc");
        let (a, b) = (env.pc("a"), env.pc("b"));
        let db_a = db_with(&["抵抗"]);
        db_a.location_add("箱A").unwrap();
        db_a.location_add("箱B").unwrap();
        a.sync(&db_a.export_all().unwrap(), "a").unwrap();
        assert!(a.dir().join("locations.json").exists());
        let mut db_b = Db::open_in_memory().unwrap();
        match b.sync(&db_b.export_all().unwrap(), "b").unwrap() {
            Outcome::Pulled { snapshot } => db_b.replace_all(&snapshot).unwrap(),
            o => panic!("{o:?}"),
        }
        let names: Vec<_> = db_b.locations().unwrap().into_iter().map(|l| l.name).collect();
        assert_eq!(names, vec!["箱A", "箱B"]);

        // locations.json の無い古いデータ → パーツの場所から一覧を作る
        let mut db_c = Db::open_in_memory().unwrap();
        let mut old = db_a.export_all().unwrap();
        old.locations = None;
        old.parts[0].location = "棚1".into();
        db_c.replace_all(&old).unwrap();
        assert_eq!(db_c.locations().unwrap()[0].name, "棚1");
    }

    #[test]
    fn both_changed_is_conflict_and_resolve_keeps_history() {
        let env = Env::new("conflict");
        let (a, b) = (env.pc("a"), env.pc("b"));
        let mut db_a = db_with(&["抵抗"]);
        a.sync(&db_a.export_all().unwrap(), "a").unwrap();
        let mut db_b = Db::open_in_memory().unwrap();
        if let Outcome::Pulled { snapshot } = b.sync(&db_b.export_all().unwrap(), "b").unwrap() {
            db_b.replace_all(&snapshot).unwrap();
        }
        db_a.adjust(1, -1, "", "pc").unwrap();
        db_b.adjust(1, -2, "", "pc").unwrap();
        assert_eq!(a.sync(&db_a.export_all().unwrap(), "a").unwrap(), Outcome::Pushed);
        let o = b.sync(&db_b.export_all().unwrap(), "b").unwrap();
        assert!(matches!(o, Outcome::Conflict { .. }), "{o:?}");

        // B を残す → 相手の履歴の上に重ねて送れる（force しない）
        assert_eq!(b.resolve(Keep::Local, &db_b.export_all().unwrap(), "b wins").unwrap(), Outcome::Pushed);
        let log = b.git(&["log", "--format=%s", "origin/main"]).unwrap();
        assert!(log.contains("b wins") && log.lines().any(|l| l == "a"), "{log}");

        // A は受け取るだけ（A は変更なし）
        match a.sync(&db_a.export_all().unwrap(), "a").unwrap() {
            Outcome::Pulled { snapshot } => db_a.replace_all(&snapshot).unwrap(),
            o => panic!("{o:?}"),
        }
        assert_eq!(db_a.get(1).unwrap().qty, 8);
    }

    #[test]
    fn resolve_remote_returns_their_data() {
        let env = Env::new("remote");
        let (a, b) = (env.pc("a"), env.pc("b"));
        let db_a = db_with(&["抵抗", "コンデンサ"]);
        a.sync(&db_a.export_all().unwrap(), "a").unwrap();
        // B は別のデータを持ったまま初めて同期 → 食い違い
        let db_b = db_with(&["別のもの"]);
        let o = b.sync(&db_b.export_all().unwrap(), "b").unwrap();
        assert_eq!(o, Outcome::Conflict { local_parts: 1, remote_parts: 2 });
        match b.resolve(Keep::Remote, &db_b.export_all().unwrap(), "b").unwrap() {
            Outcome::Pulled { snapshot } => assert_eq!(snapshot, db_a.export_all().unwrap()),
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn offline_push_is_reported_and_retried() {
        let env = Env::new("offline");
        let a = env.pc("a");
        let mut db = db_with(&["抵抗"]);
        a.sync(&db.export_all().unwrap(), "a").unwrap();
        // 送り先を壊す（オフラインの代わり）
        let real = env.url.clone();
        a.git(&["remote", "set-url", "origin", "/nonexistent/repo.git"]).unwrap();
        let a_off = Repo::new(a.dir(), "/nonexistent/repo.git");
        db.adjust(1, -1, "", "pc").unwrap();
        assert!(matches!(a_off.sync(&db.export_all().unwrap(), "a").unwrap(), Outcome::PushFailed { .. }));
        // 戻ったら、手元のコミットが送られる
        let a_on = Repo::new(a.dir(), real);
        assert_eq!(a_on.sync(&db.export_all().unwrap(), "a").unwrap(), Outcome::Pushed);
    }
}
