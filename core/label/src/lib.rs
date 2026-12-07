//! Q30 用のラベル画像（読む向き：横＝ラベルの長さ、縦＝ヘッド幅 96 ドット）を作る。
//! 左に QR、右に文字を最大 3 行。203dpi ≒ 8 ドット/mm。

use phomemo::Bitmap;
use qrcode::{EcLevel, QrCode};

pub use fontdue::Font;

/// Fedora の google-noto-sans-cjk-fonts（Bold）
pub const DEFAULT_FONT: &str = "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Bold.ttc";
/// TTC の中の日本語（JP）の番号
pub const DEFAULT_FONT_INDEX: u32 = 0;

/// 探すフォント（上から順）。どれも Noto Sans CJK の TTC で、0 番が JP
pub const FONT_CANDIDATES: &[&str] = &[
    DEFAULT_FONT,                                                      // Fedora
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc",             // Debian / Ubuntu（fonts-noto-cjk）
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Bold.ttc",                  // Arch（noto-fonts-cjk）
    "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
];

/// 入っている日本語フォントを探して読む
pub fn find_font() -> Result<Font> {
    for path in FONT_CANDIDATES {
        if std::path::Path::new(path).exists() {
            return load_font(path, DEFAULT_FONT_INDEX);
        }
    }
    Err(Error::Font(
        "Noto Sans CJK が見つかりません（Fedora: google-noto-sans-cjk-fonts / Debian・Ubuntu: fonts-noto-cjk）".into(),
    ))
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
}

impl Default for Spec {
    fn default() -> Self {
        Spec { len_mm: 30.0, head_dots: 96, margin: 8, min_module: 3 }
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
    let x0 = spec.margin;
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
    let mut x = spec.margin;
    if !content.qr.is_empty() {
        x += draw_qr(&mut b, &content.qr, spec)? + 6;
    }
    let max_w = (w - spec.margin).saturating_sub(x) as f32;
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
}
