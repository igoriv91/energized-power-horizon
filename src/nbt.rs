//! Reading and writing the NBT the mod API hands out.
pub use mod_api::{Compound, Tag};

pub fn field<'a>(compound: &'a Compound, key: &str) -> Option<&'a Tag> {
    compound.get(&key.into())
}

pub fn int(compound: &Compound, key: &str) -> i32 {
    int_or(compound, key, 0)
}

pub fn int_or(compound: &Compound, key: &str, fallback: i32) -> i32 {
    match field(compound, key) {
        Some(&Tag::Int(number)) => number,
        Some(&Tag::Short(number)) => number.into(),
        Some(&Tag::Byte(number)) => number.into(),
        Some(&Tag::Long(number)) => number.try_into().unwrap_or(fallback),
        _ => fallback,
    }
}

pub fn text(compound: &Compound, key: &str) -> Option<String> {
    match field(compound, key) {
        Some(Tag::String(text)) => Some(text.to_string_lossy()),
        _ => None,
    }
}

pub fn set(compound: &mut Compound, key: &str, number: i32) {
    compound.insert(key.into(), Tag::Int(number));
}
