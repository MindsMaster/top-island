use std::collections::HashMap;

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

const MAX_DEPTH: usize = 12;
const SHELLS: [&str; 5] = [
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "bash.exe",
    "sh.exe",
];

/// 启动本程序的 Agent 工具
pub fn host() -> Option<u32> {
    ancestors_named()
        .into_iter()
        .find(|(_, name)| !SHELLS.contains(&name.as_str()))
        .map(|(pid, _)| pid)
}

pub fn ancestors() -> Vec<u32> {
    ancestors_named().into_iter().map(|(pid, _)| pid).collect()
}

/// 由近到远 不含自己
fn ancestors_named() -> Vec<(u32, String)> {
    let table = process_table();
    let mut out: Vec<(u32, String)> = Vec::new();
    let mut pid = std::process::id();
    while let Some((parent, _)) = table.get(&pid) {
        // 父进程号会被复用 可能成环
        if out.len() == MAX_DEPTH || out.iter().any(|(p, _)| p == parent) {
            break;
        }
        let Some((_, name)) = table.get(parent) else {
            break;
        };
        out.push((*parent, name.clone()));
        pid = *parent;
    }
    out
}

/// 值为父进程号与小写的程序名
fn process_table() -> HashMap<u32, (u32, String)> {
    let mut out = HashMap::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snap, &mut entry).is_ok();
        while more {
            let name = String::from_utf16_lossy(&entry.szExeFile);
            let name = name.trim_end_matches('\0').to_lowercase();
            out.insert(entry.th32ProcessID, (entry.th32ParentProcessID, name));
            more = Process32NextW(snap, &mut entry).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}
