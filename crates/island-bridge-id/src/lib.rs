use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const PREFIX: &str = "top-island-bridge:";
const DIGITS: usize = 16;

/// 供组件的 build.rs 调用
pub fn emit() {
    let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name}"));
    let root = PathBuf::from(var("CARGO_MANIFEST_DIR")).join("../..");
    let lock = root.join("Cargo.lock");
    println!("cargo:rerun-if-changed={}", lock.display());
    let lock = std::fs::read_to_string(lock).expect("read Cargo.lock");

    let mut hash = Fnv::new();
    for package in closure(&lock, &var("CARGO_PKG_NAME")) {
        match package.checksum {
            Some(checksum) => {
                for part in [package.name, package.version, checksum] {
                    hash.part(part.as_bytes());
                }
            }
            // 工作区成员不计版本号
            None => {
                let dir = root.join("crates").join(package.name);
                println!("cargo:rerun-if-changed={}", dir.display());
                hash.part(package.name.as_bytes());
                hash_dir(&dir, "", &mut hash);
            }
        }
    }
    println!("cargo:rustc-env=BRIDGE_ID={PREFIX}{:016x}", hash.0);
}

pub fn read(file: &[u8]) -> Option<&[u8]> {
    let at = file
        .windows(PREFIX.len())
        .position(|w| w == PREFIX.as_bytes())?;
    file.get(at..at + PREFIX.len() + DIGITS)
}

/// 标准库的哈希不保证跨版本一致
struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn part(&mut self, bytes: &[u8]) {
        let len = (bytes.len() as u64).to_le_bytes();
        for b in len.iter().chain(bytes) {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

fn hash_dir(dir: &Path, prefix: &str, hash: &mut Fnv) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .and_then(Iterator::collect)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let (path, name) = (entry.path(), entry.file_name());
        let name = format!("{prefix}/{}", name.to_string_lossy());
        if path.is_dir() {
            hash_dir(&path, &name, hash);
        } else {
            hash.part(name.as_bytes());
            hash.part(&std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())));
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Package<'a> {
    name: &'a str,
    version: &'a str,
    /// 工作区成员没有
    checksum: Option<&'a str>,
    deps: Vec<&'a str>,
}

fn closure<'a>(lock: &'a str, root: &str) -> BTreeSet<Package<'a>> {
    let packages: Vec<Package> = lock.split("[[package]]").skip(1).map(package).collect();
    let mut found = BTreeSet::new();
    let mut queue: Vec<&Package> = packages.iter().filter(|p| p.name == root).collect();
    while let Some(next) = queue.pop() {
        if !found.insert(next.clone()) {
            continue;
        }
        for dep in &next.deps {
            // 仅在重名时带版本号
            let mut words = dep.split(' ');
            let (name, version) = (words.next(), words.next());
            queue.extend(packages.iter().filter(|p| {
                Some(p.name) == name && version.is_none_or(|version| p.version == version)
            }));
        }
    }
    found
}

fn package(block: &str) -> Package<'_> {
    let field = |key: &str| {
        block.lines().find_map(|line| {
            line.strip_prefix(key)?
                .strip_prefix(" = \"")?
                .strip_suffix('"')
        })
    };
    Package {
        name: field("name").expect("package name"),
        version: field("version").expect("package version"),
        checksum: field("checksum"),
        deps: block
            .lines()
            .filter_map(|line| line.strip_prefix(" \"")?.strip_suffix("\","))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCK: &str = r#"
version = 4

[[package]]
name = "bridge"
version = "0.1.0"
dependencies = [
 "hook",
 "windows 0.61.3",
]

[[package]]
name = "hook"
version = "0.3.1"
source = "registry"
checksum = "aa"

[[package]]
name = "other"
version = "1.0.0"
source = "registry"
checksum = "bb"

[[package]]
name = "windows"
version = "0.61.3"
source = "registry"
checksum = "cc"
dependencies = [
 "hook",
]

[[package]]
name = "windows"
version = "0.62.0"
source = "registry"
checksum = "dd"
"#;

    #[test]
    fn closure_follows_only_what_the_bridge_uses() {
        let found: Vec<_> = closure(LOCK, "bridge")
            .into_iter()
            .map(|p| (p.name, p.version, p.checksum))
            .collect();
        assert_eq!(
            found,
            [
                ("bridge", "0.1.0", None),
                ("hook", "0.3.1", Some("aa")),
                ("windows", "0.61.3", Some("cc")),
            ]
        );
    }

    #[test]
    fn read_finds_the_id_between_other_bytes() {
        let file = b"MZ..top-island-bridge:0123456789abcdefnext";
        assert_eq!(
            read(file),
            Some(b"top-island-bridge:0123456789abcdef".as_slice())
        );
        assert_eq!(read(b"top-island-bridge:0123"), None);
        assert_eq!(read(b"MZ"), None);
    }
}
