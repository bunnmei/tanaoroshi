//! Q30（D30 系 "d-series"）のバイト列。BLE には依存しない。
//! 出典と未確認事項は docs/research/q30-protocol.md。

/// 濃度 1..=8 → ヒート値（phomymo の表）
pub const HEAT_TABLE: [u8; 8] = [40, 60, 80, 100, 120, 140, 160, 200];

/// 濃度コマンド `1B 37 07 <heat> 02`
pub fn density(level: u8) -> Vec<u8> {
    let i = level.clamp(1, 8) as usize - 1;
    vec![0x1B, 0x37, 0x07, HEAT_TABLE[i], 0x02]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Media {
    /// ギャップ付きラベル
    Gap,
    /// 連続紙
    Continuous,
}

/// 用紙種別 `1F 11 0A|0B`
pub fn media(m: Media) -> Vec<u8> {
    vec![0x1F, 0x11, if m == Media::Gap { 0x0A } else { 0x0B }]
}

/// ラスタのヘッダ `1B 40 1D 76 30 00 wL wH hL hH`（w はバイト数、h は行数）
pub fn raster_header(width_bytes: u16, rows: u16) -> Vec<u8> {
    let [wl, wh] = width_bytes.to_le_bytes();
    let [hl, hh] = rows.to_le_bytes();
    vec![0x1B, 0x40, 0x1D, 0x76, 0x30, 0x00, wl, wh, hl, hh]
}

/// 印刷の終わり `1B 64 00`
pub fn end() -> Vec<u8> {
    vec![0x1B, 0x64, 0x00]
}

/// 問い合わせ `1F 11 xx`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Query {
    Firmware = 0x07,
    Battery = 0x08,
    Serial = 0x09,
    AutoOff = 0x0E,
    Paper = 0x11,
    Cover = 0x12,
    LabelType = 0x19,
    Mac = 0x20,
    Version = 0x33,
}

impl Query {
    pub const ALL: [Query; 9] = [
        Query::Firmware,
        Query::Battery,
        Query::Serial,
        Query::AutoOff,
        Query::Paper,
        Query::Cover,
        Query::LabelType,
        Query::Mac,
        Query::Version,
    ];
    pub fn bytes(self) -> Vec<u8> {
        vec![0x1F, 0x11, self as u8]
    }
}

/// 通知（`1A <type> <val...>`）を読んだ結果。不明なものは Unknown で生のまま返す。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notify {
    Overheat(bool),
    /// %（Q30 実機で 0x64＝100 を確認）
    Battery(u8),
    /// Q30 にはセンサーがなく常に 98（意味のない値）。D30 系の資料では 98＝開
    CoverOpen(bool),
    /// 88＝なし、89＝あり。Q30 は変化したとき自分から送ってくる
    PaperOut(bool),
    Firmware(String),
    Serial(String),
    AutoOff(Vec<u8>),
    PrintStatus(u8, Vec<u8>),
    LabelType(u8),
    Mac(String),
    Version(String),
    /// `01 xx`：コマンドを受け取った（Q30 では問い合わせごとに 01 01）
    Ack(u8),
    /// `02 xx yy`：接続直後に来る（Q30 は 02 B6 00）
    PrinterType(u8, u8),
    Unknown(Vec<u8>),
}

fn dotted(v: &[u8]) -> String {
    v.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(".")
}

fn ascii(v: &[u8]) -> String {
    String::from_utf8_lossy(v).trim_end_matches('\0').trim().to_string()
}

