//! Q30 用のラベル画像（読む向き：横＝ラベルの長さ、縦＝ヘッド幅 96 ドット）を作る。
//! 左に QR、右に文字を最大 3 行。203dpi ≒ 8 ドット/mm。

use phomemo::Bitmap;
use qrcode::{EcLevel, QrCode};

pub use fontdue::Font;

/// Fedora の google-noto-sans-cjk-fonts（Bold）
pub const DEFAULT_FONT: &str = "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Bold.ttc";
/// TTC の中の日本語（JP）の番号
pub const DEFAULT_FONT_INDEX: u32 = 0;

/// Linux で探すフォント（上から順）。どれも Noto Sans CJK の TTC で、0 番が JP
pub const FONT_CANDIDATES: &[&str] = &[
    DEFAULT_FONT,                                                      // Fedora
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc",             // Debian / Ubuntu（fonts-noto-cjk）
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Bold.ttc",                  // Arch（noto-fonts-cjk）
    "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
];

/// 探すフォントと TTC の番号（上から順）。
/// どの OS でも、Noto Sans CJK が入っていればそれを先に使う（ラベルの見た目をそろえるため）。
/// 無ければ OS の日本語の太字（Windows：游ゴシック・メイリオ、macOS：ヒラギノ角ゴシック）。
pub fn font_candidates() -> Vec<(std::path::PathBuf, u32)> {
    use std::path::PathBuf;
    let mut v: Vec<(PathBuf, u32)> = Vec::new();
    let noto = ["NotoSansCJKjp-Bold.otf", "NotoSansCJK-Bold.ttc", "NotoSansCJK-Regular.ttc"];
    if cfg!(target_os = "windows") {
        let mut dirs: Vec<PathBuf> = Vec::new();
        // ユーザーだけに入れたフォント → システムのフォント
        if let Some(d) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(d).join("Microsoft\\Windows\\Fonts"));
        }
        dirs.push(PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts"));
        for d in &dirs {
            v.extend(noto.iter().map(|n| (d.join(n), 0)));
        }
        let sys = dirs.last().cloned().unwrap_or_default();
        // 0 番が 游ゴシック Bold（1 番は Yu Gothic UI）、メイリオ Bold、MS ゴシック
        v.extend([("YuGothB.ttc", 0), ("meiryob.ttc", 0), ("msgothic.ttc", 0)].map(|(n, i)| (sys.join(n), i)));
    } else if cfg!(target_os = "macos") {
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Some(h) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(h).join("Library/Fonts"));
        }
        dirs.push("/Library/Fonts".into());
        for d in &dirs {
            v.extend(noto.iter().map(|n| (d.join(n), 0)));
        }
        for n in ["ヒラギノ角ゴシック W6.ttc", "ヒラギノ角ゴシック W5.ttc", "ヒラギノ角ゴシック W3.ttc", "Hiragino Sans GB.ttc"] {
            v.push((PathBuf::from("/System/Library/Fonts").join(n), 0));
        }
    } else {
        v.extend(FONT_CANDIDATES.iter().map(|p| (PathBuf::from(p), DEFAULT_FONT_INDEX)));
    }
    v
}

/// 入っている日本語フォントを探して読む
pub fn find_font() -> Result<Font> {
    for (path, index) in font_candidates() {
        if path.exists() {
            return load_font(&path.to_string_lossy(), index);
        }
    }
    Err(Error::Font(if cfg!(target_os = "windows") {
        "日本語フォント（游ゴシック・メイリオ）が見つかりません".into()
    } else if cfg!(target_os = "macos") {
        "日本語フォント（ヒラギノ角ゴシック）が見つかりません".into()
    } else {
        "Noto Sans CJK が見つかりません（Fedora: google-noto-sans-cjk-fonts / Debian・Ubuntu: fonts-noto-cjk）".into()
    }))
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("フォントを読めません: {0}")]
    Font(String),
    #[error("QR を作れません: {0}")]
    Qr(String),
    #[error("QR が大きすぎます（{modules} モジュール。1 モジュール {min_dot} ドット以上で {avail} ドットに収まりません）。URL を短くしてください")]
    QrTooBig { modules: usize, min_dot: usize, avail: usize },
}
pub type Result<T> = std::result::Result<T, Error>;

pub fn load_font(path: &str, index: u32) -> Result<Font> {
    let data = std::fs::read(path).map_err(|e| Error::Font(format!("{path}: {e}")))?;
    Font::from_bytes(data, fontdue::FontSettings { collection_index: index, ..Default::default() })
        .map_err(|e| Error::Font(e.to_string()))
}

