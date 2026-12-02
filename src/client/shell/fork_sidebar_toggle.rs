use super::render::{display_width, put_text};
use super::*;

pub(super) fn reserve(detail: Rect, config: &ClientShellConfig, header_rows: u16) -> (Rect, Rect) {
    let height = config
        .sidebar_toggle_rows
        .min(u64::from(detail.height.saturating_sub(header_rows))) as u16;
    let list = Rect::new(detail.x, detail.y, detail.width, detail.height - height);
    let button = Rect::new(detail.x, list.bottom(), detail.width, height);
    (list, button)
}

fn fill(buffer: &mut Buffer, button: Rect, palette: &Palette) {
    let style = Style::default().bg(palette.surface0);
    for y in button.y..button.bottom() {
        for x in button.x..button.right() {
            if let Some(cell) = buffer.cell_mut((x, y)) {
                cell.set_symbol(" ").set_style(style);
            }
        }
    }
}

pub(super) fn render_expanded(
    buffer: &mut Buffer,
    button: Rect,
    config: &ClientShellConfig,
    hits: &mut ShellHitMap,
) {
    if button.is_empty() {
        return;
    }
    fill(buffer, button, &config.palette);
    hits.sidebar_toggle = button;

    const HIDE: &str = " « hide";
    let hide_width = display_width(HIDE);
    let style = Style::default().fg(config.palette.overlay0);
    for y in button.y..button.bottom() {
        let text = if y == button.y && button.width >= hide_width {
            HIDE
        } else if button.width > 1 {
            " «"
        } else {
            "«"
        };
        put_text(buffer, button.x, y, button.width, text, style);
    }
    if let Some(binding) = config.keybinds.keybinds.toggle_sidebar.bindings.first() {
        let width = display_width(&binding.label);
        if width <= button.width.saturating_sub(hide_width + 1) {
            put_text(
                buffer,
                button.right() - width,
                button.y,
                width,
                &binding.label,
                style,
            );
        }
    }
}

pub(super) fn render_collapsed(
    buffer: &mut Buffer,
    button: Rect,
    config: &ClientShellConfig,
    hits: &mut ShellHitMap,
) {
    if button.is_empty() {
        return;
    }
    // Reuse the compact arrow’s update-notification style and center column.
    let legacy = hits.sidebar_toggle;
    let style = buffer
        .cell((legacy.x, legacy.y))
        .map_or(Style::default().fg(config.palette.overlay0), |cell| {
            cell.style()
        })
        .bg(config.palette.surface0);
    fill(buffer, button, &config.palette);
    for y in button.y..button.bottom() {
        put_text(buffer, legacy.x, y, 1, "»", style);
    }
    hits.sidebar_toggle = Rect::new(button.x, button.y, button.width + 1, button.height);
}
