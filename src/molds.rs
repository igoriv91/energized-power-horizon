//! The press mold maker: clay balls into raw press molds, by hand and without energy.
use mod_api::{
    BlockEntityPart, BlockPart, CanPlaceItemEvent, ClientHost, Host, MenuButtonEvent, MenuPart,
    MenuSlotRulesEvent, ModContainer, Registrar, Screen, ScreenClickEvent, ScreenDrawEvent,
    ScreenEvent, ScreenTooltipEvent, ServerHost,
};

use crate::accept::{self, What};
use crate::recipes::{Side, book};
use crate::{fill, gui};

pub const NAME: &str = "press_mold_maker";
const SLOTS: [[f32; 2]; 2] = [[8.0, 17.0], [8.0, 53.0]];
/// The buttons, one for each mold. More recipes than this are not shown.
const BUTTONS: usize = 8;
const BUTTON: f32 = 20.0;

fn button_at(nth: usize) -> [f32; 2] {
    [
        35.0 + (nth % 4) as f32 * 30.0,
        18.0 + (nth / 4) as f32 * 30.0,
    ]
}

fn pressed(at: [f32; 2]) -> Option<usize> {
    (0..BUTTONS).find(|&nth| gui::over(at, button_at(nth), [BUTTON; 2]))
}

pub fn register(r: &mut dyn Registrar) {
    let block = r.block_key(&crate::id(NAME));
    let kind = r.block_entity_type(NAME).blocks(&[NAME]).build();
    r.block_entity_part(&kind, Maker)
        .expect("the maker is this mod's block entity type");
    r.menu_part(&crate::id(NAME), Slots);
    let container = ModContainer {
        slots: SLOTS.len(),
        faces: std::array::from_fn(|_| vec![0, 1]),
        inputs: vec![0],
        outputs: vec![1],
        menu: Some(crate::id(NAME)),
    };
    r.block_container(&block, container);
}

struct Slots;

#[mod_api::horizon_part]
impl MenuPart for Slots {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container == mod_api::MenuContainer::Main {
            let what = What::Input(NAME, event.slot);
            event.may_place =
                event.slot == 0 && accept::takes(host, Side::Client, what, event.stack);
        }
    }
}

struct Maker;

#[mod_api::horizon_part]
impl BlockPart for Maker {}

#[mod_api::horizon_part]
impl BlockEntityPart for Maker {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(event.slot == 0 && accept::ask(What::Input(NAME, 0), event.stack))
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let Some((nth, _)) = gui::button::filled(event.context.id) else {
            return;
        };
        let book = book(host, Side::Server);
        let Some(recipe) = book.of(NAME).get(nth) else {
            return;
        };
        let items = &mut event.entity.items;
        let (take, made) = (&recipe.takes[0], &recipe.made[0].stack);
        let enough = items[0]
            .as_ref()
            .is_some_and(|clay| clay.count() >= take.count && take.need.test(host, clay));
        if enough && fill::combines(host, items[1].as_ref(), made) {
            items[0] = items[0]
                .take()
                .and_then(|clay| clay.split(take.count).remainder);
            fill::put(&mut items[1], made.clone());
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(gui::screen(SLOTS.map(Some).to_vec()))
    }

    fn screen_draw(&self, host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        gui::background(host, event.draw, event.origin, NAME, NAME);
        let book = book(host, Side::Client);
        for (nth, recipe) in book.of(NAME).iter().take(BUTTONS).enumerate() {
            let at = button_at(nth).map(|at| at + 2.0);
            gui::item(event.draw, event.origin, &recipe.made[0].stack, at);
        }
    }

    fn screen_tooltip(&self, host: &dyn ClientHost, event: &mut ScreenTooltipEvent<'_>) {
        let book = book(host, Side::Client);
        let Some(recipe) = pressed(event.at).and_then(|nth| book.of(NAME).get(nth)) else {
            return;
        };
        event.lines.push(host.hover_name(&recipe.made[0].stack));
        let take = &recipe.takes[0];
        let clay = take.shown.first().map(|clay| host.hover_name(clay));
        let words = [take.count.to_string(), clay.unwrap_or_default()];
        let line = gui::tip(
            host,
            "press_mold_maker.btn.recipes",
            &[&words[0], &words[1]],
        );
        event.lines.push(format!("§7{line}"));
    }

    fn screen_click(&self, host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let nth = pressed(event.at)?;
        let there = nth < book(host, Side::Client).of(NAME).len();
        there.then(|| gui::button::fill(nth, false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_finds_its_button() {
        assert_eq!(pressed([36.0, 19.0]), Some(0));
        assert_eq!(pressed([144.0, 67.0]), Some(7));
        assert_eq!([pressed([56.0, 19.0]), pressed([8.0, 17.0])], [None, None]);
    }
}
