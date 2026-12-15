//! ラベル：パーツ・保管場所のラベル、ラベル作成画面の画像、印刷位置の調整

use super::*;

/// 設定の調整をかけて、印刷ジョブにする
pub fn job_for(st: &AppState, bmp: &phomemo::Bitmap) -> proto::Job {
    let s = load_settings(&st.db());
    proto::build_job(&bmp.shifted(s.offset_x, s.offset_y), Rotate::Cw, 6, Media::Gap)
}

/// 位置合わせ用の絵：ラベルの外周の線、1 mm ごとの目盛り（5 mm ごとに長く）、真ん中の十字
pub fn calibration_bitmap(len_dots: usize) -> phomemo::Bitmap {
    let (w, h) = (len_dots, 96usize);
    let mut b = phomemo::Bitmap::new(w, h);
    // 外周（1 ドット）
    b.fill_rect(0, 0, w, 1);
    b.fill_rect(0, h - 1, w, 1);
    b.fill_rect(0, 0, 1, h);
    b.fill_rect(w - 1, 0, 1, h);
    // 目盛り：上下の辺は 1 mm ごと、左右の辺も 1 mm ごと
    for x in (8..w).step_by(8) {
        let l = if x % 40 == 0 { 16 } else { 6 };
        b.fill_rect(x, 0, 1, l);
        b.fill_rect(x, h - l, 1, l);
    }
    for y in (8..h).step_by(8) {
        let l = if y % 40 == 0 { 16 } else { 6 };
        b.fill_rect(0, y, l, 1);
        b.fill_rect(w - l, y, l, 1);
    }
    // 真ん中の十字（2 ドット）
    let (cx, cy) = (w / 2, h / 2);
    b.fill_rect(cx.saturating_sub(12), cy - 1, 24, 2);
    b.fill_rect(cx - 1, cy.saturating_sub(12), 2, 24);
    // 始まり側の目印（左上の三角）：どちらから出てきたかわかるように
    for i in 0..12 {
        b.fill_rect(2, 2 + i, 12 - i, 1);
    }
    b
}

#[tauri::command]
pub async fn print_calibration(app: AppHandle, st: State<'_, AppState>) -> CmdResult<usize> {
    let size = load_settings(&st.db()).label_size;
    let spec = label::Spec::from_size(&size).unwrap_or_default();
    let job = job_for(&st, &calibration_bitmap(spec.len_dots()));
    run_jobs(&app, &st, vec![(0, job)], 1).await
}

/// パーツ → ラベルの内容（名前 / 値 / パッケージ / #ID 場所。最大 4 行）
/// 名前・値は空なら詰める。パッケージは空でも行を残す（空白にして、行が減って中央に寄るのを防ぐ）
pub fn label_content(p: &Part, base_url: &str) -> label::Content {
    let mut lines: Vec<String> = [&p.name, &p.value]
        .into_iter()
        .filter(|s| !s.trim().is_empty())
        .cloned()
        .collect();
    lines.push(p.package.trim().to_string());
    lines.push(format!("#{} {}", p.id, p.location).trim().to_string());
    lines.truncate(label::MAX_LINES);
    label::Content { qr: label::part_url(base_url, p.id), lines }
}

pub fn render_label(st: &AppState, id: i64) -> CmdResult<(phomemo::Bitmap, String)> {
    let (part, settings) = {
        let db = st.db();
        (db.get(id).map_err(err)?, load_settings(&db))
    };
    let spec = label::Spec::from_size(&settings.label_size).unwrap_or_default().with_offset(settings.offset_x);
    let content = label_content(&part, &settings.base_url);
    let bmp = label::render(&spec, &content, st.font()?).map_err(err)?;
    Ok((bmp, content.qr))
}

/// 保管場所のラベル（QR はその場所のパーツ一覧。名前が長くて QR が入らなければ文字だけ）
/// len_mm はラベルの長さ（None なら設定のラベルサイズ）。長いほど文字が大きくなる
pub fn render_location(st: &AppState, name: &str, len_mm: Option<u32>) -> CmdResult<(phomemo::Bitmap, String)> {
    let settings = load_settings(&st.db());
    let size = match len_mm {
        Some(l) => format!("12x{}", l.clamp(20, 100)),
        None => settings.label_size.clone(),
    };
    let spec = label::Spec::from_size(&size).unwrap_or_default().with_offset(settings.offset_x);
    let font = st.font()?;
    let qr = label::location_url(&settings.base_url, name);
    match label::render_big(&spec, &qr, name, font) {
        Ok(b) => Ok((b, qr)),
        Err(label::Error::QrTooBig { .. }) => Ok((label::render_big(&spec, "", name, font).map_err(err)?, String::new())),
        Err(e) => Err(err(e)),
    }
}

#[tauri::command]
pub async fn location_preview(st: State<'_, AppState>, name: String, len_mm: Option<u32>) -> CmdResult<Preview> {
    render_location(&st, &name, len_mm).map(Preview::from)
}

#[tauri::command]
pub async fn print_location_labels(
    app: AppHandle,
    st: State<'_, AppState>,
    names: Vec<String>,
    copies: u16,
    len_mm: Option<u32>,
) -> CmdResult<usize> {
    let jobs = names.iter().map(|n| Ok((0, job_for(&st, &render_location(&st, n, len_mm)?.0)))).collect::<CmdResult<_>>()?;
    run_jobs(&app, &st, jobs, copies).await
}

