//! The list of recipes beside a screen. Recipe viewers for Horizon can't show other mods' kinds of
//! recipes, so the mod shows its own: a click lays the ingredients out, or shows where they go.
use std::sync::{Mutex, PoisonError};

use mod_api::{ClientHost, DrawContext, ItemStack, MenuButtonEvent, ServerHost};

use crate::gui::{self, button, over};
use crate::recipes::{Recipe, Side, Take, book};
use crate::{fill, rules};

const CELL: f32 = 18.0;
const EDGE: f32 = 5.0;
/// Between the screen and the list.
const GAP: f32 = 3.0;
const HEAD: f32 = 12.0;

struct View {
    /// The screen it is about: another one starts from the first page.
    screen: String,
    page: usize,
    /// The recipe last clicked, shown in the grid.
    chosen: Option<String>,
}

static VIEW: Mutex<View> = Mutex::new(View {
    screen: String::new(),
    page: 0,
    chosen: None,
});

fn view<T>(screen: &str, change: impl FnOnce(&mut View) -> T) -> T {
    let mut view = VIEW.lock().unwrap_or_else(PoisonError::into_inner);
    if view.screen != screen {
        *view = View {
            screen: screen.into(),
            page: 0,
            chosen: None,
        };
    }
    change(&mut view)
}

/// The list on the left of a machine's screen, where recipe viewers have less to show, with `count` recipes.
struct Panel<'a> {
    screen: &'a str,
    size: [f32; 2],
    count: usize,
}

impl Panel<'_> {
    /// Beside a wide screen there is less room.
    fn columns(&self) -> usize {
        if self.size[0] > gui::SIZE[0] { 3 } else { 4 }
    }

    fn width(&self) -> f32 {
        self.columns() as f32 * CELL + 2.0 * EDGE
    }

    fn left(&self) -> f32 {
        -GAP - self.width()
    }

    fn rows(&self) -> usize {
        (((self.size[1] - HEAD - 2.0 * EDGE) / CELL) as usize).max(1)
    }

    fn pages(&self) -> usize {
        self.count.div_ceil(self.rows() * self.columns()).max(1)
    }

    fn page(&self) -> usize {
        view(self.screen, |view| view.page).min(self.pages() - 1)
    }

    /// The recipe at a place on the screen.
    fn recipe_at(&self, at: [f32; 2]) -> Option<usize> {
        let x = (at[0] - self.left() - EDGE) / CELL;
        let y = (at[1] - EDGE - HEAD) / CELL;
        if x < 0.0 || y < 0.0 || x >= self.columns() as f32 || y >= self.rows() as f32 {
            return None;
        }
        let cell = x as usize + y as usize * self.columns();
        let nth = self.page() * self.rows() * self.columns() + cell;
        (nth < self.count).then_some(nth)
    }

    fn draw(&self, draw: &mut dyn DrawContext, origin: [f32; 2], recipes: &[Recipe]) {
        if self.count == 0 {
            return;
        }
        let [left, top] = [origin[0] + self.left(), origin[1]];
        let width = self.width();
        let height = self.rows() as f32 * CELL + HEAD + 2.0 * EDGE;
        draw.fill([left, top, width, height], 0xFF00_0000);
        draw.fill(
            [left + 1.0, top + 1.0, width - 2.0, height - 2.0],
            0xFFFF_FFFF,
        );
        draw.fill(
            [left + 2.0, top + 2.0, width - 3.0, height - 3.0],
            0xFF55_5555,
        );
        draw.fill(
            [left + 2.0, top + 2.0, width - 4.0, height - 4.0],
            0xFFC6_C6C6,
        );
        let page = self.page();
        let number = format!("{}/{}", page + 1, self.pages());
        let middle = left + (width - draw.text_width(&number)) / 2.0;
        draw.text(&number, [middle, top + EDGE], gui::LABEL, false);
        if self.pages() > 1 {
            draw.text("<", [left + EDGE + 2.0, top + EDGE], gui::LABEL, false);
            draw.text(
                ">",
                [left + width - EDGE - 7.0, top + EDGE],
                gui::LABEL,
                false,
            );
        }
        let first = page * self.rows() * self.columns();
        let shown = recipes.iter().skip(first);
        for (cell, recipe) in shown.take(self.rows() * self.columns()).enumerate() {
            let x = self.left() + EDGE + (cell % self.columns()) as f32 * CELL + 1.0;
            let y = EDGE + HEAD + (cell / self.columns()) as f32 * CELL + 1.0;
            picture(draw, origin, recipe, [x, y]);
        }
    }

    /// Whether the press was on the list, and on which recipe.
    fn pressed(&self, at: [f32; 2], right: bool) -> Option<Option<usize>> {
        let height = self.rows() as f32 * CELL + HEAD + 2.0 * EDGE;
        if self.count == 0 || !over(at, [self.left(), 0.0], [self.width(), height]) {
            return None;
        }
        if at[1] < EDGE + HEAD {
            let pages = self.pages();
            let back = right || at[0] < self.left() + self.width() / 2.0;
            let step = if back { pages - 1 } else { 1 };
            let page = (self.page() + step) % pages;
            view(self.screen, |view| view.page = page);
            return Some(None);
        }
        Some(self.recipe_at(at))
    }
}

