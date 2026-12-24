use std::path::Path;

use island_services::{dispatch, persist};

fn saved(file: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
}

#[test]
fn failed_saves_are_written_later() {
    let data = std::env::temp_dir().join(format!("top-island-store-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::env::set_var("APPDATA", &data);
    persist::set("a", 1.into()).unwrap();
    let store = data.join("top-island/store.json");

    let bak = store.with_file_name("store.json.bak");
    std::fs::create_dir(&bak).unwrap();
    persist::set("a", 2.into()).unwrap();
    assert_eq!(saved(&store)["a"], 2);

    let tmp = store.with_file_name("store.json.tmp");
    std::fs::create_dir(&tmp).unwrap();
    assert!(persist::set("a", 3.into()).is_err());
    dispatch::flush();
    assert_eq!(saved(&store)["a"], 2);
    std::fs::remove_dir(&tmp).unwrap();
    dispatch::flush();
    assert_eq!(saved(&store)["a"], 3);

    std::fs::remove_dir_all(&data).unwrap();
}
