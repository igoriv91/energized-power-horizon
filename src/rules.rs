//! The mod's rules without any game types, so tests run without the game.

/// What a solar panel makes: its peak at noon under a clear sky, following the sun's height.
pub fn sunlight(peak: i32, day_time: i64, raining: bool, thundering: bool) -> i32 {
    let turn = (day_time.rem_euclid(24_000) - 6_000) as f64 / 24_000.0;
    let height = (turn * std::f64::consts::TAU).cos().max(0.0);
    // How much rain and thunder each dim vanilla's sky.
    let dim = |on: bool| if on { 11.0 / 16.0 } else { 1.0 };
    (f64::from(peak) * height * dim(raining) * dim(thundering)).round() as i32
}

/// What a coal engine makes in a tick.
pub const COAL_ENGINE: i32 = 100;

/// The next tick of a coal engine: what comes of `left`, while there is room for it.
pub fn burn(left: i32, rate: i32, energy: i32, capacity: i32) -> i32 {
    let made = left.clamp(0, rate);
    if capacity - energy >= made { made } else { 0 }
}

/// Shares `total` out as evenly as the wants allow. Never more than wanted.
pub fn share(total: u64, wants: &[u32]) -> Vec<u32> {
    let mut order: Vec<usize> = (0..wants.len()).collect();
    order.sort_by_key(|&at| wants[at]);
    let mut shares = vec![0; wants.len()];
    let mut left = total;
    for (nth, &at) in order.iter().enumerate() {
        let others = (wants.len() - nth) as u64;
        // The remainder goes to the last ones, which want the most.
        let part = (left / others).min(wants[at].into());
        shares[at] = part as u32;
        left -= part;
    }
    // What even parts left over, at most one each.
    for &at in order.iter().rev() {
        let more = left.min(u64::from(wants[at] - shares[at]));
        shares[at] += more as u32;
        left -= more;
    }
    shares
}

/// Gives each of `things` a need of its own, using up every need: which one each got.
pub fn pairs(
    things: usize,
    needs: usize,
    fits: &dyn Fn(usize, usize) -> bool,
) -> Option<Vec<usize>> {
    fn seat(
        needs: usize,
        things: usize,
        fits: &dyn Fn(usize, usize) -> bool,
        got: &mut Vec<usize>,
    ) -> bool {
        if got.len() == things {
            return true;
        }
        for need in 0..needs {
            if !got.contains(&need) && fits(got.len(), need) {
                got.push(need);
                if seat(needs, things, fits, got) {
                    return true;
                }
                got.pop();
            }
        }
        false
    }
    let mut got = Vec::new();
    (things == needs && seat(needs, things, fits, &mut got)).then_some(got)
}

/// How many of a pulverizer's results come out: each has a chance of its own.
pub fn roll(chances: &[f64], mut dice: impl FnMut() -> f64) -> u32 {
    chances.iter().filter(|&&chance| dice() < chance).count() as u32
}

/// The least and the most that come out, or none when nothing is left to chance.
pub fn range(chances: &[f64]) -> Option<(usize, usize)> {
    let sure = chances.iter().filter(|&&chance| chance >= 1.0).count();
    (!chances.is_empty()).then_some((sure, chances.len()))
}

/// A comparator's signal for `now` of `full`.
pub fn signal(now: i32, full: i32) -> i32 {
    if now <= 0 || full <= 0 {
        return 0;
    }
    1 + (i64::from(now.min(full)) * 14 / i64::from(full)) as i32
}

/// The side a block faces when a player looking along `yaw` places it: towards them.
pub fn facing(yaw: f32) -> &'static str {
    let quarter = ((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4);
    ["north", "east", "south", "west"][quarter as usize]
}

/// As [`facing`], but up for one who looks down, and the other way around.
pub fn tilted(yaw: f32, pitch: f32) -> &'static str {
    match pitch {
        45.0.. => "up",
        ..=-45.0 => "down",
        _ => facing(yaw),
    }
}

/// The experience points it takes to reach a level.
pub const fn points(level: i64) -> i64 {
    match level {
        ..=0 => 0,
        1..=16 => level * level + 6 * level,
        17..=31 => (5 * level * level - 81 * level + 720) / 2,
        _ => (9 * level * level - 325 * level + 4_440) / 2,
    }
}

