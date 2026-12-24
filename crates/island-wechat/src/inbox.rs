use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

use crate::decrypt::{KEY_SIZE, SALT_SIZE};
use crate::discover::is_message_db_name;
use crate::error::Result;
use crate::reader::{latest_ids, open_decrypted, read_new_messages, wal_path_of, RawMessage};

/// 早于启动这么久的算历史同步
const HISTORY_GRACE_SECS: i64 = 300;
const MAX_BACKOFF_SHIFT: u32 = 6;

fn stat_mtime_ms(f: &Path) -> u64 {
    std::fs::metadata(f)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 新消息先进 -wal
pub fn file_mtime_ms(f: &Path) -> u64 {
    stat_mtime_ms(f).max(stat_mtime_ms(&wal_path_of(f)))
}

fn message_db_files(data_dir: &Path) -> Vec<PathBuf> {
    let dir = data_dir.join("message");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return vec![];
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .map(|n| is_message_db_name(&n.to_string_lossy()))
                .unwrap_or(false)
        })
        .collect()
}

#[derive(Debug)]
struct MessageDb {
    mtime: u64,
    failures: u32,
    retry_at: Instant,
    salt: Option<[u8; SALT_SIZE]>,
    needs_baseline: bool,
    /// 表名到已读 local_id
    cursors: HashMap<String, i64>,
}

impl MessageDb {
    fn new(needs_baseline: bool) -> Self {
        Self {
            mtime: 0,
            failures: 0,
            retry_at: Instant::now(),
            salt: None,
            needs_baseline,
            cursors: HashMap::new(),
        }
    }

    fn read(
        &mut self,
        key: &[u8; KEY_SIZE],
        path: &Path,
        since: i64,
        my_wxid: &str,
        out: &mut Vec<RawMessage>,
    ) -> Result<()> {
        let (conn, salt) = open_decrypted(key, path)?;
        self.needs_baseline |= self.salt.replace(salt).is_some_and(|old| old != salt);
        if self.needs_baseline {
            self.cursors = latest_ids(&conn)?;
            self.needs_baseline = false;
            eprintln!("[wechat] baseline tables={}", self.cursors.len());
            return Ok(());
        }
        read_new_messages(&conn, &mut self.cursors, since, my_wxid, out)
    }
}

#[derive(Debug)]
pub struct Inbox {
    data_dir: PathBuf,
    /// unix 秒
    since: i64,
    dbs: HashMap<PathBuf, MessageDb>,
}

impl Inbox {
    pub fn new(data_dir: &Path, started: i64) -> Self {
        Self {
            data_dir: data_dir.to_path_buf(),
            since: started - HISTORY_GRACE_SECS,
            dbs: message_db_files(data_dir)
                .into_iter()
                .map(|path| (path, MessageDb::new(true)))
                .collect(),
        }
    }

    pub fn db_count(&self) -> usize {
        self.dbs.len()
    }