fn panel(name: &str, size: [f32; 2], count: usize) -> Panel<'_> {
    Panel {
        screen: name,
        size,
        count,
    }
}

/// What a recipe makes: an item, or else the fluid it is about.
fn picture(draw: &mut dyn DrawContext, origin: [f32; 2], recipe: &Recipe, at: [f32; 2]) {
    if let Some(stack) = recipe.icon() {
        gui::item(draw, origin, stack, at);
    } else if let Some((_, fluid, _)) = recipe.pours.first().or(recipe.drains.first()) {
        draw.fluid(fluid, [origin[0] + at[0], origin[1] + at[1]], 16.0);
    }
}

/// Where the list `name` is drawn beside a screen of `size` at `x`, `y`, for recipe viewers to leave free.
pub fn area(
    host: &dyn ClientHost,
    name: &str,
    size: [f32; 2],
    [x, y]: [f32; 2],
) -> Option<[f32; 4]> {
    let recipes = book(host, Side::Client).of(name).len();
    let width = panel(name, size, recipes).width();
    (recipes > 0).then_some([x - 2.0 * GAP - width, y, width + GAP, size[1]])
}

/// Draws the list of the machine `name`, and what the chosen recipe asks for in the empty `slots`.
pub fn draw(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    origin: [f32; 2],
    size: [f32; 2],
    name: &str,
    slots: &[[f32; 2]],
) {
    let book = book(host, Side::Client);
    let recipes = book.of(name);
    let chosen = view(name, |view| view.chosen.clone());
    let chosen = chosen.and_then(|id| recipes.iter().find(|recipe| recipe.id == id));
    let menu = host.screen_menu();
    for take in chosen.iter().flat_map(|recipe| &recipe.takes) {
        let empty = menu.and_then(|menu| menu.slot(host, take.slot)) == Some(None);
        let place = slots.get(take.slot).filter(|_| empty);
        if let (Some(place), Some(stack)) = (place, turn(host, take)) {
            gui::ghost(draw, origin, stack, *place);
        }
    }
    panel(name, size, recipes.len()).draw(draw, origin, recipes);
}

/// The recipe under the mouse, for the tooltip.
pub fn tooltip(host: &dyn ClientHost, size: [f32; 2], name: &str, at: [f32; 2]) -> Vec<String> {
    let book = book(host, Side::Client);
    let recipes = book.of(name);
    let Some(nth) = panel(name, size, recipes.len()).recipe_at(at) else {
        return Vec::new();
    };
    describe(host, &recipes[nth])
}

/// A press on the list: the button for the server to lay the recipe out.
pub fn click(
    host: &dyn ClientHost,
    size: [f32; 2],
    name: &str,
    at: [f32; 2],
    right: bool,
) -> Option<i32> {
    let book = book(host, Side::Client);
    let recipes = book.of(name);
    let Some(nth) = panel(name, size, recipes.len()).pressed(at, right)? else {
        return Some(button::NOTHING);
    };
    let recipe = recipes.get(nth)?;
    let again = view(name, |view| {
        let again = view.chosen.as_ref() == Some(&recipe.id);
        view.chosen = (!(right && again)).then(|| recipe.id.clone());
        again
    });
    if right && again {
        return Some(button::NOTHING);
    }
    let all = host.modifiers().shift();
    Some(button::fill(nth, all))
}

