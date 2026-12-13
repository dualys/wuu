use os_terminal::{Terminal, font::BitmapFont};
use wuu::{Context, DropDownTerm, Panel, ScreenData, Status, TERMINAL, Wuu};

fn main() {
    let width_px = 800;
    let height_px = 480;
    let mut framebuffer = vec![0u32; width_px * height_px];
    // SAFETY: The buffer is aligned and remains exclusively owned and alive
    // until the terminal is removed and dropped below.
    let screen = unsafe {
        ScreenData::from_raw_parts(
            framebuffer.as_mut_ptr().cast(),
            framebuffer.len() * 4,
            width_px,
            height_px,
            width_px * 4,
        )
    }
    .expect("valid framebuffer layout");
    let terminal = Terminal::new(screen, Box::new(BitmapFont));
    *TERMINAL.lock() = Some(terminal);

    wuu::println!("WUU OS demo");
    wuu::info!("Booted with {} MiB", 256);
    wuu::success!("Framebuffer initialized");
    wuu::warning!("This demo renders offscreen");
    wuu::error!("Example error message");

    let panels = [
        Panel::new(
            "Kernel",
            "Boot complete\nMemory manager ready",
            Status::Focused,
            DropDownTerm::new("kernel"),
        ),
        Panel::new(
            "Storage",
            "Filesystem mounted",
            Status::Normal,
            DropDownTerm::new("storage"),
        ),
    ];

    let ui = Wuu::new(Context::Server { cols: 80, rows: 24 });
    ui.render_dashboard_auto("WUU OS", &panels)
        .expect("terminal is available and large enough");

    drop(TERMINAL.lock().take());
    let changed_pixels = framebuffer.iter().filter(|pixel| **pixel != 0).count();
    println!("Dashboard rendered to framebuffer ({changed_pixels} non-zero pixels).");
}
