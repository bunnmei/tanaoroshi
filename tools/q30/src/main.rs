//! Phomemo Q30 デバッグ CLI。`cargo run -p q30 -- help`

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};
use phomemo::ble::{self, Printer};
use phomemo::proto::{self, Bitmap, Media, Query, Rotate, parse_notify};
use std::io::Write;
use std::time::Duration;

#[derive(Parser)]
#[command(name = "q30", about = "Phomemo Q30 を BLE で操作するデバッグ CLI")]
struct Cli {
    /// MAC アドレスか名前の頭（省略時は Phomemo らしい最初の 1 台）
    #[arg(long, short, global = true)]
    target: Option<String>,
    /// 探す秒数
    #[arg(long, default_value_t = 10, global = true)]
    scan_secs: u64,
    /// 送受信のバイト列を表示
    #[arg(long, short = 'v', global = true)]
    trace: bool,
    /// 1 回に送るバイト数
    #[arg(long, default_value_t = 128, global = true)]
    chunk: usize,
    /// 分割ごとの待ち（ms）
    #[arg(long, default_value_t = 20, global = true)]
    chunk_delay_ms: u64,
    /// Write With Response で送る
    #[arg(long, global = true)]
    with_response: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// 周りの BLE 機器を表示（Phomemo らしいものに ★）
    Scan {
        #[arg(long)]
        all: bool,
    },
    /// 接続して GATT（サービス・キャラクタリスティック）を表示
    Services,
    /// 型番・FW・シリアル・電池などをすべて問い合わせる
    Info,
    /// 用紙・カバー・電池だけ問い合わせる
    Status,
    /// 通知を待ち受けて表示（カバーの開閉・用紙抜きを試す）
    Listen {
        #[arg(long, default_value_t = 30)]
        secs: u64,
        /// 1 秒ごとにカバー・用紙・電池を問い合わせ、変わったときだけ表示
        #[arg(long)]
        poll: bool,
    },
    /// 生のバイト列を送る（例: q30 raw "1f 11 08"）
    Raw {
        hex: Vec<String>,
        #[arg(long, default_value_t = 1000)]
        wait_ms: u64,
    },
    /// 紙送り `1B 64 n`
    Feed {
        #[arg(default_value_t = 0)]
        lines: u8,
    },
    /// 接続→切断→再接続を繰り返す
    Reconnect {
        #[arg(long, default_value_t = 3)]
        times: u32,
    },
    /// テスト柄を印刷
    PrintTest {
        #[arg(value_enum, default_value_t = Pattern::Arrow)]
        pattern: Pattern,
        #[command(flatten)]
        p: PrintOpts,
    },
    /// 画像を印刷（読む向き：横長。長辺をラベル長さに合わせて縮める）
    PrintImage {
        path: std::path::PathBuf,
        #[arg(long, default_value_t = 128)]
        threshold: u8,
        #[command(flatten)]
        p: PrintOpts,
    },
    /// パーツのラベル（左に QR、右に文字）を印刷
    PrintLabel {
        /// パーツ ID（QR は <base>/P/<id>）
        #[arg(long, default_value_t = 1)]
        id: i64,
        /// PC アプリの URL
        #[arg(long, default_value = "http://192.168.0.10:8080")]
        base: String,
        /// QR の中身を直接指定（--id/--base より優先）
        #[arg(long)]
        qr: Option<String>,
        /// 右側の文字（3 行まで。繰り返し指定）
        #[arg(long = "line")]
        lines: Vec<String>,
        /// QR の 1 モジュールの最小ドット数
        #[arg(long, default_value_t = 3)]
        min_module: usize,
        /// フォント（省略時は入っている Noto Sans CJK を探す）
        #[arg(long)]
        font: Option<String>,
        /// 印刷せず PNG に書き出す
        #[arg(long)]
        preview: Option<std::path::PathBuf>,
        /// 保管場所のラベルの形（1 行目を入るいちばん大きな文字で）。例: --big --qr <URL> --line 箱A-3
        #[arg(long)]
        big: bool,
        #[command(flatten)]
        p: PrintOpts,
    },
    /// 印刷はせず、テスト柄を PNG に書き出す（向きの確認用）
    Preview {
        out: std::path::PathBuf,
        #[arg(long, value_enum, default_value_t = Pattern::Arrow)]
        pattern: Pattern,
        #[command(flatten)]
        p: PrintOpts,
    },
}