/// The server's part of a press: takes the recipe's items out of the player's inventory.
pub fn lay_out(
    host: &mut dyn ServerHost,
    event: &mut MenuButtonEvent<'_>,
    name: &str,
    inputs: usize,
    most: u32,
) {
    let Some((nth, sets)) = button::filled(event.context.id) else {
        return;
    };
    let book = book(host, Side::Server);
    let player = host.player(event.context.player);
    let (Some(recipe), Some(player)) = (book.of(name).get(nth), player) else {
        return;
    };
    let Some(mut pockets) = fill::Pockets::of(host, player) else {
        return;
    };
    let slots = &event.entity.items[..inputs];
    let test = |take: &Take, stack: &ItemStack| take.need.test(host, stack);
    let laid = fill::fill(
        host,
        &recipe.takes,
        slots,
        &pockets.slots,
        [sets, most],
        &test,
    );
    if let Some((slots, left)) = laid {
        event.entity.items.splice(..inputs, slots);
        pockets.slots = left;
        pockets.hand_back(host);
    }
}

/// The items that fit, one a second.
fn turn<'a>(host: &dyn ClientHost, take: &'a Take) -> Option<&'a ItemStack> {
    let level = host.level(host.dimension())?;
    let second = usize::try_from(level.game_time(host)? / 20).ok()?;
    take.shown.get(second % take.shown.len().max(1))
}

/// A recipe's results, what it takes, and what it costs.
pub fn describe(host: &dyn ClientHost, recipe: &Recipe) -> Vec<String> {
    let mut lines = Vec::new();
    for (nth, made) in recipe.made.iter().enumerate() {
        let name = host.hover_name(&made.stack);
        let count = match rules::range(&made.chances) {
            Some((least, most)) if least < most => format!("{least}-{most}x "),
            Some((_, 1)) => String::new(),
            Some((_, most)) => format!("{most}x "),
            None if made.stack.count() > 1 => format!("{}x ", made.stack.count()),
            None => String::new(),
        };
        let plus = if nth > 0 { "+ " } else { "" };
        lines.push(format!("{plus}{count}{name}"));
    }
    let fluid = |(_, name, amount): &(usize, String, i32)| {
        format!("{} {}", rules::bucket(*amount), host.fluid_name(name))
    };
    for pour in &recipe.pours {
        let plus = if lines.is_empty() { "" } else { "+ " };
        lines.push(format!("{plus}{}", fluid(pour)));
    }
    lines.extend(
        recipe
            .drains
            .iter()
            .map(|drain| format!("§7{}", fluid(drain))),
    );
    for take in &recipe.takes {
        let name = turn(host, take).map_or("?".into(), |stack| host.hover_name(stack));
        lines.push(format!("§7{}x {name}", take.count));
    }
    if recipe.energy > 0 {
        lines.push(format!("§8{}", rules::fe(recipe.energy)));
    } else if recipe.ticks > 0 {
        lines.push(format!("§8{} s", f64::from(recipe.ticks) / 20.0));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_finds_its_recipe() {
        let panel = Panel {
            screen: "test:recipes",
            size: [176.0, 170.0],
            count: 40,
        };
        assert_eq!((panel.rows(), panel.pages()), (8, 2));
        let cell = |x: f32, y: f32| [-85.0 + 5.0 + x * 18.0 + 9.0, 17.0 + y * 18.0 + 9.0];
        assert_eq!(panel.pressed(cell(0.0, 0.0), false), Some(Some(0)));
        assert_eq!(panel.pressed(cell(3.0, 1.0), false), Some(Some(7)));
        assert_eq!(panel.pressed([10.0, 10.0], false), None);
        // The header turns the page, and goes around.
        assert_eq!(panel.pressed([-14.0, 6.0], false), Some(None));
        assert_eq!(panel.pressed(cell(0.0, 0.0), false), Some(Some(32)));
        assert_eq!(panel.pressed(cell(0.0, 4.0), false), Some(None));
        assert_eq!(panel.pressed([-14.0, 6.0], false), Some(None));
        assert_eq!(panel.page(), 0);
    }

    #[test]
    fn no_recipes_no_list() {
        let panel = Panel {
            screen: "test:empty",
            size: [176.0, 170.0],
            count: 0,
        };
        assert_eq!(panel.pressed([-40.0, 40.0], false), None);
    }
}
