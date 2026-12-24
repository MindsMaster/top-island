use std::fs::{create_dir, read, remove_dir, remove_dir_all};

use island_services::{dispatch, persist};

#[test]
fn failed_clear_keeps_everything() {
    let data = std::env::temp_dir().join(format!("top-island-unclear-{}", std::process::id()));
    let _ = remove_dir_all(&data);
    std::env::set_var("APPDATA", &data);
    persist::set("a", 1.into()).unwrap();
    let store = data.join("top-island/store.json");

    for name in ["store.json.tmp", "store.json.bak"] {
        let blocked = store.with_file_name(name);
        let _ = std::fs::remove_file(&blocked);
        create_dir(&blocked).unwrap();
        assert!(persist::clear(|| Ok(())).is_err(), "{name}");
        assert_eq!(persist::get("a"), Some(1.into()), "{name}");
        remove_dir(&blocked).unwrap();
        dispatch::flush();
        assert_eq!(read(&store).unwrap(), br#"{"a":1}"#, "{name}");
    }

    remove_dir_all(&data).unwrap();
}
