//! Drawing on the screens, from the original's sheets.
use mod_api::{ClientHost, DrawContext, Screen};

use crate::rules::{bar, fe};

const LABEL: u32 = 0xFF40_4040;
const SPRITES: &str = "machine_sprites";
pub const SIZE: [f32; 2] = [176.0, 166.0];
/// The size of an energy meter's inside.
const METER: [f32; 2] = [16.0, 52.0];

pub fn screen(slots: Vec<Option<[f32; 2]>>) -> Screen {
    Screen {
        width: SIZE[0],
        height: SIZE[1],
        slots,
        inventory_x: 8.0,
        inventory_y: 84.0,
        own_labels: true,
        own_background: true,
        ..Screen::default()
    }
}

/// Whether `at` is on the box at `place` of `size`.
pub fn over(at: [f32; 2], place: [f32; 2], size: [f32; 2]) -> bool {
    (0..2).all(|axis| (0.0..size[axis]).contains(&(at[axis] - place[axis])))
}

/// Part `from` (x, y, width, height) of a sheet, at `at` on the screen.
fn blit(draw: &mut dyn DrawContext, origin: [f32; 2], sheet: &str, from: [f32; 4], at: [f32; 2]) {
    let [_, _, width, height] = from;
    if width > 0.0 && height > 0.0 {
        let to = [origin[0] + at[0], origin[1] + at[1], width, height];
        draw.sprite(&crate::id(sheet), from, to, None);
    }
}

pub fn label(draw: &mut dyn DrawContext, origin: [f32; 2], text: &str, at: [f32; 2]) {
    draw.text(text, [origin[0] + at[0], origin[1] + at[1]], LABEL, false);
}

/// The background with the block's name in the middle, and the inventory's.
pub fn background(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    origin: [f32; 2],
    sheet: &str,
    block: &str,
) {
    blit(draw, origin, sheet, [0.0, 0.0, SIZE[0], SIZE[1]], [0.0; 2]);
    let name = tr(host, &format!("container.energizedpower.{block}"));
    let middle = ((SIZE[0] - draw.text_width(&name)) / 2.0).floor();
    label(draw, origin, &name, [middle, 6.0]);
    label(draw, origin, &tr(host, "container.inventory"), [8.0, 72.0]);
}

pub fn meter(draw: &mut dyn DrawContext, origin: [f32; 2], at: [f32; 2], now: i32, full: i32) {
    let filled = bar(now, full, METER[1] as i32);
    let top = METER[1] - filled;
    blit(
        draw,
        origin,
        SPRITES,
        [0.0, top, METER[0], filled],
        [at[0], at[1] + top],
    );
}

pub fn meter_line(
    host: &dyn ClientHost,
    at: [f32; 2],
    place: [f32; 2],
    now: i32,
    full: i32,
) -> Option<String> {
    over(at, place, METER).then(|| tip(host, "energy_meter.content.txt", &[&fe(now), &fe(full)]))
}

/// Flames that burn down with `now` of `full`.
pub fn flames(draw: &mut dyn DrawContext, origin: [f32; 2], at: [f32; 2], now: i32, full: i32) {
    if now > 0 {
        let high = bar(now, full.max(now), 14).max(1.0);
        let top = 14.0 - high;
        blit(
            draw,
            origin,
            SPRITES,
            [0.0, 121.0 + top, 14.0, high],
            [at[0], at[1] + top],
        );
    }
}

pub fn arrow(draw: &mut dyn DrawContext, origin: [f32; 2], at: [f32; 2], now: i32, full: i32) {
    blit(
        draw,
        origin,
        SPRITES,
        [0.0, 58.0, bar(now, full, 24), 17.0],
        at,
    );
}

pub fn tick_mark(draw: &mut dyn DrawContext, origin: [f32; 2], at: [f32; 2]) {
    blit(draw, origin, SPRITES, [0.0, 139.0, 11.0, 11.0], at);
}

pub fn tr(host: &dyn ClientHost, key: &str) -> String {
    host.translate(key).unwrap_or_else(|| key.into())
}

/// One of the mod's tooltips with its `%s` filled in.
pub fn tip(host: &dyn ClientHost, key: &str, words: &[&str]) -> String {
    let text = tr(host, &format!("tooltip.energizedpower.{key}"));
    words
        .iter()
        .fold(text, |text, word| text.replacen("%s", word, 1))
}
