use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};

/// 沿用 Electron 数据目录 老数据可读
pub fn data_dir() -> AppResult<PathBuf> {
    let base = std::env::var("APPDATA")
        .map_err(|e| AppError::new(format!("error.io: APPDATA 环境变量: {e}")))?;
    let dir = PathBuf::from(base).join("top-island");
    std::fs::create_dir_all(&dir).map_err(|e| AppError::io_at("创建数据目录", &e))?;
    Ok(dir)
}

pub fn remove(file: &Path) -> AppResult<()> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(AppError::io_at("删除文件", &e)),
        _ => Ok(()),
    }
}