/// 1 回の通知を読む。複数のメッセージが続けて来ることがあるので Vec で返す。
pub fn parse_notify(data: &[u8]) -> Vec<Notify> {
    // 通知 1 回につき 1 メッセージとみなす（実機で連結を確認したら分割を入れる）
    match data {
        [0x01, a] => return vec![Notify::Ack(*a)],
        [0x02, a, b] => return vec![Notify::PrinterType(*a, *b)],
        _ => {}
    }
    if data.len() < 2 || data[0] != 0x1A {
        return vec![Notify::Unknown(data.to_vec())];
    }
    let t = data[1];
    let v = &data[2..];
    let first = v.first().copied().unwrap_or(0);
    let n = match t {
        0x03 => Notify::Overheat(first == 0xA9),
        0x04 => Notify::Battery(first),
        0x05 => Notify::CoverOpen(first == 0x98),
        0x06 => Notify::PaperOut(first == 0x88),
        0x07 => Notify::Firmware(dotted(v)),
        0x08 => Notify::Serial(ascii(v)),
        0x09 => Notify::AutoOff(v.to_vec()),
        0x0B | 0x0F => Notify::PrintStatus(t, v.to_vec()),
        0x0C => Notify::LabelType(first),
        0x0D => Notify::Mac(ascii(v)),
        0x11 => Notify::Version(dotted(v)),
        _ => Notify::Unknown(data.to_vec()),
    };
    vec![n]
}

/// 1bit 画像。`w`×`h` ドット、true＝黒。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bitmap {
    pub w: usize,
    pub h: usize,
    pub px: Vec<bool>,
}

impl Bitmap {
    pub fn new(w: usize, h: usize) -> Self {
        Self { w, h, px: vec![false; w * h] }
    }
    pub fn get(&self, x: usize, y: usize) -> bool {
        self.px[y * self.w + x]
    }
    pub fn set(&mut self, x: usize, y: usize, v: bool) {
        if x < self.w && y < self.h {
            self.px[y * self.w + x] = v;
        }
    }
    /// 絵をずらす（はみ出した分は捨て、空いた分は白）。読む向きで dx は + で右、dy は + で下。
    /// 印刷位置の調整（オフセット）に使う
    pub fn shifted(&self, dx: i32, dy: i32) -> Bitmap {
        if dx == 0 && dy == 0 {
            return self.clone();
        }
        let mut o = Bitmap::new(self.w, self.h);
        for y in 0..self.h {
            for x in 0..self.w {
                let (nx, ny) = (x as i64 + dx as i64, y as i64 + dy as i64);
                if self.get(x, y) && nx >= 0 && ny >= 0 {
                    o.set(nx as usize, ny as usize, true);
                }
            }
        }
        o
    }
    pub fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize) {
        for yy in y..(y + h).min(self.h) {
            for xx in x..(x + w).min(self.w) {
                self.px[yy * self.w + xx] = true;
            }
        }
    }

    /// 90° 時計回り
    pub fn rotate_cw(&self) -> Bitmap {
        let mut o = Bitmap::new(self.h, self.w);
        for y in 0..self.h {
            for x in 0..self.w {
                o.set(self.h - 1 - y, x, self.get(x, y));
            }
        }
        o
    }
    /// 90° 反時計回り
    pub fn rotate_ccw(&self) -> Bitmap {
        let mut o = Bitmap::new(self.h, self.w);
        for y in 0..self.h {
            for x in 0..self.w {
                o.set(y, self.w - 1 - x, self.get(x, y));
            }
        }
        o
    }

    /// MSB が先・1＝黒で行ごとに詰める。幅は 8 の倍数に切り上げ（余りは白）。
    pub fn pack(&self) -> (u16, Vec<u8>) {
        let wb = self.w.div_ceil(8);
        let mut out = vec![0u8; wb * self.h];
        for y in 0..self.h {
            for x in 0..self.w {
                if self.get(x, y) {
                    out[y * wb + x / 8] |= 0x80 >> (x % 8);
                }
            }
        }
        (wb as u16, out)
    }
}

/// ラベルの向き（読む向き：横長）から、ヘッド幅のラスタへ回す方向
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rotate {
    None,
    Cw,
    Ccw,
}

/// 印刷ジョブ全体のバイト列を組み立てる（ラスタは raster として別に返す：分割送信のため）
pub struct Job {
    pub preamble: Vec<Vec<u8>>,
    pub header: Vec<u8>,
    pub raster: Vec<u8>,
    pub end: Vec<u8>,
}

