use super::*;

fn r10k() -> PartInput {
    PartInput {
        name: "抵抗".into(),
        category: "抵抗".into(),
        value: "10kΩ".into(),
        package: "1/4W".into(),
        location: "箱A-3".into(),
        qty: 100,
        min_qty: 20,
        ..Default::default()
    }
}

#[test]
fn create_and_get() {
    let mut db = Db::open_in_memory().unwrap();
    let p = db.create(&r10k()).unwrap();
    assert_eq!(p.id, 1);
    assert_eq!(db.get(1).unwrap().value, "10kΩ");
    let logs = db.logs(1, 10).unwrap();
    assert_eq!(logs.len(), 1);
    assert_eq!((logs[0].delta, logs[0].source.as_str()), (100, "create"));
    assert!(matches!(db.get(99), Err(Error::NotFound(99))));
}

#[test]
fn empty_name_is_error() {
    let mut db = Db::open_in_memory().unwrap();
    assert!(matches!(db.create(&PartInput::default()), Err(Error::EmptyName)));
}

#[test]
fn adjust_logs_and_refuses_negative() {
    let mut db = Db::open_in_memory().unwrap();
    db.create(&r10k()).unwrap();
    let p = db.adjust(1, -85, "基板A", "phone").unwrap();
    assert_eq!(p.qty, 15);
    assert!(p.is_low());
    assert!(matches!(db.adjust(1, -16, "", "pc"), Err(Error::Negative { have: 15, delta: -16 })));
    let logs = db.logs(1, 10).unwrap();
    assert_eq!((logs[0].delta, logs[0].qty_after, logs[0].reason.as_str()), (-85, 15, "基板A"));
}

#[test]
fn update_logs_qty_change_only() {
    let mut db = Db::open_in_memory().unwrap();
    db.create(&r10k()).unwrap();
    let mut i = r10k();
    i.location = "箱B".into();
    db.update(1, &i).unwrap();
    assert_eq!(db.logs(1, 10).unwrap().len(), 1);
    i.qty = 90;
    db.update(1, &i).unwrap();
    let logs = db.logs(1, 10).unwrap();
    assert_eq!((logs[0].delta, logs[0].source.as_str()), (-10, "edit"));
}

#[test]
fn search_and_archive() {
    let mut db = Db::open_in_memory().unwrap();
    db.create(&r10k()).unwrap();
    db.create(&PartInput { name: "NE555".into(), package: "DIP-8".into(), ..Default::default() })
        .unwrap();
    assert_eq!(db.list("", false).unwrap().len(), 2);
    assert_eq!(db.list("dip", false).unwrap()[0].name, "NE555");
    assert_eq!(db.list("#2", false).unwrap()[0].id, 2);
    assert_eq!(db.list("10k", false).unwrap().len(), 1);
    assert_eq!(db.list("100%", false).unwrap().len(), 0);
    db.set_archived(2, true).unwrap();
    assert_eq!(db.list("", false).unwrap().len(), 1);
    assert_eq!(db.list("", true).unwrap().len(), 2);
}

#[test]
fn export_replace_roundtrip_keeps_ids() {
    let mut a = Db::open_in_memory().unwrap();
    a.create(&r10k()).unwrap();
    a.create(&PartInput { name: "NE555".into(), ..Default::default() }).unwrap();
    a.adjust(1, -5, "x", "phone").unwrap();
    a.set_archived(2, true).unwrap();
    let snap = a.export_all().unwrap();
    assert_eq!((snap.parts.len(), snap.logs.len()), (2, 3));

    let mut b = Db::open_in_memory().unwrap();
    b.create(&PartInput { name: "消える".into(), ..Default::default() }).unwrap();
    b.create(&PartInput { name: "消える2".into(), ..Default::default() }).unwrap();
    b.create(&PartInput { name: "消える3".into(), ..Default::default() }).unwrap();
    b.replace_all(&snap).unwrap();
    assert_eq!(b.export_all().unwrap(), snap);
    // 置き換え前の ID（3）は再利用されない
    let p = b.create(&PartInput { name: "新".into(), ..Default::default() }).unwrap();
    assert_eq!(p.id, 4);
}

