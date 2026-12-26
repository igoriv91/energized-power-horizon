//! What the crafting recipes of the game and of every mod make of a pattern of items.
use mod_api::serde_json::Value;
use mod_api::{Host, Ingredient, ItemStack, Recipe};

/// Cells in a pattern, three to a row.
pub const CELLS: usize = 9;
const SIDE: usize = 3;
pub const KIND: &str = "minecraft:crafting";

pub type Pattern = [Option<ItemStack>; CELLS];

#[derive(Clone, Debug)]
pub struct Craft {
    pub id: String,
    pub result: ItemStack,
}

/// Every recipe that fits, in the order of their names.
pub fn find(host: &dyn Host, recipes: &[Recipe], pattern: &Pattern) -> Vec<Craft> {
    let mut found: Vec<Craft> = recipes
        .iter()
        .filter_map(|recipe| {
            let result = craft(host, &recipe.json, pattern)?;
            Some(Craft {
                id: recipe.id.clone(),
                result,
            })
        })
        .collect();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

fn craft(host: &dyn Host, json: &Value, pattern: &Pattern) -> Option<ItemStack> {
    let result = || {
        host.recipe_result(&json.get("result")?.to_string())
            .ok()
            .flatten()
    };
    let need = |json: &Value| -> Option<Ingredient> {
        host.recipe_ingredient(&json.to_string()).ok().flatten()
    };
    let filled: Vec<&ItemStack> = pattern.iter().flatten().collect();
    match json.get("type")?.as_str()?.trim_start_matches("minecraft:") {
        "crafting_shaped" => {
            let rows = json.get("pattern")?.as_array()?;
            let rows: Vec<Vec<char>> = rows
                .iter()
                .map(|row| Some(row.as_str()?.chars().collect()))
                .collect::<Option<_>>()?;
            let count = rows.iter().flatten().filter(|&&key| key != ' ').count();
            if count != filled.len() {
                return None;
            }
            let there = std::array::from_fn(|at| pattern[at].is_some());
            // Cheap first: most recipes have another outline.
            if !lies(&rows, &there, &|_, _| true) {
                return None;
            }
            let keys = json.get("key")?.as_object()?;
            let keys = keys
                .iter()
                .map(|(key, json)| Some((key.chars().next()?, need(json)?)))
                .collect::<Option<Vec<_>>>()?;
            let fits = |key: char, at: usize| {
                let need = keys.iter().find(|(name, _)| *name == key);
                need.zip(pattern[at].as_ref())
                    .is_some_and(|((_, need), stack)| need.test(host, stack))
            };
            lies(&rows, &there, &fits).then(result)?
        }
        "crafting_shapeless" => {
            let needs = json.get("ingredients")?.as_array()?;
            if needs.len() != filled.len() {
                return None;
            }
            let needs = needs.iter().map(need).collect::<Option<Vec<_>>>()?;
            pairs(needs.len(), &|need, at| needs[need].test(host, filled[at])).then(result)?
        }
        // What it is made from keeps its data: only plain items can be told from a pattern.
        "crafting_transmute" => {
            if filled.len() != 2 || filled.iter().any(|stack| stack.components().is_some()) {
                return None;
            }
            let needs = [need(json.get("input")?)?, need(json.get("material")?)?];
            pairs(2, &|need, at| needs[need].test(host, filled[at])).then(result)?
        }
        _ => None,
    }
}

/// Whether the rows, or their mirror image, lie somewhere on the pattern with nothing beside them.
fn lies(rows: &[Vec<char>], there: &[bool; CELLS], fits: &dyn Fn(char, usize) -> bool) -> bool {
    let height = rows.len();
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    if !(1..=SIDE).contains(&height) || !(1..=SIDE).contains(&width) {
        return false;
    }
    let at = |top: usize, left: usize, mirrored: bool| {
        (0..CELLS).all(|cell| {
            let (y, x) = (cell / SIDE, cell % SIDE);
            let inside = (top..top + height).contains(&y) && (left..left + width).contains(&x);
            let key = if inside {
                let column = if mirrored {
                    width - 1 - (x - left)
                } else {
                    x - left
                };
                rows[y - top].get(column).copied().unwrap_or(' ')
            } else {
                ' '
            };
            if key == ' ' {
                !there[cell]
            } else {
                there[cell] && fits(key, cell)
            }
        })
    };
    (0..=SIDE - height)
        .any(|top| (0..=SIDE - width).any(|left| at(top, left, false) || at(top, left, true)))
}

/// Whether each of `count` needs can have an item of its own.
fn pairs(count: usize, fits: &dyn Fn(usize, usize) -> bool) -> bool {
    fn seat(
        need: usize,
        fits: &dyn Fn(usize, usize) -> bool,
        seats: &mut [Option<usize>],
        tried: &mut [bool],
    ) -> bool {
        for at in 0..seats.len() {
            if tried[at] || !fits(need, at) {
                continue;
            }
            tried[at] = true;
            let free = match seats[at] {
                None => true,
                Some(other) => seat(other, fits, seats, tried),
            };
            if free {
                seats[at] = Some(need);
                return true;
            }
        }
        false
    }
    let mut seats = vec![None; count];
    (0..count).all(|need| seat(need, fits, &mut seats, &mut vec![false; count]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(rows: &[&str]) -> Vec<Vec<char>> {
        rows.iter().map(|row| row.chars().collect()).collect()
    }

    fn grid(cells: &str) -> [bool; CELLS] {
        let cells: Vec<bool> = cells.chars().map(|cell| cell != '.').collect();
        cells.try_into().unwrap()
    }

    #[test]
    fn a_shape_lies_anywhere_and_mirrored() {
        let any = |_: char, _: usize| true;
        let stick = rows(&["#", "#"]);
        assert!(lies(&stick, &grid("#..#....."), &any));
        assert!(lies(&stick, &grid(".....#..#"), &any));
        assert!(!lies(&stick, &grid("##......."), &any));
        assert!(!lies(&stick, &grid("#..#..#.."), &any));
        let axe = rows(&["##", "#|", " |"]);
        let at =
            |cells: &'static str| move |key: char, at: usize| cells.chars().nth(at) == Some(key);
        assert!(lies(&axe, &grid("##.#|..|."), &at("##.#|..|.")));
        assert!(lies(&axe, &grid("##.|#.|.."), &at("##.|#.|..")));
        assert!(!lies(&axe, &grid("##.#|..|."), &at("#|.##..|.")));
    }

    #[test]
    fn needs_share_out_the_items() {
        // The first item fits both needs, the second only the first.
        let fits = |need: usize, at: usize| need == 0 || at == 0;
        assert!(pairs(2, &fits));
        assert!(!pairs(2, &|_, at| at == 0));
        assert!(pairs(0, &fits));
    }
}