/// The highest level that many points reach.
pub fn level(points: i64) -> i64 {
    let (mut low, mut high) = (0, 30_000);
    while low < high {
        let middle = (low + high + 1) / 2;
        if self::points(middle) <= points {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    low
}

/// The points of a player at `level` who has `progress` of the way to the next.
pub fn worth(level: i64, progress: f32) -> i64 {
    let next = points(level + 1) - points(level);
    points(level) + (f64::from(progress.clamp(0.0, 1.0)) * next as f64).round() as i64
}

/// A number in two menu data slots, which carry 16 bits each.
pub fn split(number: i32) -> [i32; 2] {
    [number & 0xFFFF, (number >> 16) & 0xFFFF]
}

/// The number that starts at data slot `at`.
pub fn join(data: &[i32], at: usize) -> i32 {
    let half = |at| data.get(at).copied().unwrap_or(0) & 0xFFFF;
    half(at) | half(at + 1) << 16
}

/// `size` pixels of a bar that is `now` of `full`.
pub fn bar(now: i32, full: i32, size: i32) -> f32 {
    if now <= 0 || full <= 0 {
        return 0.0;
    }
    (i64::from(now.min(full)) * i64::from(size) / i64::from(full)) as f32
}

/// An amount of fluid.
pub fn bucket(amount: i32) -> String {
    if amount < 1_000 {
        return format!("{} mB", amount.max(0));
    }
    let part = format!(".{:03}", amount % 1_000);
    let part = part.trim_end_matches('0').trim_end_matches('.');
    format!("{}{part} B", grouped(amount / 1_000))
}

/// `1234567` as `1,234,567 FE`.
pub fn fe(number: i32) -> String {
    grouped(number) + " FE"
}

pub fn grouped(number: i32) -> String {
    let digits = number.max(0).to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_follow_the_sun() {
        assert_eq!(sunlight(16, 6_000, false, false), 16);
        assert_eq!(sunlight(16, 24_000 * 9 + 6_000, false, false), 16);
        assert_eq!(sunlight(16, 0, false, false), 0);
        assert_eq!(sunlight(16, 18_000, false, false), 0);
        assert_eq!(sunlight(16, 3_000, false, false), 11);
        assert_eq!(sunlight(16, 6_000, true, false), 11);
        assert!(sunlight(16, 6_000, true, true) < 11);
    }

    #[test]
    fn fuel_burns_out_exactly_and_waits_for_room() {
        let (mut left, mut energy, mut ticks) = (1_650, 0, 0);
        while left > 0 {
            let made = burn(left, 100, energy, 2_048);
            left -= made;
            energy += made;
            ticks += 1;
        }
        assert_eq!((energy, ticks), (1_650, 17));
        assert_eq!(burn(500, 100, 2_000, 2_048), 0);
        assert_eq!(burn(48, 100, 2_000, 2_048), 48);
    }

    #[test]
    fn shares_are_even_and_whole() {
        assert_eq!(share(90, &[100, 100, 100]), [30, 30, 30]);
        assert_eq!(share(90, &[10, 100, 100]), [10, 40, 40]);
        assert_eq!(share(1_000, &[10, 20]), [10, 20]);
        assert_eq!(share(5, &[]), Vec::<u32>::new());
        for total in 0..40 {
            let wants = [3, 0, 7, 12];
            let shares = share(total, &wants);
            assert_eq!(
                shares.iter().map(|&one| u64::from(one)).sum::<u64>(),
                total.min(22)
            );
            assert!(shares.iter().zip(wants).all(|(&one, want)| one <= want));
        }
    }

    #[test]
    fn overlapping_needs_still_find_their_place() {
        // Thing 0 fits both needs, thing 1 only the first.
        let fits = |thing: usize, need: usize| thing == 0 || need == 0;
        assert_eq!(pairs(2, 2, &fits), Some(vec![1, 0]));
        assert_eq!(pairs(1, 2, &fits), None);
        assert_eq!(pairs(2, 2, &|_, need| need == 0), None);
    }

    #[test]
    fn each_chance_is_rolled_on_its_own() {
        let ore = [1.0, 0.67, 0.17];
        assert_eq!([0.0, 0.5, 0.999].map(|dice| roll(&ore, || dice)), [3, 2, 1]);
        assert_eq!((range(&ore), range(&[])), (Some((1, 3)), None));
    }

    #[test]
    fn blocks_face_who_places_them() {
        // Yaw 0 looks south, 90 west.
        assert_eq!(
            [0.0, 90.0, 180.0, -90.0].map(facing),
            ["north", "east", "south", "west"]
        );
        assert_eq!(facing(-179.0), "south");
    }

    #[test]
    fn levels_take_the_points_they_do_in_the_game() {
        assert_eq!(
            [0, 1, 16, 17, 30, 31, 32, 100].map(points),
            [0, 7, 352, 394, 1_395, 1_507, 1_628, 30_971 - 1]
        );
        for at in 0..200 {
            assert_eq!(level(points(at)), at);
            assert_eq!(level(points(at + 1) - 1), at);
        }
        assert_eq!([worth(0, 0.5), worth(30, 0.0)], [4, 1_395]);
    }

    #[test]
    fn numbers_survive_the_menu() {
        for number in [0, 1, 65_535, 65_536, 4_194_304, i32::MAX] {
            assert_eq!(join(&split(number), 0), number);
        }
        assert_eq!(fe(4_194_304), "4,194,304 FE");
        assert_eq!([250, 8_000, 1_050].map(bucket), ["250 mB", "8 B", "1.05 B"]);
        assert_eq!([signal(0, 10), signal(1, 100), signal(10, 10)], [0, 1, 15]);
    }
}