/// ラベルの寸法
#[derive(Debug, Clone, Copy)]
pub struct Spec {
    /// 送り方向の長さ（mm）
    pub len_mm: f32,
    /// ヘッド幅（ドット）
    pub head_dots: usize,
    /// 端からの余白（ドット）。96 ドット ≒ ラベル幅なので 8（1mm）以上
    pub margin: usize,
    /// QR の 1 モジュールの最小ドット数
    pub min_module: usize,
    /// 左端（印刷の始まり）で印刷できない幅（ドット）。印刷位置の調整で絵を左へずらした分
    pub skip_start: usize,
    /// 右端で印刷できない幅（ドット）。調整で右へずらした分
    pub skip_end: usize,
}

impl Spec {
    /// "12x30" / "12x40" のような「幅x長さ」
    pub fn from_size(s: &str) -> Option<Spec> {
        let len: f32 = s.split(['x', 'X', '*']).nth(1)?.trim().parse().ok()?;
        Some(Spec { len_mm: len, ..Spec::default() })
    }
    pub fn len_dots(&self) -> usize {
        (self.len_mm * 8.0).round() as usize
    }
    /// 印刷位置の調整（横、ドット。- で左へずらす）の分だけ、端を空けて描く。
    /// ずらしてはみ出した分は印刷されないので、そこに QR や文字を置かない
    pub fn with_offset(mut self, offset_x: i32) -> Spec {
        self.skip_start = (-offset_x).max(0) as usize;
        self.skip_end = offset_x.max(0) as usize;
        self
    }
    /// 描き始める x（左の余白＋印刷できない幅）
    fn left(&self) -> usize {
        self.margin + self.skip_start
    }
    /// 描ける右端の x（これより左に描く）
    fn right(&self) -> usize {
        self.len_dots().saturating_sub(self.margin + self.skip_end)
    }
}

impl Default for Spec {
    fn default() -> Self {
        Spec { len_mm: 30.0, head_dots: 96, margin: 8, min_module: 3, skip_start: 0, skip_end: 0 }
    }
}

/// ラベルに載せる内容
#[derive(Debug, Clone, Default)]
pub struct Content {
    /// QR に入れる文字列。英大文字・数字・`:/.` だけにすると英数字モードで小さくなる
    pub qr: String,
    /// 右側の文字（上から。1 行目が大きい）
    pub lines: Vec<String>,
}

/// QR に入れる URL。英数字モードに収めるため大文字にする（ホスト名・パスは大文字小文字を区別しない前提）
pub fn part_url(base: &str, id: i64) -> String {
    format!("{}/P/{}", base.trim_end_matches('/'), id).to_uppercase()
}

/// 保管場所のページの URL。英大文字・数字・`-.` 以外は %XX（大文字）にして、
/// 全体を QR の英数字モードに収める（日本語の場所名でも QR が小さくなる）
pub fn location_url(base: &str, name: &str) -> String {
    let mut enc = String::new();
    for b in name.as_bytes() {
        match b {
            b'0'..=b'9' | b'A'..=b'Z' | b'-' | b'.' => enc.push(*b as char),
            _ => enc.push_str(&format!("%{b:02X}")),
        }
    }
    format!("{}/L/{}", base.trim_end_matches('/').to_uppercase(), enc)
}

/// QR のモジュール（`n`×`n`、行ごと、true＝黒）。`ec` は 'L' / 'M' / 'Q' / 'H'（それ以外は M）。
/// ラベル作成画面で、好きな大きさに描くために使う。
pub fn qr_modules(text: &str, ec: char) -> Result<(usize, Vec<bool>)> {
    let level = match ec.to_ascii_uppercase() {
        'L' => EcLevel::L,
        'Q' => EcLevel::Q,
        'H' => EcLevel::H,
        _ => EcLevel::M,
    };
    let code = QrCode::with_error_correction_level(text.as_bytes(), level).map_err(|e| Error::Qr(e.to_string()))?;
    let n = code.width();
    Ok((n, code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect()))
}

