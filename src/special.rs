//! Crafting recipes that are more than a list: tilled dirt, and copying the link of a teleporter matrix.
use mod_api::{
    CraftingGrid, CraftingRecipeCodec, CraftingRecipeKindV2, CraftingRemainders, ItemKey,
    ItemStack, LoopContext, Registrar,
};

use crate::teleport;

const HOES: [&str; 7] = [
    "minecraft:wooden_hoe",
    "minecraft:stone_hoe",
    "minecraft:copper_hoe",
    "minecraft:iron_hoe",
    "minecraft:golden_hoe",
    "minecraft:diamond_hoe",
    "minecraft:netherite_hoe",
];
/// Uses of each hoe.
const USES: [u32; 7] = [59, 131, 190, 250, 32, 1_561, 2_031];

pub fn register(r: &mut dyn Registrar) {
    let farmland = Farmland {
        dirt: r.item_key("minecraft:dirt"),
        farmland: r.item_key("minecraft:farmland"),
        hoes: HOES.map(|hoe| r.item_key(hoe)),
    };
    r.register_crafting_recipe_serializer_v2(&crate::id("farmland_crafting"), farmland);
    let matrix = Copies {
        matrix: r.item_key(&crate::id("teleporter_matrix")),
    };
    r.register_crafting_recipe_serializer_v2(&crate::id("teleporter_matrix_settings_copy"), matrix);
}

/// Dirt and a hoe. The recipe file names only the dirt and what comes of it: that any hoe does it, and
/// wears by one, is a guess.
struct Farmland {
    dirt: ItemKey,
    farmland: ItemKey,
    hoes: [ItemKey; 7],
}

impl CraftingRecipeKindV2 for Farmland {
    type Value = String;

    fn codec(&self) -> Option<CraftingRecipeCodec<String>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, json: &str) -> Result<String, String> {
        Ok(json.to_owned())
    }

    fn write(&self, value: &String) -> Result<String, String> {
        Ok(value.clone())
    }

    fn matches(&self, _: &dyn LoopContext, _: &String, grid: CraftingGrid) -> bool {
        let items: Vec<ItemKey> = grid.cells.iter().flatten().map(ItemStack::item).collect();
        let hoes = items.iter().filter(|item| self.hoes.contains(item)).count();
        items.len() == 2 && hoes == 1 && items.contains(&self.dirt)
    }

    fn assemble(&self, _: &dyn LoopContext, _: &String, _: CraftingGrid) -> Option<ItemStack> {
        Some(ItemStack::of(self.farmland))
    }

    fn remaining_items(
        &self,
        _: &dyn CraftingRemainders,
        _: &String,
        grid: CraftingGrid,
    ) -> Option<Vec<Option<ItemStack>>> {
        let left = grid.cells.into_iter().map(|cell| {
            let mut stack = cell?;
            let nth = self.hoes.iter().position(|hoe| *hoe == stack.item())?;
            let worn = stack.damage() + 1;
            stack.set_damage(worn);
            (worn < USES[nth]).then_some(stack)
        });
        Some(left.collect())
    }
}

struct Copies {
    matrix: ItemKey,
}

impl CraftingRecipeKindV2 for Copies {
    type Value = String;

    fn codec(&self) -> Option<CraftingRecipeCodec<String>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, json: &str) -> Result<String, String> {
        Ok(json.to_owned())
    }

    fn write(&self, value: &String) -> Result<String, String> {
        Ok(value.clone())
    }

    fn matches(&self, _: &dyn LoopContext, _: &String, grid: CraftingGrid) -> bool {
        let mut cells = grid.cells.iter().flatten();
        cells.all(|stack| stack.item() == self.matrix) && teleport::copied(&grid.cells).is_some()
    }

    fn assemble(&self, _: &dyn LoopContext, _: &String, grid: CraftingGrid) -> Option<ItemStack> {
        teleport::copied(&grid.cells)
    }
}
