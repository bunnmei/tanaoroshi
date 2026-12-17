//! 分類（回路図の記号）の一覧

use serde::Serialize;

/// 分類（回路図の記号。機構部品は H）
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Category {
    pub code: &'static str,
    pub name: &'static str,
    /// 「値」の書き方の例
    pub value_hint: &'static str,
    /// 「パッケージ」の書き方の例
    pub package_hint: &'static str,
}

const fn cat(code: &'static str, name: &'static str, value_hint: &'static str, package_hint: &'static str) -> Category {
    Category { code, name, value_hint, package_hint }
}

/// 分類の一覧（この順に表示する）。値・パッケージは KiCad の書き方にそろえる
pub const CATEGORIES: &[Category] = &[
    cat("R", "抵抗", "10k / 4.7 / 1M", "0603 / 1/4W / 2512"),
    cat("C", "コンデンサ", "100n / 10u 25V", "0603 / 1206 / 電解 φ5"),
    cat("L", "インダクタ・フェライト", "10u / 600Ω@100MHz", "0805 / 4x4"),
    cat("D", "ダイオード・LED", "1N4148 / LED 赤", "SOD-123 / 0603 / 5mm"),
    cat("Q", "トランジスタ・FET", "2N7002 / AO3401", "SOT-23 / TO-220"),
    cat("U", "IC", "NE555 / AMS1117-3.3", "SOIC-8 / SOT-223 / DIP-8"),
    cat("J", "コネクタ・ピンヘッダ", "1x4 2.54mm / USB-C", "THT / SMD"),
    cat("SW", "スイッチ", "タクト 6x6 / スライド", "THT / SMD"),
    cat("Y", "水晶・発振器", "8MHz / 32.768k", "HC-49 / 3225"),
    cat("F", "ヒューズ", "500mA / PTC 1A", "1206 / 5x20"),
    cat("K", "リレー", "5V 1c", "THT"),
    cat("M", "モジュール", "ESP32-C3 / BME280", "ボード / 2.54mm ピン"),
    cat("AE", "アンテナ", "2.4GHz / 433MHz / GPS", "u.FL / SMA / チップ 3216"),
    cat("H", "機構部品", "M3×8 / M3 L4 OD4.5 / 608ZZ", "なべ ステンレス / 真鍮 熱圧入 / 8×22×7"),
    // ここから下は回路図の記号ではない。数量は「巻・袋・本」で数え、使い切ったら −1 で 0 にする
    cat("W", "電線・ケーブル", "AWG26 赤 / USB-C 1m / ジャンパ オス-メス", "巻 / 完成品 / 10本セット"),
    cat("X", "消耗品", "はんだ φ0.8 Sn63 / フラックス / 熱収縮 φ3", "100g / 1m / 袋"),
    cat("FIL", "フィラメント", "PLA 黒 / PETG 透明 / TPU 95A", "1.75mm 1kg / 0.5kg"),
];

/// "R" → "R 抵抗"。一覧にないものはそのまま
pub fn category_label(code: &str) -> String {
    match CATEGORIES.iter().find(|c| c.code == code) {
        Some(c) => format!("{} {}", c.code, c.name),
        None => code.to_string(),
    }
}