/// QR を描く。戻り値は描いた幅（ドット）
fn draw_qr(b: &mut Bitmap, text: &str, spec: &Spec) -> Result<usize> {
    let code = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::L).map_err(|e| Error::Qr(e.to_string()))?;
    let n = code.width();
    let avail = spec.head_dots - 2 * spec.margin;
    let m = avail / n;
    if m < spec.min_module {
        return Err(Error::QrTooBig { modules: n, min_dot: spec.min_module, avail });
    }
    let size = n * m;
    let x0 = spec.left();
    let y0 = (spec.head_dots - size) / 2;
    let colors = code.to_colors();
    for (i, c) in colors.iter().enumerate() {
        if *c == qrcode::Color::Dark {
            b.fill_rect(x0 + (i % n) * m, y0 + (i / n) * m, m, m);
        }
    }
    Ok(size)
}

/// 1 行の幅（ドット）
fn text_width(font: &Font, s: &str, px: f32) -> f32 {
    s.chars().map(|c| font.metrics(c, px).advance_width).sum()
}

/// 幅に収まらなければ末尾を「…」にする
fn fit(font: &Font, s: &str, px: f32, max_w: f32) -> String {
    if text_width(font, s, px) <= max_w {
        return s.to_string();
    }
    let mut out: Vec<char> = s.chars().collect();
    while !out.is_empty() {
        out.pop();
        let t: String = out.iter().collect::<String>() + "…";
        if text_width(font, &t, px) <= max_w {
            return t;
        }
    }
    String::new()
}

/// 1 行を描く。`top` は行の上端、`px` は文字の大きさ
fn draw_text(b: &mut Bitmap, font: &Font, s: &str, x: usize, top: usize, px: f32) {
    let ascent = font.horizontal_line_metrics(px).map(|m| m.ascent).unwrap_or(px * 0.88);
    let baseline = top as f32 + ascent;
    let mut pen = x as f32;
    for ch in s.chars() {
        let (m, cov) = font.rasterize(ch, px);
        let gx = pen.round() as i32 + m.xmin;
        let gy = (baseline - m.height as f32 - m.ymin as f32).round() as i32;
        for yy in 0..m.height {
            for xx in 0..m.width {
                if cov[yy * m.width + xx] >= 110 {
                    let (px_, py_) = (gx + xx as i32, gy + yy as i32);
                    if px_ >= 0 && py_ >= 0 {
                        b.set(px_ as usize, py_ as usize, true);
                    }
                }
            }
        }
        pen += m.advance_width;
    }
}

/// 行の間隔（文字の大きさに対する倍率）
const LINE_GAP: f32 = 1.08;

/// 1 枚に入れられる行数
pub const MAX_LINES: usize = 4;

/// ラベルを描く（読む向き）。印刷するときは `Rotate::Cw` で回す（Q30 実機で確認済み）
pub fn render(spec: &Spec, content: &Content, font: &Font) -> Result<Bitmap> {
    let (w, h) = (spec.len_dots(), spec.head_dots);
    let mut b = Bitmap::new(w, h);
    let mut x = spec.left();
    if !content.qr.is_empty() {
        x += draw_qr(&mut b, &content.qr, spec)? + 6;
    }
    let max_w = spec.right().saturating_sub(x) as f32;
    // 行数に応じた大きさ（合計が 96−余白 に収まる）
    // 1 行目（名前）だけ少し大きく。4 行で 18 ドット ≒ 2.3mm（Q30 実機で読める大きさ）
    let sizes: &[f32] = match content.lines.len() {
        0 => &[],
        1 => &[28.0],
        2 => &[24.0, 21.0],
        3 => &[22.0, 19.0, 19.0],
        _ => &[20.0, 18.0, 18.0, 18.0],
    };
    let total: f32 = sizes.iter().map(|s| s * LINE_GAP).sum();
    let mut top = ((h as f32 - total) / 2.0).max(spec.margin as f32 - 4.0);
    for (line, px) in content.lines.iter().zip(sizes) {
        let t = fit(font, line, *px, max_w);
        draw_text(&mut b, font, &t, x, top.round() as usize, *px);
        top += px * LINE_GAP;
    }
    Ok(b)
}

/// 文字の上下の黒い部分（ベースラインからの高さ。上が正）。(上端, 下端)
fn ink_extent(font: &Font, s: &str, px: f32) -> (i32, i32) {
    let (mut top, mut bottom) = (i32::MIN, i32::MAX);
    for ch in s.chars().filter(|c| !c.is_whitespace()) {
        let m = font.metrics(ch, px);
        top = top.max(m.height as i32 + m.ymin);
        bottom = bottom.min(m.ymin);
    }
    if top == i32::MIN { (0, 0) } else { (top, bottom) }
}