    /// 出错时 out 仍含读成功的消息
    pub fn poll(
        &mut self,
        key: &[u8; KEY_SIZE],
        my_wxid: &str,
        out: &mut Vec<RawMessage>,
    ) -> Result<()> {
        let mut result = Ok(());
        for path in message_db_files(&self.data_dir) {
            let mtime = file_mtime_ms(&path);
            let db = self
                .dbs
                .entry(path.clone())
                .or_insert_with(|| MessageDb::new(false));
            let retry = db.failures > 0 && Instant::now() >= db.retry_at;
            if mtime == db.mtime && !retry {
                continue;
            }
            db.mtime = mtime;
            match db.read(key, &path, self.since, my_wxid, out) {
                Ok(()) => db.failures = 0,
                Err(e) => {
                    let backoff = (1 << db.failures.min(MAX_BACKOFF_SHIFT)) - 1;
                    db.retry_at = Instant::now() + Duration::from_secs(backoff);
                    db.failures += 1;
                    result = Err(e);
                }
            }
        }
        out.sort_by_key(|m| (m.create_time, m.local_id));
        result
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{File, OpenOptions};
    use std::os::windows::fs::OpenOptionsExt;

    use rusqlite::{ffi, Connection, DatabaseName};

    use super::*;
    use crate::decrypt::{fixture, RESERVE};
    use crate::reader::md5_hex;

    const KEY: [u8; KEY_SIZE] = [0x42; KEY_SIZE];
    const START: i64 = 1_700_000_000;

    struct Db {
        conn: Connection,
        path: PathBuf,
        salt: [u8; SALT_SIZE],
    }

    impl Db {
        fn create(dir: &Path, name: &str, salt: u8) -> Self {
            let conn = Connection::open_in_memory().unwrap();
            let mut reserve = RESERVE as i32;
            let set = unsafe {
                ffi::sqlite3_file_control(
                    conn.handle(),
                    c"main".as_ptr(),
                    ffi::SQLITE_FCNTL_RESERVE_BYTES,
                    (&raw mut reserve).cast(),
                )
            };
            assert_eq!(set, ffi::SQLITE_OK);
            conn.execute_batch("CREATE TABLE Name2Id (user_name TEXT)")
                .unwrap();
            Self {
                conn,
                path: dir.join("message").join(name),
                salt: [salt; SALT_SIZE],
            }
        }

        fn chat(&self, who: &str) -> String {
            let table = format!("Msg_{}", md5_hex(who));
            self.conn
                .execute_batch(&format!(
                    "CREATE TABLE IF NOT EXISTS \"{table}\" (\
                     local_id INTEGER PRIMARY KEY, local_type INTEGER, real_sender_id INTEGER, \
                     create_time INTEGER, message_content)"
                ))
                .unwrap();
            table
        }

        fn add(&self, who: &str, at: i64, text: &str) {
            let table = self.chat(who);
            self.conn
                .execute(
                    &format!(
                        "INSERT INTO \"{table}\" (local_type, real_sender_id, create_time, message_content) \
                         VALUES (1, 7, ?1, ?2)"
                    ),
                    rusqlite::params![at, text],
                )
                .unwrap();
        }

        fn clear(&self, who: &str) {
            let table = self.chat(who);
            self.conn
                .execute(&format!("DELETE FROM \"{table}\""), [])
                .unwrap();
        }

        fn save(&self, step: u64) {
            let plain = self.conn.serialize(DatabaseName::Main).unwrap();
            let file = fixture::encrypt_database(&KEY, &self.salt, &plain);
            std::fs::write(&self.path, file).unwrap();
            File::options()
                .write(true)
                .open(&self.path)
                .unwrap()
                .set_modified(UNIX_EPOCH + Duration::from_secs(START as u64 + step))
                .unwrap();
        }

        fn lock(&self) -> File {
            OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&self.path)
                .unwrap()
        }
    }

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("ti-inbox-{name}-{}", std::process::id()));
            std::fs::create_dir_all(dir.join("message")).unwrap();
            Self(dir)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn poll(inbox: &mut Inbox) -> Vec<String> {
        let mut out = vec![];
        inbox.poll(&KEY, "wxid_me", &mut out).unwrap();
        out.into_iter().map(|m| m.content).collect()
    }

    fn poll_failing(inbox: &mut Inbox) {
        assert!(inbox.poll(&KEY, "wxid_me", &mut vec![]).is_err());
    }

    #[test]
    fn messages_before_the_baseline_are_not_reported() {
        let dir = Dir::new("baseline");
        let db = Db::create(&dir.0, "message_0.db", 1);
        db.add("a", START + 1, "old");
        db.save(1);
        let mut inbox = Inbox::new(&dir.0, START);
        assert!(poll(&mut inbox).is_empty());
        db.add("a", START + 2, "new");
        db.save(2);
        assert_eq!(poll(&mut inbox), ["new"]);
        assert!(poll(&mut inbox).is_empty());
    }

    #[test]
    fn same_second_message_saved_later_is_reported() {
        let dir = Dir::new("second");
        let db = Db::create(&dir.0, "message_0.db", 2);
        db.chat("a");
        db.save(1);
        let mut inbox = Inbox::new(&dir.0, START);
        poll(&mut inbox);
        db.add("a", START + 5, "one");
        db.save(2);
        assert_eq!(poll(&mut inbox), ["one"]);
        db.add("a", START + 5, "two");
        db.save(3);
        assert_eq!(poll(&mut inbox), ["two"]);
    }

    #[test]
    fn late_message_of_another_chat_is_reported() {
        let dir = Dir::new("late");
        let (a, b) = (
            Db::create(&dir.0, "message_0.db", 3),
            Db::create(&dir.0, "message_1.db", 4),
        );
        a.chat("a");
        b.chat("b");
        a.save(1);
        b.save(1);
        let mut inbox = Inbox::new(&dir.0, START);
        poll(&mut inbox);
        a.add("a", START + 9, "a");
        a.save(2);
        assert_eq!(poll(&mut inbox), ["a"]);
        b.add("b", START + 5, "b");
        b.save(3);
        assert_eq!(poll(&mut inbox), ["b"]);
    }

    #[test]
    fn failed_read_is_retried_without_another_write() {
        let dir = Dir::new("retry");
        let (a, b) = (
            Db::create(&dir.0, "message_0.db", 5),
            Db::create(&dir.0, "message_1.db", 6),
        );
        a.chat("a");
        b.chat("b");
        a.save(1);
        b.save(1);
        let mut inbox = Inbox::new(&dir.0, START);
        poll(&mut inbox);
        a.add("a", START + 5, "a");
        a.save(2);
        let lock = a.lock();
        poll_failing(&mut inbox);
        drop(lock);
        b.add("b", START + 9, "b");
        b.save(3);
        assert_eq!(poll(&mut inbox), ["a", "b"]);
    }

    #[test]
    fn database_unreadable_at_start_is_still_baselined() {
        let dir = Dir::new("locked");
        let db = Db::create(&dir.0, "message_0.db", 7);
        db.add("a", START + 1, "old");
        db.save(1);
        let lock = db.lock();
        let mut inbox = Inbox::new(&dir.0, START);
        poll_failing(&mut inbox);
        drop(lock);
        assert!(poll(&mut inbox).is_empty());
        db.add("a", START + 1, "new");
        db.save(2);
        assert_eq!(poll(&mut inbox), ["new"]);
    }

    #[test]
    fn new_chat_is_reported_without_its_synced_history() {
        let dir = Dir::new("table");
        let db = Db::create(&dir.0, "message_0.db", 8);
        db.save(1);
        let mut inbox = Inbox::new(&dir.0, START);
        poll(&mut inbox);
        for i in 0..100 {
            db.add("b", START - 86400 + i, "history");
        }
        db.add("b", START - 2, "hello");
        db.save(2);
        assert_eq!(poll(&mut inbox), ["hello"]);
    }

    #[test]
    fn database_added_later_is_reported() {
        let dir = Dir::new("file");
        let mut inbox = Inbox::new(&dir.0, START);
        poll(&mut inbox);
        let db = Db::create(&dir.0, "message_0.db", 9);
        db.add("a", START + 1, "first");
        db.save(1);
        assert_eq!(poll(&mut inbox), ["first"]);
    }

    #[test]
    fn cleared_chat_reports_again_from_its_new_ids() {
        let dir = Dir::new("clear");
        let db = Db::create(&dir.0, "message_0.db", 10);
        for i in 0..20 {
            db.add("a", START + i, "old");
        }
        db.save(1);
        let mut inbox = Inbox::new(&dir.0, START);
        poll(&mut inbox);
        db.clear("a");
        db.save(2);
        assert!(poll(&mut inbox).is_empty());
        db.add("a", START + 30, "new");
        db.save(3);
        assert_eq!(poll(&mut inbox), ["new"]);
    }

    #[test]
    fn rebuilt_database_takes_a_new_baseline() {
        let dir = Dir::new("rebuilt");
        let db = Db::create(&dir.0, "message_0.db", 11);
        db.add("a", START + 1, "old");
        db.save(1);
        let mut inbox = Inbox::new(&dir.0, START);
        poll(&mut inbox);
        let db = Db::create(&dir.0, "message_0.db", 12);
        for i in 0..100 {
            db.add("a", START + i, "restored");
        }
        db.save(2);
        assert!(poll(&mut inbox).is_empty());
        db.add("a", START + 200, "new");
        db.save(3);
        assert_eq!(poll(&mut inbox), ["new"]);
    }
}
