#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Fedora + Wayland で WebKitGTK の DMA-BUF レンダラが落ちることがある（ocr-mock と同じ対策）
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        // 安全：まだ他のスレッドは動いていない
        unsafe { std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1") };
    }
    tanaoroshi_lib::run()
}
