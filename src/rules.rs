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
pub fn burn(left: i32, energy: i32, capacity: i32) -> i32 {
    let made = left.clamp(0, COAL_ENGINE);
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

/// `1234567` as `1,234,567 FE`.
pub fn fe(number: i32) -> String {
    let digits = number.max(0).to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text + " FE"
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
            let made = burn(left, energy, 2_048);
            left -= made;
            energy += made;
            ticks += 1;
        }
        assert_eq!((energy, ticks), (1_650, 17));
        assert_eq!(burn(500, 2_000, 2_048), 0);
        assert_eq!(burn(48, 2_000, 2_048), 48);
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
    fn blocks_face_who_places_them() {
        // Yaw 0 looks south, 90 west.
        assert_eq!(
            [0.0, 90.0, 180.0, -90.0].map(facing),
            ["north", "east", "south", "west"]
        );
        assert_eq!(facing(-179.0), "south");
    }

    #[test]
    fn numbers_survive_the_menu() {
        for number in [0, 1, 65_535, 65_536, 4_194_304, i32::MAX] {
            assert_eq!(join(&split(number), 0), number);
        }
        assert_eq!(fe(4_194_304), "4,194,304 FE");
        assert_eq!([signal(0, 10), signal(1, 100), signal(10, 10)], [0, 1, 15]);
    }
}
