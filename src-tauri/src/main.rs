#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Fedora + Wayland で WebKitGTK の DMA-BUF レンダラが落ちることがある（ocr-mock と同じ対策）
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        // 安全：まだ他のスレッドは動いていない
        unsafe { std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1") };
    }
    // Wayland で GTK の入力モジュールに fcitx / ibus を使うと、WebKitGTK で変換中の文字が見えず、
    // 「＿」なども打てない。Wayland の text-input（GTK 内蔵の wayland モジュール）経由にする
    #[cfg(target_os = "linux")]
    if std::env::var_os("WAYLAND_DISPLAY").is_some()
        && std::env::var_os("TANAOROSHI_KEEP_IM").is_none()
        && matches!(std::env::var("GTK_IM_MODULE").as_deref(), Ok("fcitx" | "fcitx5" | "ibus"))
    {
        // 安全：まだ他のスレッドは動いていない
        unsafe { std::env::set_var("GTK_IM_MODULE", "wayland") };
    }
    tanaoroshi_lib::run()
}
