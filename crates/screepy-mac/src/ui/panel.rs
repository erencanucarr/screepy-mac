use gpui::{
    Bounds, DisplayId, Pixels, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions,
};

pub fn overlay_options(display: DisplayId, bounds: Bounds<Pixels>, focus: bool) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id: Some(display),
        titlebar: None,
        window_background: WindowBackgroundAppearance::Transparent,
        focus,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    }
}