/// 保管場所のラベルで、この文字数が横に入る大きさを上限にする（実機で見切れたので控えめに）
pub const BIG_CHARS: usize = 7;
/// 文字数の目安に使う文字（英大文字と数字の平均くらいの幅）
const BIG_REF: &str = "A0B1C2D";

/// 文字 1 行を上下中央に描く（保管場所のラベル用）。QR は左に。
/// 大きさは BIG_CHARS 文字が横に入るくらい。それより長い名前は入るまで小さくする
pub fn render_big(spec: &Spec, qr: &str, text: &str, font: &Font) -> Result<Bitmap> {
    let (w, h) = (spec.len_dots(), spec.head_dots);
    let mut b = Bitmap::new(w, h);
    let mut x = spec.left();
    if !qr.is_empty() {
        x += draw_qr(&mut b, qr, spec)? + 8;
    }
    // 右端と上下は余白を多めに（端は印刷位置のずれで切れやすい）
    let max_w = spec.right().saturating_sub(spec.margin + x) as f32;
    let max_h = h as i32 - 2 * (spec.margin as i32 + 8);
    const MIN: f32 = 20.0;
    let reference: String = BIG_REF.chars().cycle().take(BIG_CHARS).collect();
    let fits = |s: &str, p: f32| {
        let (t, bo) = ink_extent(font, s, p);
        text_width(font, s, p) <= max_w && t - bo <= max_h
    };
    // 目安の文字数が入る大きさ → 名前がそれより長ければさらに小さく
    let px = (MIN as i32..=72)
        .rev()
        .map(|p| p as f32)
        .find(|&p| fits(&reference, p) && fits(text, p))
        .unwrap_or(MIN);
    let t = fit(font, text, px, max_w);
    let (ink_top, ink_bottom) = ink_extent(font, &t, px);
    let baseline = (h as i32 - (ink_top - ink_bottom)) / 2 + ink_top;
    let ascent = font.horizontal_line_metrics(px).map(|m| m.ascent).unwrap_or(px * 0.88);
    let top = (baseline as f32 - ascent).round().max(0.0) as usize;
    draw_text(&mut b, font, &t, x, top, px);
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_is_alnum_uppercase() {
        assert_eq!(part_url("http://192.168.0.10:8080/", 12), "HTTP://192.168.0.10:8080/P/12");
    }

    #[test]
    fn spec_from_size() {
        assert_eq!(Spec::from_size("12x30").unwrap().len_dots(), 240);
        assert_eq!(Spec::from_size("12x40").unwrap().len_dots(), 320);
        assert!(Spec::from_size("abc").is_none());
    }

    #[test]
    fn qr_fits_in_96_dots() {
        let spec = Spec::default();
        let mut b = Bitmap::new(spec.len_dots(), 96);
        let size = draw_qr(&mut b, &part_url("http://192.168.0.10:8080", 9999), &spec).unwrap();
        // v2（25 モジュール）× 3 ドット
        assert_eq!(size, 75);
    }

    /// 描いた QR を読み戻して中身が一致すること（周りに白を足して読む）
    #[test]
    fn qr_decodes_back() {
        let spec = Spec::default();
        let url = part_url("http://192.168.0.10:8080", 4321);
        let mut b = Bitmap::new(spec.len_dots(), 96);
        draw_qr(&mut b, &url, &spec).unwrap();
        let pad = 20;
        let (w, h) = (b.w + 2 * pad, b.h + 2 * pad);
        let mut img = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| {
            let (x, y) = (x as isize - pad as isize, y as isize - pad as isize);
            if x >= 0 && y >= 0 && (x as usize) < b.w && (y as usize) < b.h && b.get(x as usize, y as usize) {
                0
            } else {
                255
            }
        });
        let grids = img.detect_grids();
        assert_eq!(grids.len(), 1);
        let (_, text) = grids[0].decode().unwrap();
        assert_eq!(text, url);
    }

    #[test]
    fn qr_too_long_is_error() {
        let spec = Spec::default();
        let mut b = Bitmap::new(240, 96);
        let long = "x".repeat(200);
        assert!(matches!(draw_qr(&mut b, &long, &spec), Err(Error::QrTooBig { .. })));
    }

    #[test]
    fn render_with_system_font() {
        let Ok(font) = find_font() else {
            eprintln!("フォントがないので省略");
            return;
        };
        let c = Content {
            qr: part_url("http://192.168.0.10:8080", 1),
            lines: vec!["抵抗".into(), "10kΩ".into(), "1/4W 炭素皮膜".into(), "#1 箱A".into()],
        };
        let b = render(&Spec::default(), &c, &font).unwrap();
        assert_eq!((b.w, b.h), (240, 96));
        // 余白（上下 4 ドット）は白
        assert!((0..b.w).all(|x| !b.get(x, 0) && !b.get(x, 95)));
        assert!(b.px.iter().filter(|p| **p).count() > 1000);
    }

    #[test]
    fn render_big_fits_seven_chars_centered() {
        let Ok(font) = find_font() else {
            eprintln!("フォントがないので省略");
            return;
        };
        let spec = Spec::from_size("12x40").unwrap();
        let draw = |name: &str| {
            let qr = location_url("http://192.168.0.10:8080", name);
            render_big(&spec, &qr, name, &font).unwrap()
        };
        // QR の右（x ≥ 96）の黒い行と列
        let rows = |b: &Bitmap| -> Vec<usize> { (0..b.h).filter(|&y| (96..b.w).any(|x| b.get(x, y))).collect() };
        let last_col = |b: &Bitmap| (0..b.w).rev().find(|&x| (0..b.h).any(|y| b.get(x, y))).unwrap();
        let (five, seven) = (draw("S_A-1"), draw("CH_B-12"));
        // 7 文字でも右端の余白（2×margin）を残して入り、5 文字と同じ大きさ
        assert!(last_col(&seven) < seven.w - 2 * spec.margin, "右端に寄りすぎ {}", last_col(&seven));
        let span = |r: &[usize]| r.last().unwrap() - r.first().unwrap();
        assert!(span(&rows(&five)).abs_diff(span(&rows(&seven))) <= 3);
        // 上下は余白を残して中央
        let r = rows(&five);
        let (top, bottom) = (r[0], five.h - 1 - r.last().unwrap());
        assert!(top >= spec.margin + 8 && bottom >= spec.margin + 8, "上下の余白 {top} {bottom}");
        assert!(top.abs_diff(bottom) <= 2, "中央でない {top} {bottom}");
        // 長い名前は小さくなって入る（QR が入らない長さなのでアプリと同じく文字だけ）
        let long = render_big(&spec, "", "とても長い保管場所の名前", &font).unwrap();
        assert!(last_col(&long) < long.w - spec.margin);
    }

    #[test]
    fn offset_keeps_qr_inside_printable_area() {
        // 調整で左へ 16 ドットずらすと、絵の左 16 ドットは印刷されない → QR はその右から
        let Ok(font) = find_font() else {
            eprintln!("フォントがないので省略");
            return;
        };
        let spec = Spec::from_size("12x40").unwrap().with_offset(-16);
        let content = Content { qr: part_url("http://192.168.0.10:8080", 1), lines: vec!["抵抗".into()] };
        let b = render(&spec, &content, &font).unwrap();
        let first = (0..b.w).find(|&x| (0..b.h).any(|y| b.get(x, y))).unwrap();
        assert_eq!(first, 8 + 16);
        // ずらしたあと（印刷される絵）でも QR は欠けない
        let dark = b.px.iter().filter(|&&p| p).count();
        assert_eq!(b.shifted(-16, 0).px.iter().filter(|&&p| p).count(), dark);
        // 右へずらすときは右端を空ける
        let r = Spec::from_size("12x40").unwrap().with_offset(8);
        assert_eq!((r.left(), r.right()), (8, 320 - 16));
    }

    #[test]
    fn location_url_is_alphanumeric() {
        let u = location_url("http://192.168.0.2:8080/", "箱A-3 b");
        assert_eq!(u, "HTTP://192.168.0.2:8080/L/%E7%AE%B1A-3%20%62");
        let ok = |c: char| c.is_ascii_digit() || c.is_ascii_uppercase() || " $%*+-./:".contains(c);
        assert!(u.chars().all(ok));
    }

    #[test]
    fn qr_modules_size() {
        let (n, m) = qr_modules("HELLO", 'L').unwrap();
        assert_eq!(n, 21);
        assert_eq!(m.len(), 21 * 21);
        assert!(m[0], "左上は位置検出パターン（黒）");
        let (n2, _) = qr_modules("HELLO", 'H').unwrap();
        assert!(n2 >= 21);
        assert!(qr_modules(&"x".repeat(5000), 'H').is_err());
    }
}