#[derive(Args, Clone)]
struct PrintOpts {
    /// ラベルのサイズ「幅x長さ」mm（12x40 / 12x30 など）。長さを送り方向に使う
    #[arg(long, default_value = "12x40")]
    label: String,
    /// 長さ（mm）を直接指定（--label より優先）
    #[arg(long)]
    len_mm: Option<f32>,
    /// ヘッド幅（ドット）
    #[arg(long, default_value_t = 96)]
    width_dots: usize,
    /// 読む向きからヘッド向きへの回転
    #[arg(long, value_enum, default_value_t = RotArg::Cw)]
    rotate: RotArg,
    /// 濃度 1..8
    #[arg(long, default_value_t = 6)]
    density: u8,
    #[arg(long, value_enum, default_value_t = MediaArg::Gap)]
    media: MediaArg,
    #[arg(long, default_value_t = 1)]
    copies: u16,
    /// 送るバイト列を表示するだけで印刷しない
    #[arg(long)]
    dry_run: bool,
    /// 印刷位置の調整（ドット、読む向き。+ で右）。アプリの設定「印刷位置の調整」と同じ
    #[arg(long, default_value_t = 0, allow_hyphen_values = true)]
    offset_x: i32,
    /// 印刷位置の調整（ドット、読む向き。+ で下）
    #[arg(long, default_value_t = 0, allow_hyphen_values = true)]
    offset_y: i32,
    /// 濃度・用紙の後に足すコマンド（16 進。繰り返し可。例: --pre "1b 4e 0d 01"）
    #[arg(long = "pre")]
    pre: Vec<String>,
}

impl PrintOpts {
    fn len_dots(&self) -> usize {
        let len = self.len_mm.unwrap_or_else(|| {
            self.label
                .split(['x', 'X', '*'])
                .nth(1)
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(40.0)
        });
        (len * 8.0).round() as usize // 203dpi ≒ 8 ドット/mm
    }
}

#[derive(ValueEnum, Clone, Copy)]
enum RotArg {
    None,
    Cw,
    Ccw,
}
#[derive(ValueEnum, Clone, Copy)]
enum MediaArg {
    Gap,
    Continuous,
}
#[derive(ValueEnum, Clone, Copy)]
enum Pattern {
    /// 枠・右向き矢印・左上の目印・1mm 目盛り（向き・反転・寸法・端の欠け）
    Arrow,
    /// 8 ドット格子
    Grid,
    /// 1,2,3,4 ドット幅の縦縞（解像度）
    Stripes,
    /// 濃度の段階（左から 0〜100%）
    Gray,
    /// ベタ（電池・過熱の確認。短めに）
    Solid,
}

