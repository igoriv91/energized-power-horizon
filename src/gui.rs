//! Drawing on the screens, from the original's sheets.
use std::sync::{Mutex, PoisonError};

use crate::nbt::Compound;
use mod_api::{ClientHost, DrawContext, Identifier, ItemStack, Screen};

use crate::rules::{bar, fe};
use crate::works::Sheet;

pub const LABEL: u32 = 0xFF40_4040;
const SPRITES: &str = "machine_sprites";
pub const SIZE: [f32; 2] = [176.0, 166.0];
const WHITE: u32 = 0xFFFF_FFFF;
const GHOST: u32 = 0x60FF_FFFF;
/// The size of an energy meter's inside.
pub const METER: [f32; 2] = [16.0, 52.0];

/// The numbers of the buttons a press on a list sends to the server.
pub mod button {
    /// A press the server has nothing to do for.
    pub const NOTHING: i32 = 99;
    const FILL: i32 = 100;
    const FILL_ALL: i32 = 20_000;

    /// Lays out recipe `nth`, once or as often as it goes.
    pub fn fill(nth: usize, all: bool) -> i32 {
        let first = if all { FILL_ALL } else { FILL };
        i32::try_from(nth)
            .ok()
            .filter(|&nth| nth < FILL_ALL - FILL)
            .map_or(NOTHING, |nth| first + nth)
    }

    /// The recipe such a button is of, and how many times to lay it out at most.
    pub fn filled(id: i32) -> Option<(usize, u32)> {
        let (first, sets) = if id >= FILL_ALL {
            (FILL_ALL, 64)
        } else {
            (FILL, 1)
        };
        Some((usize::try_from(id - first).ok()?, sets))
    }

    #[cfg(test)]
    #[test]
    fn buttons_come_back_as_their_recipe() {
        for nth in [0, 160, 19_899] {
            assert_eq!(filled(fill(nth, false)), Some((nth, 1)));
            assert_eq!(filled(fill(nth, true)), Some((nth, 64)));
        }
        assert_eq!([filled(NOTHING), filled(-5)], [None, None]);
        assert_eq!(fill(20_000, false), NOTHING);
    }
}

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

/// A sheet of any size, with the block's name in the middle and the inventory's.
pub fn sheet(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    origin: [f32; 2],
    sheet: Sheet,
    block: &str,
) {
    let title = format!("container.energizedpower.{block}");
    titled(host, draw, origin, sheet, &title);
}

/// A sheet with the text of this lang key in the middle.
pub fn titled(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    origin: [f32; 2],
    sheet: Sheet,
    title: &str,
) {
    let [width, height] = sheet.size;
    blit(
        draw,
        origin,
        sheet.name,
        [0.0, 0.0, width, height],
        [0.0; 2],
    );
    let name = tr(host, title);
    let middle = ((width - draw.text_width(&name)) / 2.0).floor();
    label(draw, origin, &name, [middle, 6.0]);
    let [x, y] = sheet.inventory;
    label(
        draw,
        origin,
        &tr(host, "container.inventory"),
        [x, y - 12.0],
    );
}

