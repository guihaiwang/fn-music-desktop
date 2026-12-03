//! 音频播放缓存（Rust 侧，暂不提供 UI）。
//!
//! 目的：同一首曲子重复播放时不再走网络 —— 命中即以本地文件为音源，秒开且省带宽。
//!
//! 规则：
//! - 目录：应用缓存目录下 `audio/`（`app_cache_dir()`，系统清理工具可回收）
//! - 上限：默认 1 GiB，可按最近最少使用（文件 mtime）淘汰；上限持久化在 `config.json`
//! - 未命中：保持「边下边播」，同时把下载字节顺带写入临时文件，读到文件尾后原子
//!   `rename` 提交（避免半截文件被当成完整缓存）
//! - 命中：直接以本地文件为音源（不再起取流线程）
//!
//! 只在「从 0 开始顺序下载、中途未 seek」的情况下写缓存：seek 会触发 Range 重取，
//! 造成缓存文件缺段，此时放弃本次写入（删掉临时文件），下次从头再播时重建。
//!
//! 缓存 key 含 `guid + 扩展名 + 是否服务端转码` —— 转码流与原始流是两份不同字节。

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use tauri::{AppHandle, Manager};

/// 默认缓存上限：1 GiB
pub const DEFAULT_LIMIT_BYTES: u64 = 1024 * 1024 * 1024;
/// 缓存数据子目录名
const DIR_NAME: &str = "audio";
/// 上限配置文件
const CONFIG_NAME: &str = "config.json";
/// 已完成缓存的扩展名
const ENTRY_EXT: &str = "audio";
/// 未完成（写入中）的临时扩展名
const TMP_EXT: &str = "part";

/// 缓存统计（供 `cache_stats` 返回）
#[derive(serde::Serialize)]
pub struct CacheStats {
    /// 已占用字节
    pub bytes: u64,
    /// 文件数
    pub files: u64,
    /// 当前上限（字节）
    pub limit_bytes: u64,
    /// 缓存目录
    pub dir: String,
}

/// 缓存 key：guid + 扩展名 + 是否服务端转码 + 格式版本
/// v2：早期版本曾把「seek 后从中间分片开始」的残缺流写入缓存，版本号隔离旧文件
/// v3：HLS 重组流新增帧级校验 + STREAMINFO 回填真实 total_samples；
///     旧文件 total_samples=0（seek 校验失效）且可能含坏帧，一并作废
pub fn cache_key(guid: &str, format: &str, transcoded: bool) -> String {
    format!(
        "{}-{}-{}-v3",
        sanitize(guid),
        sanitize(&format.to_lowercase()),
        if transcoded { "t" } else { "o" }
    )
}

