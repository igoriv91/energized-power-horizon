//! The guide book: the original's pages, on a sheet of this port's own.
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

use mod_api::serde_json::{self, Value};
use mod_api::{
    ClientHost, DrawContext, Flow, Hand, Host, HostSide, InteractionResult, ItemPart, ItemPlace,
    LeftClickBlockEvent, MenuContainer, MenuPart, MenuScreenClickEvent, MenuScreenDrawEvent,
    MenuScreenEvent, MenuScreenTooltipEvent, MenuSlotRulesEvent, PayloadId, PlayerRef, Registrar,
    Screen, ServerHost, ToClient, TooltipEvent, UseItemEvent, VarInt,
};

use crate::{gui, items, pocket, teleport};

pub const NAME: &str = "energized_power_book";
const SHEET: &str = "book_page";
const SIZE: [f32; 2] = [160.0, 204.0];
/// Where the text goes, and how far down.
const LEFT: f32 = 16.0;
const TOP: f32 = 12.0;
const WIDE: f32 = 128.0;
const BOTTOM: f32 = 184.0;
const LINE: f32 = 9.0;
const TITLE: u32 = 0xFFB0_6A00;
/// How long each of several pictures shows, in milliseconds.
const TURN: u64 = 1_200;
const SEND: &str = "book_page";

/// A stretch of text in one look.
#[derive(Clone, Debug, PartialEq)]
struct Run {
    /// A lang key, a plain text, or the name of a key.
    words: Words,
    colour: u32,
    link: Option<Link>,
}

#[derive(Clone, Debug, PartialEq)]
enum Words {
    Key(String),
    Plain(String),
}

#[derive(Clone, Debug, PartialEq)]
enum Link {
    Page(usize),
    Url(String),
}

struct Page {
    title: Option<String>,
    /// Item ids, or `@` and the name of a sprite.
    pictures: Vec<String>,
    /// The blocks that open this page.
    blocks: Vec<String>,
    runs: Vec<Run>,
}

/// Written by the importer.
static PAGES: LazyLock<Vec<Page>> = LazyLock::new(|| read(include_str!("book.json")));

fn read(json: &str) -> Vec<Page> {
    let pages: Vec<Value> = serde_json::from_str(json).unwrap_or_default();
    let word = |value: &Value| value.as_str().map(str::to_owned);
    let words = |value: &Value| -> Vec<String> {
        let list = value.as_array().into_iter().flatten();
        list.filter_map(word).collect()
    };
    let run = |run: &Value| Run {
        words: match word(&run["key"]) {
            Some(key) => Words::Key(key),
            None => Words::Plain(word(&run["text"]).unwrap_or_default()),
        },
        colour: run["colour"].as_u64().unwrap_or(0) as u32 | 0xFF00_0000,
        link: match (run["page"].as_u64(), word(&run["url"])) {
            (Some(page), _) => Some(Link::Page(page as usize)),
            (_, url) => url.map(Link::Url),
        },
    };
    pages
        .iter()
        .map(|page| Page {
            title: word(&page["title"]),
            pictures: words(&page["pictures"]),
            blocks: words(&page["blocks"]),
            runs: page["runs"]
                .as_array()
                .into_iter()
                .flatten()
                .map(run)
                .collect(),
        })
        .collect()
}

/// The page that is open, and where its links were drawn.
struct View {
    page: usize,
    links: Vec<([f32; 4], Link)>,
}

static VIEW: Mutex<View> = Mutex::new(View {
    page: 0,
    links: Vec::new(),
});

fn view<T>(change: impl FnOnce(&mut View) -> T) -> T {
    change(&mut VIEW.lock().unwrap_or_else(PoisonError::into_inner))
}

static SENDS: OnceLock<ToClient<VarInt>> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let item = r.item_key(&crate::id(NAME));
    r.item_part(item, Book);
    r.menu_part(&crate::id(NAME), Reader);
    let sends = r
        .payload_handlers()
        .registrar("1")
        .play_to_client_typed::<VarInt>(PayloadId(crate::id(SEND)), |page, _| {
            view(|view| view.page = (page.0.max(0) as usize).min(PAGES.len().saturating_sub(1)));
            Ok(())
        });
    let _ = SENDS.set(sends);
}

/// A click with the book on a block that has a page opens it.
pub fn clicked(host: &mut dyn ServerHost, event: &mut LeftClickBlockEvent) -> Flow {
    let Some(player) = host.acting_player() else {
        return Flow::Continue;
    };
    let hand = ItemPlace::PlayerHand {
        player: player.uuid(),
        hand: Hand::Main,
    };
    let hand = hand.stack(host);
    if hand.is_none_or(|stack| stack.item().id(host) != crate::id(NAME)) {
        return Flow::Continue;
    }
    let block = event.state.block().id(host);
    let Some(page) = PAGES.iter().position(|page| page.blocks.contains(&block)) else {
        return Flow::Continue;
    };
    if let Some(sends) = SENDS.get() {
        let _ = sends.send(host, player, &VarInt(page as i32));
    }
    open(host, player);
    Flow::Cancel
}

