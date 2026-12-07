//! パーツと保管場所の一覧

use super::*;

#[tauri::command]
pub fn parts_list(st: State<AppState>, q: String, include_archived: bool) -> CmdResult<Vec<Part>> {
    st.db().list(&q, include_archived).map_err(err)
}

#[derive(Serialize)]
pub struct PartDetail {
    part: Part,
    logs: Vec<StockLog>,
}

#[tauri::command]
pub fn part_get(st: State<AppState>, id: i64) -> CmdResult<PartDetail> {
    let db = st.db();
    Ok(PartDetail { part: db.get(id).map_err(err)?, logs: db.logs(id, 30).map_err(err)? })
}

#[tauri::command]
pub fn part_create(st: State<AppState>, input: PartInput) -> CmdResult<Part> {
    st.db().create(&input).map_err(err)
}

#[tauri::command]
pub fn part_update(st: State<AppState>, id: i64, input: PartInput) -> CmdResult<Part> {
    st.db().update(id, &input).map_err(err)
}

#[tauri::command]
pub fn part_adjust(st: State<AppState>, id: i64, delta: i64, reason: String) -> CmdResult<Part> {
    st.db().adjust(id, delta, &reason, "pc").map_err(err)
}

#[tauri::command]
pub fn part_archive(st: State<AppState>, id: i64, archived: bool) -> CmdResult<Part> {
    st.db().set_archived(id, archived).map_err(err)
}

#[tauri::command]
pub fn categories() -> Vec<inventory::Category> {
    inventory::CATEGORIES.to_vec()
}

/// 入力の候補（パッケージ欄の datalist）。保管場所は一覧（locations）から選ぶので含めない
#[derive(Serialize)]
pub struct Suggestions {
    packages: Vec<String>,
}

#[tauri::command]
pub fn suggestions(st: State<AppState>) -> CmdResult<Suggestions> {
    let db = st.db();
    Ok(Suggestions {
        packages: db.distinct(Column::Package).map_err(err)?,
    })
}

// ---------- 保管場所の一覧 ----------

#[tauri::command]
pub fn locations_list(st: State<AppState>) -> CmdResult<Vec<inventory::Location>> {
    st.db().locations().map_err(err)
}

#[tauri::command]
pub fn location_add(st: State<AppState>, name: String) -> CmdResult<Vec<inventory::Location>> {
    let db = st.db();
    db.location_add(&name).map_err(err)?;
    db.locations().map_err(err)
}

/// 名前を変える（その場所のパーツも書き換える）。戻り値は書き換えたパーツの数
#[tauri::command]
pub fn location_rename(st: State<AppState>, old: String, new: String) -> CmdResult<usize> {
    st.db().location_rename(&old, &new).map_err(err)
}

/// 一覧から外す（パーツの値はそのまま）
#[tauri::command]
pub fn location_remove(st: State<AppState>, name: String) -> CmdResult<()> {
    st.db().location_remove(&name).map_err(err)
}

#[tauri::command]
pub fn locations_reorder(st: State<AppState>, names: Vec<String>) -> CmdResult<()> {
    st.db().locations_reorder(&names).map_err(err)
}