/// `label` は読む向きの画像（横＝ラベルの長さ、縦＝ヘッド幅）。`rotate` でヘッド向きに回す。
pub fn build_job(label: &Bitmap, rotate: Rotate, density_level: u8, m: Media) -> Job {
    let img = match rotate {
        Rotate::None => label.clone(),
        Rotate::Cw => label.rotate_cw(),
        Rotate::Ccw => label.rotate_ccw(),
    };
    let (wb, raster) = img.pack();
    Job {
        preamble: vec![density(density_level), media(m)],
        header: raster_header(wb, img.h as u16),
        raster,
        end: end(),
    }
}

/// デバッグ表示用
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ")
}

/// "1f 11 08" / "1F1108" を読む
pub fn parse_hex(s: &str) -> Option<Vec<u8>> {
    let t: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if t.is_empty() || !t.len().is_multiple_of(2) {
        return None;
    }
    (0..t.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&t[i..i + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shifted_moves_and_crops() {
        let mut b = Bitmap::new(10, 4);
        b.set(0, 0, true);
        b.set(9, 3, true);
        let r = b.shifted(2, 1);
        assert!(r.get(2, 1));
        assert!(!r.get(0, 0));
        assert_eq!(r.px.iter().filter(|&&p| p).count(), 1, "右下ははみ出して消える");
        assert!(b.shifted(-1, 0).get(8, 3));
        assert_eq!(b.shifted(0, 0), b);
    }

    #[test]
    fn density_bytes() {
        assert_eq!(density(6), vec![0x1B, 0x37, 0x07, 0x8C, 0x02]);
        assert_eq!(density(0), density(1));
        assert_eq!(density(99)[3], 200);
    }

    #[test]
    fn header_matches_d30_example() {
        // polskafan の例：幅 12 バイト、320 行
        assert_eq!(
            raster_header(12, 320),
            vec![0x1B, 0x40, 0x1D, 0x76, 0x30, 0x00, 0x0C, 0x00, 0x40, 0x01]
        );
    }

    #[test]
    fn pack_msb_first() {
        let mut b = Bitmap::new(10, 1);
        b.set(0, 0, true);
        b.set(9, 0, true);
        let (wb, d) = b.pack();
        assert_eq!(wb, 2);
        assert_eq!(d, vec![0x80, 0x40]);
    }

    #[test]
    fn rotations_are_inverse() {
        let mut b = Bitmap::new(5, 3);
        b.set(0, 0, true);
        b.set(4, 1, true);
        assert_eq!(b.rotate_cw().rotate_ccw(), b);
        let r = b.rotate_cw();
        assert_eq!((r.w, r.h), (3, 5));
        // 左上 → 右上
        assert!(r.get(2, 0));
    }

    #[test]
    fn job_for_30mm_label() {
        let label = Bitmap::new(240, 96);
        let j = build_job(&label, Rotate::Cw, 6, Media::Gap);
        assert_eq!(j.header, raster_header(12, 240));
        assert_eq!(j.raster.len(), 12 * 240);
    }

    #[test]
    fn notify_parse() {
        assert_eq!(parse_notify(&[0x1A, 0x05, 0x98]), vec![Notify::CoverOpen(true)]);
        assert_eq!(parse_notify(&[0x1A, 0x06, 0x88]), vec![Notify::PaperOut(true)]);
        assert_eq!(parse_notify(&[0x1A, 0x07, 1, 2, 3]), vec![Notify::Firmware("1.2.3".into())]);
        assert!(matches!(parse_notify(&[0x00])[0], Notify::Unknown(_)));
        // Q30 実機の応答
        assert_eq!(parse_notify(&[0x01, 0x01]), vec![Notify::Ack(1)]);
        assert_eq!(parse_notify(&[0x02, 0xB6, 0x00]), vec![Notify::PrinterType(0xB6, 0)]);
        assert_eq!(parse_notify(&[0x1A, 0x04, 0x64]), vec![Notify::Battery(100)]);
        assert_eq!(
            parse_notify(b"\x1A\x08Q130XXXXXXX0001"),
            vec![Notify::Serial("Q130XXXXXXX0001".into())]
        );
    }

    #[test]
    fn hex_roundtrip() {
        assert_eq!(parse_hex("1f 11 08"), Some(vec![0x1F, 0x11, 0x08]));
        assert_eq!(parse_hex("1F1"), None);
        assert_eq!(hex(&[0x1A, 0x04]), "1A 04");
    }
}