/// 文件名安全化（去掉路径分隔符等非法字符）
fn sanitize(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// 取（并确保存在）缓存目录
pub fn dir_of(app: &AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_cache_dir().ok()?.join(DIR_NAME);
    fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// 命中查询：文件存在则刷新其 mtime（LRU 的"最近使用"）并返回路径
pub fn lookup(dir: &Path, key: &str) -> Option<PathBuf> {
    // 不缓存模式（limit=0）：既不读也不写
    if limit_of(dir) == 0 {
        return None;
    }
    let path = dir.join(format!("{key}.{ENTRY_EXT}"));
    if !path.is_file() {
        return None;
    }
    // 刷新访问时间：打开只写句柄不会改内容，仅用于更新 mtime
    if let Ok(file) = OpenOptions::new().write(true).open(&path) {
        let _ = file.set_modified(SystemTime::now());
    }
    Some(path)
}

/// 读取上限配置（缺失或损坏时回落到默认值；0 表示「不缓存」，为合法值）
pub fn limit_of(dir: &Path) -> u64 {
    let Ok(raw) = fs::read_to_string(dir.join(CONFIG_NAME)) else {
        return DEFAULT_LIMIT_BYTES;
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return DEFAULT_LIMIT_BYTES;
    };
    json.get("limitBytes")
        .and_then(|v| v.as_u64())
        .filter(|v| *v == 0 || *v >= 64 * 1024 * 1024)
        .unwrap_or(DEFAULT_LIMIT_BYTES)
}

/// 写入上限配置
pub fn set_limit(dir: &Path, bytes: u64) -> Result<(), String> {
    let json = serde_json::json!({ "limitBytes": bytes });
    fs::write(
        dir.join(CONFIG_NAME),
        serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("写入缓存配置失败: {e}"))
}

/// 收集缓存文件（路径, 大小, mtime），忽略临时文件
fn entries(dir: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in read.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some(ENTRY_EXT) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        out.push((path, meta.len(), mtime));
    }
    out
}

/// LRU 淘汰：把总占用压到上限以内（最旧的先删）
pub fn evict(dir: &Path) {
    let limit = limit_of(dir);
    let mut files = entries(dir);
    let mut total: u64 = files.iter().map(|(_, size, _)| *size).sum();
    if total <= limit {
        return;
    }
    files.sort_by_key(|(_, _, mtime)| *mtime);
    for (path, size, _) in files {
        if total <= limit {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}

/// 统计
pub fn stats(app: &AppHandle) -> Result<CacheStats, String> {
    let dir = dir_of(app).ok_or_else(|| "无法获取缓存目录".to_string())?;
    let files = entries(&dir);
    Ok(CacheStats {
        bytes: files.iter().map(|(_, size, _)| *size).sum(),
        files: files.len() as u64,
        limit_bytes: limit_of(&dir),
        dir: dir.to_string_lossy().to_string(),
    })
}

/// 清空缓存（连同临时文件）
pub fn clear(app: &AppHandle) -> Result<(), String> {
    let dir = dir_of(app).ok_or_else(|| "无法获取缓存目录".to_string())?;
    let Ok(read) = fs::read_dir(&dir) else {
        return Ok(());
    };
    for entry in read.flatten() {
        let path = entry.path();
        match path.extension().and_then(|e| e.to_str()) {
            Some(ENTRY_EXT) | Some(TMP_EXT) => {
                let _ = fs::remove_file(&path);
            }
            _ => {}
        }
    }
    Ok(())
}

/* ==================== 写入器 ==================== */

/// 边下边播时顺带写缓存的写入器。
/// 只接受「从 0 开始、严格连续」的字节；一旦出现缺口立即放弃（删临时文件）。
pub struct CacheWriter {
    /// 最终路径（提交时 rename 到这里）
    final_path: PathBuf,
    /// 临时文件路径
    tmp_path: PathBuf,
    file: Option<File>,
    /// 已写入字节数（即下一个期望的偏移）
    written: u64,
    /// 是否已放弃（缺口/写失败/已提交）
    abandoned: bool,
    /// 缓存目录（提交后做 LRU 淘汰用）
    dir: PathBuf,
}

impl CacheWriter {
    /// 创建写入器（临时文件）;失败返回 None（缓存不可用不影响播放）
    pub fn begin(dir: &Path, key: &str) -> Option<CacheWriter> {
        // 不缓存模式（limit=0）：不写入
        if limit_of(dir) == 0 {
            return None;
        }
        let final_path = dir.join(format!("{key}.{ENTRY_EXT}"));
        if final_path.is_file() {
            return None; // 已有缓存，无需重写
        }
        let tmp_path = dir.join(format!("{key}.{TMP_EXT}"));
        let file = File::create(&tmp_path).ok()?;
        Some(CacheWriter {
            final_path,
            tmp_path,
            file: Some(file),
            written: 0,
            abandoned: false,
            dir: dir.to_path_buf(),
        })
    }

    /// 按文件绝对偏移写入。偏移与已写长度不一致（seek 造成的缺口）则放弃本次缓存。
    pub fn write_at(&mut self, offset: u64, data: &[u8]) {
        if self.abandoned || data.is_empty() {
            return;
        }
        if offset != self.written {
            self.abandon();
            return;
        }
        let Some(file) = self.file.as_mut() else {
            self.abandon();
            return;
        };
        if file.write_all(data).is_err() {
            self.abandon();
            return;
        }
        self.written += data.len() as u64;
    }

    /// 读完整个文件后提交：flush + 原子 rename，并做 LRU 淘汰
    pub fn commit(&mut self) {
        if self.abandoned || self.written == 0 {
            self.abandon();
            return;
        }
        if let Some(file) = self.file.take() {
            let _ = file.sync_all();
            drop(file);
        }
        if fs::rename(&self.tmp_path, &self.final_path).is_ok() {
            self.abandoned = true; // 已提交，Drop 不再清理
            evict(&self.dir);
        } else {
            self.abandoned = true;
            let _ = fs::remove_file(&self.tmp_path);
        }
    }

    /// 放弃：关掉句柄并删掉临时文件
    pub fn abandon(&mut self) {
        self.abandoned = true;
        self.file.take();
        let _ = fs::remove_file(&self.tmp_path);
    }
}

impl Drop for CacheWriter {
    fn drop(&mut self) {
        // 未提交（切歌/停止/出错）时清理临时文件
        if !self.abandoned {
            self.file.take();
            let _ = fs::remove_file(&self.tmp_path);
        }
    }
}

/* ==================== Tauri 命令 ==================== */

/// 查询缓存占用、文件数、上限与目录
#[tauri::command]
pub fn cache_stats(app: AppHandle) -> Result<CacheStats, String> {
    stats(&app)
}

/// 调整缓存上限（字节）；调小后立即按 LRU 淘汰
#[tauri::command]
pub fn cache_set_limit(app: AppHandle, limit_bytes: u64) -> Result<(), String> {
    let dir = dir_of(&app).ok_or_else(|| "无法获取缓存目录".to_string())?;
    set_limit(&dir, limit_bytes)?;
    evict(&dir);
    Ok(())
}

/// 清空全部音频缓存
#[tauri::command]
pub fn cache_clear(app: AppHandle) -> Result<(), String> {
    clear(&app)
}