#[test]
fn backup_file_opens() {
    let dir = std::env::temp_dir().join(format!("inv-backup-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("b.db");
    let _ = std::fs::remove_file(&path);
    let mut db = Db::open_in_memory().unwrap();
    db.create(&r10k()).unwrap();
    db.backup_to(&path).unwrap();
    assert_eq!(Db::open(&path).unwrap().list("", true).unwrap().len(), 1);
    assert_eq!(db.now_stamp().unwrap().len(), 15);
}

#[test]
fn locations_seed_add_rename_remove() {
    let mut db = Db::open_in_memory().unwrap();
    // 開いたあとに作ったパーツの場所は、自動では一覧に入らない（初回だけ）
    db.create(&PartInput { name: "a".into(), location: "箱B".into(), ..Default::default() }).unwrap();
    assert!(db.locations().unwrap().is_empty());
    db.location_add("箱A").unwrap();
    db.location_add(" 箱B ").unwrap();
    assert!(matches!(db.location_add("箱A"), Err(Error::Duplicate(_))));
    assert!(matches!(db.location_add("  "), Err(Error::EmptyName)));
    let l = db.locations().unwrap();
    assert_eq!(l, vec![Location { name: "箱A".into(), count: 0 }, Location { name: "箱B".into(), count: 1 }]);

    // 名前を変えるとパーツも変わる
    assert_eq!(db.location_rename("箱B", "引出し1").unwrap(), 1);
    assert_eq!(db.get(1).unwrap().location, "引出し1");
    assert!(matches!(db.location_rename("引出し1", "箱A"), Err(Error::Duplicate(_))));

    // 並べ替え
    db.locations_reorder(&["引出し1".into(), "箱A".into()]).unwrap();
    assert_eq!(db.locations().unwrap()[0].name, "引出し1");

    // 外してもパーツの値は残る
    db.location_remove("引出し1").unwrap();
    assert_eq!(db.get(1).unwrap().location, "引出し1");
    assert_eq!(db.locations().unwrap().len(), 1);
}

#[test]
fn locations_seeded_once_from_parts() {
    let dir = std::env::temp_dir().join(format!("inv-loc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("l.db");
    let _ = std::fs::remove_file(&path);
    {
        let mut db = Db::open(&path).unwrap();
        // 印を消して「古い DB」を作る
        db.conn.execute("DELETE FROM settings", []).unwrap();
        db.create(&PartInput { name: "a".into(), location: "箱2".into(), ..Default::default() }).unwrap();
        db.create(&PartInput { name: "b".into(), location: "箱1".into(), ..Default::default() }).unwrap();
    }
    let db = Db::open(&path).unwrap();
    let names: Vec<_> = db.locations().unwrap().into_iter().map(|l| l.name).collect();
    assert_eq!(names, vec!["箱1", "箱2"]);
    db.location_remove("箱1").unwrap();
    drop(db);
    assert_eq!(Db::open(&path).unwrap().locations().unwrap().len(), 1, "消したものは戻らない");
}

#[test]
fn categories_are_unique() {
    let mut codes: Vec<_> = CATEGORIES.iter().map(|c| c.code).collect();
    codes.sort();
    codes.dedup();
    assert_eq!(codes.len(), CATEGORIES.len());
    assert_eq!(category_label("H"), "H 機構部品");
    assert_eq!(category_label("抵抗"), "抵抗");
}

#[test]
fn settings_and_distinct() {
    let mut db = Db::open_in_memory().unwrap();
    db.create(&r10k()).unwrap();
    assert_eq!(db.distinct(Column::Location).unwrap(), vec!["箱A-3"]);
    assert_eq!(db.setting("base_url").unwrap(), None);
    db.set_setting("base_url", "http://x").unwrap();
    db.set_setting("base_url", "http://y").unwrap();
    assert_eq!(db.setting("base_url").unwrap().as_deref(), Some("http://y"));
}

#[test]
fn set_location_adds_to_list() {
    let mut db = Db::open_in_memory().unwrap();
    db.location_add("箱A").unwrap();
    let p = db.create(&PartInput { name: "x".into(), location: "箱A".into(), qty: 3, ..Default::default() }).unwrap();
    let p = db.set_location(p.id, " 箱B ").unwrap();
    assert_eq!(p.location, "箱B");
    assert_eq!(p.qty, 3, "数量は変えない");
    let names: Vec<_> = db.locations().unwrap().into_iter().map(|l| l.name).collect();
    assert_eq!(names, vec!["箱A", "箱B"], "新しい場所は末尾に");
    assert_eq!(db.set_location(p.id, "").unwrap().location, "");
    assert!(matches!(db.set_location(99, "箱A"), Err(Error::NotFound(99))));
}