#[derive(Serialize)]
pub struct Preview {
    w: usize,
    h: usize,
    /// 1 行 ceil(w/8) バイト、MSB が左、1＝黒
    bits: Vec<u8>,
    qr: String,
}

impl From<(phomemo::Bitmap, String)> for Preview {
    fn from((bmp, qr): (phomemo::Bitmap, String)) -> Self {
        let (_, bits) = bmp.pack();
        Preview { w: bmp.w, h: bmp.h, bits, qr }
    }
}

#[tauri::command]
pub async fn label_preview(st: State<'_, AppState>, id: i64) -> CmdResult<Preview> {
    render_label(&st, id).map(Preview::from)
}

#[tauri::command]
pub async fn print_labels(app: AppHandle, st: State<'_, AppState>, ids: Vec<i64>, copies: u16) -> CmdResult<usize> {
    // 先に全部描いておく（途中で描けないものがあれば印刷前に止める）
    let jobs = ids.iter().map(|&id| Ok((id, job_for(&st, &render_label(&st, id)?.0)))).collect::<CmdResult<_>>()?;
    run_jobs(&app, &st, jobs, copies).await
}

#[derive(Serialize)]
pub struct QrMatrix {
    size: usize,
    /// size×size、行ごと、1＝黒
    modules: Vec<u8>,
}

#[tauri::command]
pub fn qr_matrix(text: String, ec: String) -> CmdResult<QrMatrix> {
    if text.is_empty() {
        return Err("QR の中身が空です".into());
    }
    let (size, m) = label::qr_modules(&text, ec.chars().next().unwrap_or('M')).map_err(err)?;
    Ok(QrMatrix { size, modules: m.into_iter().map(u8::from).collect() })
}

/// 画面で作った 1bit 画像（読む向き、h はヘッド幅 96 ドット）を bits（1 行 ceil(w/8) バイト、MSB が左、1＝黒）から作る
pub fn bitmap_from_packed(w: usize, h: usize, bits: &[u8]) -> CmdResult<phomemo::Bitmap> {
    if h != 96 {
        return Err(format!("高さは 96 ドットにしてください（{h}）"));
    }
    if !(8..=8 * 200).contains(&w) {
        return Err(format!("長さは 1〜200 mm にしてください（{w} ドット）"));
    }
    let wb = w.div_ceil(8);
    if bits.len() != wb * h {
        return Err(format!("画像の大きさが合いません（{} バイト、{} バイトのはず）", bits.len(), wb * h));
    }
    let mut b = phomemo::Bitmap::new(w, h);
    for y in 0..h {
        for x in 0..w {
            if bits[y * wb + x / 8] & (0x80 >> (x % 8)) != 0 {
                b.set(x, y, true);
            }
        }
    }
    Ok(b)
}

#[tauri::command]
pub async fn print_bitmap(
    app: AppHandle,
    st: State<'_, AppState>,
    w: usize,
    h: usize,
    bits: Vec<u8>,
    copies: u16,
) -> CmdResult<usize> {
    let bmp = bitmap_from_packed(w, h, &bits)?;
    if !bmp.px.iter().any(|&p| p) {
        return Err("何も描かれていません".into());
    }
    let job = job_for(&st, &bmp);
    run_jobs(&app, &st, vec![(0, job)], copies).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use inventory::PartInput;

    #[test]
    fn calibration_has_border_and_center() {
        let b = calibration_bitmap(240);
        assert!(b.get(0, 0) && b.get(239, 95) && b.get(120, 48));
        assert!(b.get(16, 5) && !b.get(16, 7), "1 mm の目盛りは 6 ドット");
        assert!(b.get(40, 15), "5 mm の目盛りは長い");
    }

    #[test]
    fn packed_bitmap_roundtrip() {
        let mut b = phomemo::Bitmap::new(240, 96);
        b.set(0, 0, true);
        b.set(239, 95, true);
        b.fill_rect(10, 20, 9, 3);
        let (_, bits) = b.pack();
        assert_eq!(bitmap_from_packed(240, 96, &bits).unwrap(), b);
        assert!(bitmap_from_packed(240, 95, &bits).is_err());
        assert!(bitmap_from_packed(240, 96, &bits[1..]).is_err());
    }

    #[test]
    fn label_lines_from_part() {
        let mut db = Db::open_in_memory().unwrap();
        let p = db
            .create(&PartInput {
                name: "NE555".into(),
                value: "タイマー".into(),
                package: "DIP-8".into(),
                location: "箱B-1".into(),
                ..Default::default()
            })
            .unwrap();
        let c = label_content(&p, "http://192.168.0.10:8080");
        assert_eq!(c.qr, "HTTP://192.168.0.10:8080/P/1");
        assert_eq!(c.lines, vec!["NE555", "タイマー", "DIP-8", "#1 箱B-1"]);
        let p2 = db.create(&PartInput { name: "x".into(), ..Default::default() }).unwrap();
        assert_eq!(label_content(&p2, "http://h").lines, vec!["x", "", "#2"]);
        // パッケージだけ空：その行は空白のまま 4 行
        let p3 = db.create(&PartInput { name: "左＋右".into(), value: "JoyCon".into(), ..Default::default() }).unwrap();
        assert_eq!(label_content(&p3, "http://h").lines, vec!["左＋右", "JoyCon", "", "#3"]);
    }
}