fn pattern(p: Pattern, w: usize, h: usize) -> Bitmap {
    let mut b = Bitmap::new(w, h);
    match p {
        Pattern::Arrow => {
            // 枠（1 ドット）
            for x in 0..w {
                b.set(x, 0, true);
                b.set(x, h - 1, true);
            }
            for y in 0..h {
                b.set(0, y, true);
                b.set(w - 1, y, true);
            }
            // 上辺の目盛り：1mm ごとに短、5mm ごとに長
            for mm in 0..=(w / 8) {
                let len = if mm % 5 == 0 { 12 } else { 5 };
                for y in 0..len {
                    b.set(mm * 8, y, true);
                }
            }
            // 左上の目印（正方形）と左下の小さい目印 → 上下・左右反転がわかる
            b.fill_rect(4, 16, 20, 20);
            b.fill_rect(4, h - 14, 8, 8);
            // 右向き矢印
            let cy = h / 2;
            let (x0, x1) = (w / 4, w * 3 / 4);
            b.fill_rect(x0, cy - 6, x1 - x0, 12);
            for i in 0..30usize {
                let x = x1 + i;
                let half = 30 - i;
                for y in cy.saturating_sub(half)..(cy + half).min(h) {
                    b.set(x, y, true);
                }
            }
        }
        Pattern::Grid => {
            for y in 0..h {
                for x in 0..w {
                    if x % 8 == 0 || y % 8 == 0 || x == w - 1 || y == h - 1 {
                        b.set(x, y, true);
                    }
                }
            }
        }
        Pattern::Stripes => {
            let mut x = 2;
            for width in [1usize, 2, 3, 4] {
                for _ in 0..6 {
                    b.fill_rect(x, 0, width, h);
                    x += width * 2;
                }
                x += 8;
            }
        }
        Pattern::Gray => {
            // 4x4 のディザで 0..=16 段
            const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
            for y in 0..h {
                for x in 0..w {
                    let level = (x * 17 / w) as u8;
                    if BAYER[y % 4][x % 4] < level {
                        b.set(x, y, true);
                    }
                }
            }
        }
        Pattern::Solid => b.fill_rect(0, 0, w, h),
    }
    b
}

fn load_image(path: &std::path::Path, w: usize, h: usize, threshold: u8) -> Result<Bitmap> {
    let img = image::open(path).with_context(|| format!("{} を開けません", path.display()))?;
    let img = img.resize(w as u32, h as u32, image::imageops::FilterType::Triangle).to_luma8();
    let mut b = Bitmap::new(w, h);
    // 中央に置く
    let (ox, oy) = ((w - img.width() as usize) / 2, (h - img.height() as usize) / 2);
    for (x, y, p) in img.enumerate_pixels() {
        if p.0[0] < threshold {
            b.set(ox + x as usize, oy + y as usize, true);
        }
    }
    Ok(b)
}

fn save_png(b: &Bitmap, path: &std::path::Path) -> Result<()> {
    let img = image::GrayImage::from_fn(b.w as u32, b.h as u32, |x, y| {
        image::Luma([if b.get(x as usize, y as usize) { 0 } else { 255 }])
    });
    img.save(path)?;
    Ok(())
}

fn job_for(label: &Bitmap, o: &PrintOpts) -> proto::Job {
    let rot = match o.rotate {
        RotArg::None => Rotate::None,
        RotArg::Cw => Rotate::Cw,
        RotArg::Ccw => Rotate::Ccw,
    };
    let media = match o.media {
        MediaArg::Gap => Media::Gap,
        MediaArg::Continuous => Media::Continuous,
    };
    let mut job = proto::build_job(&label.shifted(o.offset_x, o.offset_y), rot, o.density, media);
    for h in &o.pre {
        match proto::parse_hex(h) {
            Some(b) => job.preamble.push(b),
            None => eprintln!("--pre を 16 進として読めません: {h}"),
        }
    }
    job
}

async fn open(cli: &Cli) -> Result<Printer> {
    eprintln!("探しています…（{} 秒まで）", cli.scan_secs);
    let f = ble::find(cli.target.as_deref(), cli.scan_secs).await?;
    eprintln!(
        "見つかった: {} [{}] RSSI {:?}",
        f.name.as_deref().unwrap_or("(名前なし)"),
        f.address,
        f.rssi
    );
    let mut p = Printer::connect(&f).await?;
    p.trace = cli.trace;
    p.opts.chunk = cli.chunk;
    p.opts.chunk_delay = Duration::from_millis(cli.chunk_delay_ms);
    p.opts.with_response = cli.with_response;
    eprintln!("接続しました");
    Ok(p)
}

fn show(v: &[Vec<u8>]) {
    if v.is_empty() {
        println!("  （応答なし）");
    }
    for m in v {
        println!("  {}  → {:?}", proto::hex(m), parse_notify(m));
    }
}