fn open(host: &mut dyn ServerHost, player: PlayerRef) {
    pocket::show(host, player, NAME);
}

struct Book;

#[mod_api::horizon_part]
impl ItemPart for Book {
    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.player(event.player)?;
        open(host, player);
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let lines = [("energized_power_book.txt.shift.1", String::new())];
        items::detail(host, event, &lines);
    }
}

/// A word where it goes on the page, before scaling.
#[derive(Clone, Debug, PartialEq)]
struct Word {
    text: String,
    at: [f32; 2],
    width: f32,
    colour: u32,
    link: Option<Link>,
}

/// Breaks the runs into lines of the width: the words, and how many lines there are. Tight, a blank
/// line is only a new one.
fn wrap(
    runs: &[(String, u32, Option<Link>)],
    wide: f32,
    tight: bool,
    measure: &dyn Fn(&str) -> f32,
) -> (Vec<Word>, usize) {
    let mut words: Vec<Word> = Vec::new();
    let (mut x, mut line) = (0.0, 0);
    let space = measure(" ");
    for (text, colour, link) in runs {
        for (nth, part) in text.split('\n').enumerate() {
            if nth > 0 {
                let empty = x == 0.0;
                if !(empty && (tight || line == 0)) {
                    line += 1;
                }
                x = 0.0;
            }
            for (nth, word) in part.split(' ').enumerate() {
                if nth > 0 && x > 0.0 {
                    x += space;
                }
                if word.is_empty() {
                    continue;
                }
                // Languages without spaces, and long words, break anywhere.
                let mut rest = word;
                while !rest.is_empty() {
                    let mut width = measure(rest);
                    let mut fits = rest;
                    if x + width > wide {
                        let long = width > wide;
                        if x > 0.0 && !(long && rest.chars().any(|c| c > '\u{2E80}')) {
                            (x, line) = (0.0, line + 1);
                        }
                        while x + width > wide && fits.chars().count() > 1 {
                            let last = fits.char_indices().next_back().map_or(0, |(at, _)| at);
                            fits = &fits[..last];
                            width = measure(fits);
                        }
                    }
                    words.push(Word {
                        text: fits.to_owned(),
                        at: [x, line as f32 * LINE],
                        width,
                        colour: *colour,
                        link: link.clone(),
                    });
                    x += width;
                    rest = &rest[fits.len()..];
                }
            }
        }
    }
    (words, line + 1)
}

struct Reader;

/// The buttons under the page: their places, and what they say.
const BUTTONS: [([f32; 4], &str); 3] = [
    ([14.0, 186.0, 14.0, 12.0], "<"),
    ([34.0, 186.0, 14.0, 12.0], "="),
    ([132.0, 186.0, 14.0, 12.0], ">"),
];

fn turned(page: usize, button: usize) -> usize {
    let last = PAGES.len().saturating_sub(1);
    match button {
        0 => page.saturating_sub(1),
        1 => contents(),
        _ => (page + 1).min(last),
    }
}

/// The first page that is a list of others.
fn contents() -> usize {
    let links = |page: &Page| {
        let pages = page
            .runs
            .iter()
            .filter(|run| matches!(run.link, Some(Link::Page(_))));
        pages.count() > 3
    };
    PAGES.iter().position(links).unwrap_or(0)
}

fn within([x, y, wide, high]: [f32; 4], at: [f32; 2]) -> bool {
    (x..x + wide).contains(&at[0]) && (y..y + high).contains(&at[1])
}

fn picture(host: &dyn ClientHost, draw: &mut dyn DrawContext, name: &str, at: [f32; 2]) {
    if let Some(sprite) = name.strip_prefix('@') {
        let [x, y] = at;
        let all = [0.0, 0.0, 16.0, 16.0];
        draw.sprite(
            &crate::id(sprite),
            all,
            [x - 8.0, y - 8.0, 32.0, 32.0],
            None,
        );
    } else if let Some(stack) = gui::stack(host, name) {
        draw.item_stack(&stack, [at[0] - 8.0, at[1] - 8.0], 32.0);
    }
}

#[mod_api::horizon_part]
impl MenuPart for Reader {
    /// The one slot a menu must have takes nothing.
    fn menu_slot_rules(&self, _: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        event.may_place &= event.container != MenuContainer::Main;
    }

    fn menu_screen(&self, _: &dyn ClientHost, _: &mut MenuScreenEvent<'_>) -> Option<Screen> {
        // Its one slot has to be somewhere: far from any window, as the inventory.
        let mut screen = gui::screen(vec![Some([10_000.0; 2])]);
        [screen.width, screen.height] = SIZE;
        screen.inventory_y = 10_000.0;
        screen.own_labels = true;
        screen.own_background = true;
        Some(screen)
    }

