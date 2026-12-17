//! DB とやりとりするデータの型

use serde::{Deserialize, Serialize};

/// 登録・編集で入力する項目
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PartInput {
    pub name: String,
    pub category: String,
    pub value: String,
    pub package: String,
    pub location: String,
    pub qty: i64,
    pub min_qty: i64,
    pub datasheet_url: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Part {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub value: String,
    pub package: String,
    pub location: String,
    pub qty: i64,
    pub min_qty: i64,
    pub datasheet_url: String,
    pub notes: String,
    pub archived: bool,
    pub created_at: String,
    pub updated_at: String,
}

impl Part {
    /// 最低数量を下回っている（最低数量 0 は「設定なし」）
    pub fn is_low(&self) -> bool {
        self.min_qty > 0 && self.qty < self.min_qty
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StockLog {
    pub id: i64,
    pub part_id: i64,
    pub delta: i64,
    pub qty_after: i64,
    pub reason: String,
    /// "pc" / "phone" / "create" / "edit"
    pub source: String,
    pub at: String,
}

/// 保管場所の一覧の 1 行
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Location {
    pub name: String,
    /// この場所のパーツの数（アーカイブ含む）
    pub count: i64,
}

/// DB の中身まるごと（同期用）
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Snapshot {
    pub parts: Vec<Part>,
    pub logs: Vec<StockLog>,
    /// 保管場所の一覧（並び順どおり）。None は一覧を持たない古いデータ
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locations: Option<Vec<String>>,
}

/// 入力の候補を取る列（[`crate::Db::distinct`]）
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Column {
    Category,
    Package,
    Location,
}