async fn print_bitmap(cli: &Cli, label: &Bitmap, o: &PrintOpts) -> Result<()> {
    let job = job_for(label, o);
    println!(
        "ラベル {}×{} ドット → ヘッダ {} / 画像 {} バイト × {} 枚",
        label.w,
        label.h,
        proto::hex(&job.header),
        job.raster.len(),
        o.copies
    );
    for pre in &job.preamble {
        println!("  前置き {}", proto::hex(pre));
    }
    println!("  終わり {}", proto::hex(&job.end));
    if o.dry_run {
        return Ok(());
    }
    let mut p = open(cli).await?;
    let t = std::time::Instant::now();
    let res = p
        .print(&job, o.copies, |d, t| {
            eprint!("\r  送信 {d}/{t} バイト");
            std::io::stderr().flush().ok();
        })
        .await;
    eprintln!();
    let after = p.collect(Duration::from_millis(1500)).await;
    println!("印刷後の通知:");
    show(&after);
    p.disconnect().await.ok();
    res?;
    println!("完了（{:.1} 秒）", t.elapsed().as_secs_f32());
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::init();
    let cli = Cli::parse();
    match &cli.cmd {
        Cmd::Scan { all } => {
            let list = ble::scan(cli.scan_secs).await?;
            for f in &list {
                let star = f.looks_like_phomemo();
                if *all || star || f.name.is_some() {
                    println!(
                        "{} {:<20} {}  RSSI {:>4}  {}",
                        if star { "★" } else { " " },
                        f.name.as_deref().unwrap_or("-"),
                        f.address,
                        f.rssi.map(|r| r.to_string()).unwrap_or("-".into()),
                        f.services.iter().map(|u| u.to_string()[4..8].to_string()).collect::<Vec<_>>().join(",")
                    );
                }
            }
            if !list.iter().any(|f| f.looks_like_phomemo()) {
                eprintln!("Phomemo らしい機器はありません。電源とスマホ側の接続（BLE は 1 台まで）を確認してください。");
            }
        }
        Cmd::Services => {
            let mut p = open(&cli).await?;
            for c in p.characteristics() {
                println!("service {}  char {}  {}", c.service, c.uuid, c.props);
            }
            p.disconnect().await.ok();
        }
        Cmd::Info | Cmd::Status => {
            let mut p = open(&cli).await?;
            let qs: Vec<Query> = if matches!(cli.cmd, Cmd::Info) {
                Query::ALL.to_vec()
            } else {
                vec![Query::Battery, Query::Paper, Query::Cover]
            };
            for q in qs {
                println!("{q:?} ({})", proto::hex(&q.bytes()));
                show(&p.query(q, Duration::from_millis(800)).await?);
            }
            p.disconnect().await.ok();
        }
        Cmd::Listen { secs, poll } => {
            let mut p = open(&cli).await?;
            println!("{secs} 秒待ち受けます。カバーを開け閉めしたり、用紙を抜いたりしてください。");
            let start = std::time::Instant::now();
            let deadline = start + Duration::from_secs(*secs);
            let mut last: std::collections::HashMap<u8, Vec<u8>> = Default::default();
            let mut tick = u64::MAX;
            while std::time::Instant::now() < deadline {
                if *poll {
                    let t = start.elapsed().as_secs_f32();
                    let mut state = Vec::new();
                    for q in [Query::Cover, Query::Paper, Query::Battery] {
                        let msgs = p.query(q, Duration::from_millis(300)).await?;
                        let mut got = false;
                        for m in msgs {
                            if m == [0x01, 0x01] {
                                continue; // 確認応答
                            }
                            let expected = match q {
                                Query::Cover => 0x05,
                                Query::Paper => 0x06,
                                _ => 0x04,
                            };
                            if m.len() >= 3 && m[0] == 0x1A && m[1] == expected && !got {
                                got = true;
                                state.push(format!("{q:?}={:02X}", m[2]));
                                if last.get(&m[1]) != Some(&m) {
                                    println!("[{t:5.1}s] 変化 {q:?}: {}  → {:?}", proto::hex(&m), parse_notify(&m));
                                    last.insert(m[1], m);
                                }
                            } else {
                                // 問い合わせと関係ない通知（プリンタが自分から送ったもの）
                                println!("[{t:5.1}s] 通知 {}  → {:?}", proto::hex(&m), parse_notify(&m));
                            }
                        }
                        if !got {
                            state.push(format!("{q:?}=応答なし"));
                        }
                    }
                    if (t as u64) / 5 != tick {
                        tick = (t as u64) / 5;
                        println!("[{t:5.1}s] 現在 {}", state.join("  "));
                    }
                    std::io::stdout().flush().ok();
                    if !p.is_connected().await {
                        bail!("接続が切れました");
                    }
                    continue;
                }
                let v = p.collect(Duration::from_millis(500)).await;
                show_if_any(&v);
                if !p.is_connected().await {
                    bail!("接続が切れました");
                }
            }
            p.disconnect().await.ok();
        }
        Cmd::Raw { hex, wait_ms } => {
            let data = proto::parse_hex(&hex.join(" ")).context("16 進数として読めません")?;
            let mut p = open(&cli).await?;
            println!("送信 {}", proto::hex(&data));
            p.send(&data).await?;
            show(&p.collect(Duration::from_millis(*wait_ms)).await);
            p.disconnect().await.ok();
        }
        Cmd::Feed { lines } => {
            let mut p = open(&cli).await?;
            p.send(&[0x1B, 0x64, *lines]).await?;
            show(&p.collect(Duration::from_millis(1000)).await);
            p.disconnect().await.ok();
        }
        Cmd::Reconnect { times } => {
            for i in 1..=*times {
                let t = std::time::Instant::now();
                let mut p = open(&cli).await?;
                let v = p.query(Query::Battery, Duration::from_millis(800)).await?;
                println!("{i} 回目: 接続 {:.1} 秒", t.elapsed().as_secs_f32());
                show(&v);
                p.disconnect().await?;
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
        Cmd::PrintTest { pattern: pat, p: o } => {
            let label = pattern(*pat, o.len_dots(), o.width_dots);
            print_bitmap(&cli, &label, o).await?;
        }
        Cmd::PrintImage { path, threshold, p: o } => {
            let label = load_image(path, o.len_dots(), o.width_dots, *threshold)?;
            print_bitmap(&cli, &label, o).await?;
        }
        Cmd::PrintLabel { id, base, qr, lines, min_module, font, preview, big, p: o } => {
            let f = match font {
                Some(path) => label::load_font(path, label::DEFAULT_FONT_INDEX)?,
                None => label::find_font()?,
            };
            let spec = label::Spec {
                len_mm: o.len_dots() as f32 / 8.0,
                head_dots: o.width_dots,
                min_module: *min_module,
                ..Default::default()
            }
            .with_offset(o.offset_x);
            let content = label::Content {
                qr: qr.clone().unwrap_or_else(|| label::part_url(base, *id)),
                lines: if lines.is_empty() { vec![format!("#{id}")] } else { lines.clone() },
            };
            println!("QR: {}", content.qr);
            let img = if *big {
                label::render_big(&spec, &content.qr, content.lines.first().map_or("", |s| s.as_str()), &f)?
            } else {
                label::render(&spec, &content, &f)?
            };
            if let Some(out) = preview {
                save_png(&img, out)?;
                println!("{} に書き出しました（{}×{}）", out.display(), img.w, img.h);
            } else {
                print_bitmap(&cli, &img, o).await?;
            }
        }
        Cmd::Preview { pattern: pat, out, p: o } => {
            let label = pattern(*pat, o.len_dots(), o.width_dots);
            save_png(&label, out)?;
            println!("{} に書き出しました（{}×{}）", out.display(), label.w, label.h);
        }
    }
    Ok(())
}

fn show_if_any(v: &[Vec<u8>]) {
    if !v.is_empty() {
        show(v);
    }
}