/// The background with the block's name in the middle, and the inventory's.
pub fn background(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    origin: [f32; 2],
    sheet: &'static str,
    block: &str,
) {
    let sheet = Sheet {
        name: sheet,
        size: SIZE,
        inventory: [8.0, 84.0],
    };
    self::sheet(host, draw, origin, sheet, block);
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

pub fn fluid_in(
    draw: &mut dyn DrawContext,
    origin: [f32; 2],
    [x, y, width, height]: [f32; 4],
    fluid: Option<&str>,
    amount: i32,
    room: i32,
) {
    let filled = bar(amount, room, height as i32);
    let Some(fluid) = fluid.filter(|_| filled > 0.0) else {
        return;
    };
    let [left, bottom] = [origin[0] + x, origin[1] + y + height];
    // Squares from the bottom up, smaller ones for what is left at the top: nothing cuts them off.
    let (mut up, mut size) = (0.0, 16.0);
    while up < filled {
        if up + size > filled {
            size /= 2.0;
            continue;
        }
        up += size;
        let mut along = 0.0;
        while along < width {
            draw.fluid(fluid, [left + along, bottom - up], size);
            along += size;
        }
    }
}

const BLACK: u32 = 0xFF00_0000;
const LIGHT: u32 = 0xFFFF_FFFF;
const DARK: u32 = 0xFF55_5555;
const FACE: u32 = 0xFFC6_C6C6;

/// An empty window like the game's.
pub fn board(draw: &mut dyn DrawContext, [x, y]: [f32; 2], [width, height]: [f32; 2]) {
    draw.fill([x, y, width, height], BLACK);
    draw.fill([x + 1.0, y + 1.0, width - 2.0, height - 2.0], LIGHT);
    draw.fill([x + 2.0, y + 2.0, width - 3.0, height - 3.0], DARK);
    draw.fill([x + 2.0, y + 2.0, width - 4.0, height - 4.0], FACE);
}

/// The sunken frame of an item slot whose item is drawn at `at`.
pub fn cell(draw: &mut dyn DrawContext, origin: [f32; 2], at: [f32; 2]) {
    framed(draw, origin, at, [0xFF37_3737, LIGHT, 0xFF8B_8B8B]);
}

/// The same as a button.
pub fn raised(draw: &mut dyn DrawContext, origin: [f32; 2], at: [f32; 2]) {
    framed(draw, origin, at, [LIGHT, DARK, 0xFFA8_A8A8]);
}

fn framed(
    draw: &mut dyn DrawContext,
    origin: [f32; 2],
    at: [f32; 2],
    [upper, lower, face]: [u32; 3],
) {
    let [x, y] = [origin[0] + at[0] - 1.0, origin[1] + at[1] - 1.0];
    draw.fill([x, y, 18.0, 18.0], lower);
    draw.fill([x, y, 17.0, 17.0], upper);
    draw.fill([x + 1.0, y + 1.0, 16.0, 16.0], face);
}

pub fn stack(host: &dyn ClientHost, id: &str) -> Option<ItemStack> {
    let id = Identifier::parse(id).ok()?;
    Some(ItemStack::of(host.item_key(&id)?))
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

/// How a machine's screen shows its progress.
#[derive(Clone, Copy)]
pub enum Gauge {
    Arrow([f32; 2]),
    /// The lower half of the arrow, under the mold.
    HalfArrow([f32; 2]),
    Wedge([f32; 2]),
    /// Darker, on the assembling machine's own ground.
    Dark([f32; 2]),
    Down([f32; 2]),
    /// The energizer's coils light up with its arrow.
    Wheel,
    /// Drops from both sides of the solidifier.
    Drops,
    /// The block the transposer fills or empties.
    Square([f32; 2]),
    /// The filtration plant's two pipes.
    Bars,
}

impl Gauge {
    pub fn draw(self, draw: &mut dyn DrawContext, origin: [f32; 2], now: i32, full: i32) {
        let wide = bar(now, full, 24);
        let (from, at) = match self {
            Self::Arrow(at) => return arrow(draw, origin, at, now, full),
            Self::HalfArrow(at) => ([0.0, 66.0, wide, 9.0], at),
            Self::Wedge(at) => ([17.0, 79.0, wide, 23.0], at),
            Self::Dark(at) => ([24.0, 58.0, wide, 17.0], at),
            Self::Down(at) => ([0.0, 79.0, 12.0, bar(now, full, 17)], at),
            Self::Wheel => {
                if now > 0 {
                    blit(
                        draw,
                        origin,
                        SPRITES,
                        [96.0, 58.0, 50.0, 50.0],
                        [31.0, 18.0],
                    );
                }
                return arrow(draw, origin, [89.0, 34.0], now, full);
            }
            Self::Drops => {
                let wide = bar(now, full, 20);
                blit(
                    draw,
                    origin,
                    SPRITES,
                    [72.0, 58.0, wide, 14.0],
                    [69.0, 45.0],
                );
                let from = [92.0 - wide, 72.0, wide, 14.0];
                return blit(draw, origin, SPRITES, from, [143.0 - wide, 45.0]);
            }
            Self::Square(at) => ([72.0, 58.0, bar(now, full, 20), 14.0], at),
            Self::Bars => {
                let from = [0.0, 108.0, bar(now, full, 78), 9.0];
                blit(draw, origin, SPRITES, from, [67.0, 34.0]);
                return blit(draw, origin, SPRITES, from, [67.0, 61.0]);
            }
        };
        blit(draw, origin, SPRITES, from, at);
    }
}

pub fn item(draw: &mut dyn DrawContext, origin: [f32; 2], stack: &ItemStack, at: [f32; 2]) {
    let count = (stack.count() > 1).then(|| stack.count().to_string());
    let at = [origin[0] + at[0], origin[1] + at[1]];
    draw.gui_draw_item_tinted(stack, at, Some(count.as_deref().unwrap_or("")), WHITE);
}

pub fn ghost(draw: &mut dyn DrawContext, origin: [f32; 2], stack: &ItemStack, at: [f32; 2]) {
    let at = [origin[0] + at[0], origin[1] + at[1]];
    draw.gui_draw_item_tinted(stack, at, Some(""), GHOST);
}

pub fn tick_mark(draw: &mut dyn DrawContext, origin: [f32; 2], at: [f32; 2]) {
    blit(draw, origin, SPRITES, [0.0, 139.0, 11.0, 11.0], at);
}

/// The block whose screen was drawn last: a tooltip is not told which it is for.
static SEEN: Mutex<Option<[i32; 3]>> = Mutex::new(None);

pub fn see(pos: Option<[i32; 3]>) {
    *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = pos;
}

pub fn seen() -> Option<[i32; 3]> {
    *SEEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The data of a block this player's game knows.
pub fn known(host: &dyn ClientHost, pos: Option<[i32; 3]>) -> Compound {
    let data = pos.and_then(|pos| {
        let level = host.level(host.dimension())?;
        host.block_entity(level, pos)?.data(host)
    });
    data.unwrap_or_default()
}

/// A digit in a small box.
pub fn digit(draw: &mut dyn DrawContext, origin: [f32; 2], at: [f32; 2], digit: usize) {
    let x = 11.0 * digit.min(10) as f32;
    sprite(draw, origin, [x, 139.0, 11.0, 11.0], [at[0], at[1]]);
}

pub fn tr(host: &dyn ClientHost, key: &str) -> String {
    host.translate(key).unwrap_or_else(|| key.into())
}

/// One of the mod's tooltips with its `%s` filled in.
pub fn tip(host: &dyn ClientHost, key: &str, words: &[&str]) -> String {
    let text = tr(host, &format!("tooltip.energizedpower.{key}"));
    // Some of the texts mark a number with %d.
    let text = text.replace("%d", "%s");
    words
        .iter()
        .fold(text, |text, word| text.replacen("%s", word, 1))
}

/// How full of experience something is.
pub fn xp_bar(draw: &mut dyn DrawContext, origin: [f32; 2], at: [f32; 2], wide: f32) {
    blit(draw, origin, SPRITES, [0.0, 251.0, wide, 5.0], at);
}

/// Part of the sprites, pictures of buttons and such.
pub fn sprite(draw: &mut dyn DrawContext, origin: [f32; 2], from: [f32; 4], at: [f32; 2]) {
    blit(draw, origin, SPRITES, from, at);
}