    fn menu_screen_draw(&self, host: &dyn ClientHost, event: &mut MenuScreenDrawEvent<'_>) {
        let nth = view(|view| view.page);
        let Some(page) = PAGES.get(nth) else {
            return;
        };
        let (draw, [left, top]) = (&mut *event.draw, event.origin);
        let all = [0.0, 0.0, SIZE[0], SIZE[1]];
        draw.sprite(&crate::id(SHEET), all, [left, top, SIZE[0], SIZE[1]], None);

        let mut y = TOP;
        if let Some(title) = &page.title {
            let title = gui::tr(host, title);
            let wide = draw.text_width(&title);
            let scale = (WIDE / wide.max(1.0)).min(1.0);
            let x = ((SIZE[0] - wide * scale) / 2.0).floor();
            draw.text_scaled(&title, [left + x, top + y], TITLE, false, scale);
            y += 13.0;
        }
        if !page.pictures.is_empty() {
            let turn = (host.millis() / TURN) as usize % page.pictures.len();
            let at = [left + SIZE[0] / 2.0 - 8.0, top + y + 9.0];
            picture(host, draw, &page.pictures[turn], at);
            y += 38.0;
        }

        let runs = page.runs.iter().map(|run| {
            let words = match &run.words {
                Words::Key(key) if key == "key.energizedpower.teleporter.use" => {
                    teleport::KEY_SHOWN.to_owned()
                }
                Words::Key(key) => gui::tr(host, key),
                Words::Plain(text) => text.clone(),
            };
            (words, run.colour, run.link.clone())
        });
        let runs: Vec<_> = runs.collect();
        let measure = |text: &str| draw.text_width(text);
        let sizes = [
            (1.0, false),
            (1.0, true),
            (0.8, true),
            (0.65, true),
            (0.5, true),
        ];
        let mut laid = (Vec::new(), 1.0);
        for (scale, tight) in sizes {
            let (words, lines) = wrap(&runs, WIDE / scale, tight, &measure);
            laid = (words, scale);
            if y + lines as f32 * LINE * scale <= BOTTOM {
                break;
            }
        }
        let (words, scale) = laid;
        let mut links = Vec::new();
        for word in words {
            let at = [LEFT + word.at[0] * scale, y + word.at[1] * scale];
            let on = [left + at[0], top + at[1]];
            draw.text_scaled(&word.text, on, word.colour, false, scale);
            if let Some(link) = word.link {
                let wide = word.width * scale;
                let line = [on[0], on[1] + 8.5 * scale, wide, scale.max(0.5)];
                draw.fill(line, word.colour);
                links.push(([at[0], at[1], wide, LINE * scale], link));
            }
        }
        view(|view| view.links = links);

        for (button, ([x, y, wide, high], sign)) in BUTTONS.into_iter().enumerate() {
            if turned(nth, button) != nth {
                gui::board(draw, [left + x, top + y], [wide, high]);
                let x = x + ((wide - draw.text_width(sign)) / 2.0).ceil();
                gui::label(draw, event.origin, sign, [x, y + 2.0]);
            }
        }
        let count = format!("{} / {}", nth + 1, PAGES.len());
        let wide = draw.text_width(&count) * 0.75;
        let at = [left + 118.0 - wide, top + 189.0];
        draw.text_scaled(&count, at, gui::LABEL, false, 0.75);
    }

    fn menu_screen_click(
        &self,
        host: &dyn ClientHost,
        event: &mut MenuScreenClickEvent<'_>,
    ) -> Option<i32> {
        let link = view(|view| {
            let button = BUTTONS
                .iter()
                .position(|(place, _)| within(*place, event.at));
            let link = view
                .links
                .iter()
                .find(|(place, _)| within(*place, event.at));
            match (button, link) {
                (Some(button), _) => Some(Link::Page(turned(view.page, button))),
                (_, link) => link.map(|(_, link)| link.clone()),
            }
        });
        match link? {
            Link::Page(page) => view(|view| view.page = page.min(PAGES.len().saturating_sub(1))),
            Link::Url(url) => {
                host.open_url(&url);
            }
        }
        None
    }

    fn menu_screen_tooltip(&self, host: &dyn ClientHost, event: &mut MenuScreenTooltipEvent<'_>) {
        let key = view(|view| {
            let mut links = view.links.iter();
            let (_, link) = links.find(|(place, _)| within(*place, event.at))?;
            Some(match link {
                Link::Page(_) => "book.energizedpower.tooltip.page",
                Link::Url(_) => "book.energizedpower.tooltip.link",
            })
        });
        if let Some(key) = key {
            event.lines.push(gui::tr(host, key));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_is_read_and_every_link_leads_somewhere() {
        assert!(PAGES.len() > 120);
        for run in PAGES.iter().flat_map(|page| &page.runs) {
            if let Some(Link::Page(page)) = run.link {
                assert!(page < PAGES.len());
            }
        }
        assert!(contents() > 0);
    }

    #[test]
    fn text_breaks_between_words_and_long_words_anywhere() {
        let runs = [("aa bbb\n\ncccccccc".to_owned(), 0, None)];
        let measure = |text: &str| text.len() as f32;
        let (words, lines) = wrap(&runs, 5.0, false, &measure);
        let texts: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
        assert_eq!(texts, ["aa", "bbb", "ccccc", "ccc"]);
        assert_eq!(lines, 5);
        assert_eq!(wrap(&runs, 5.0, true, &measure).1, 4);
    }
}
