//! The order Power BI leaves tied rows in when `CONCATENATEX` sorts them.
//!
//! Power BI starts from the column's storage order and sorts it with a quicksort that
//! doesn't keep ties in place, so from eight rows on, tied rows move. The steps below
//! (Bentley and McIlroy, "Engineering a Sort Function", 1993) give its recorded answer in
//! every golden query: the middle item goes to the front, items equal to it are parked at
//! both ends while the rest is split, and then swapped back between the two sides.
//!
//! **Observed** (`conformance/expected.json`): 42 lists of nine items, and shorter ones, of
//! one text column, ordered by a measure, descending. **Assumed:** everything about longer
//! lists, among it the median of nine above 40 items (the paper's rule), and that ascending
//! works alike. Sorting lists shorter than 8 by insertion fits the answers, and so does
//! shorter than 9: no list of exactly eight tells the two apart.

use std::cmp::Ordering;

/// Lists shorter than this are sorted by insertion, which keeps ties in place.
const INSERTION: usize = 8;
/// Above this many items the middle is a median of nine, not of three.
const NINE: usize = 40;

/// Sorts `items`, given in storage order, leaving ties where Power BI leaves them.
pub fn sort_as_power_bi<T>(items: &mut [T], cmp: impl Fn(&T, &T) -> Ordering) {
    let levels = 2 * items.len().max(1).ilog2() + 16;
    sort(items, &cmp, levels);
}

/// `levels` bounds the work: an order made to split badly would take quadratic time, so
/// after that many splits the rest is sorted keeping ties in place.
fn sort<T>(mut a: &mut [T], cmp: &impl Fn(&T, &T) -> Ordering, mut levels: u32) {
    loop {
        let n = a.len();
        if n < INSERTION || levels == 0 {
            a.sort_by(cmp);
            return;
        }
        levels -= 1;
        let (less, greater) = split(a, cmp);
        let (left, rest) = a.split_at_mut(less);
        let right = &mut rest[n - less - greater..];
        // The two sides don't touch, so their order doesn't matter: recursing into the
        // smaller one keeps the stack shallow.
        let (small, large) = if less < greater {
            (left, right)
        } else {
            (right, left)
        };
        sort(small, cmp, levels);
        a = large;
    }
}

/// Splits around the middle item. Returns how many items sort before it (now at the
/// front) and after it (now at the back); those equal to it are in between.
fn split<T>(a: &mut [T], cmp: &impl Fn(&T, &T) -> Ordering) -> (usize, usize) {
    let n = a.len();
    let (mut lo, mut mid, mut hi) = (0, n / 2, n - 1);
    if n > NINE {
        let d = n / 8;
        lo = median(a, lo, lo + d, lo + 2 * d, cmp);
        mid = median(a, mid - d, mid, mid + d, cmp);
        hi = median(a, hi - 2 * d, hi - d, hi, cmp);
    }
    a.swap(0, median(a, lo, mid, hi, cmp));

    // a[1..equal_left] and a[equal_right..] equal the middle item at a[0];
    // a[equal_left..left] sort before it and a[right..equal_right] after it.
    let (mut equal_left, mut left) = (1, 1);
    let (mut right, mut equal_right) = (n, n);
    loop {
        while left < right {
            match cmp(&a[left], &a[0]) {
                Ordering::Greater => break,
                Ordering::Equal => {
                    a.swap(equal_left, left);
                    equal_left += 1;
                }
                Ordering::Less => {}
            }
            left += 1;
        }
        while left < right {
            match cmp(&a[right - 1], &a[0]) {
                Ordering::Less => break,
                Ordering::Equal => {
                    equal_right -= 1;
                    a.swap(right - 1, equal_right);
                }
                Ordering::Greater => {}
            }
            right -= 1;
        }
        if left >= right {
            break;
        }
        a.swap(left, right - 1);
        left += 1;
        right -= 1;
    }

    let (less, greater) = (left - equal_left, equal_right - right);
    let s = equal_left.min(less);
    for i in 0..s {
        a.swap(i, left - s + i);
    }
    let s = greater.min(n - equal_right);
    for i in 0..s {
        a.swap(right + i, n - s + i);
    }
    (less, greater)
}

/// Which of three places, in ascending order, holds the median; ties count in place.
fn median<T>(a: &[T], x: usize, y: usize, z: usize, cmp: &impl Fn(&T, &T) -> Ordering) -> usize {
    let before = |p: usize, q: usize| cmp(&a[p], &a[q]).is_lt();
    if before(y, x) {
        if before(z, y) {
            y
        } else if before(z, x) {
            z
        } else {
            x
        }
    } else if !before(z, y) {
        y
    } else if before(z, x) {
        x
    } else {
        z
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const PRODUCTS: [&str; 9] = [
        "Tent", "Stove", "Lamp", "Boots", "Sandals", "Jacket", "Cap", "Scarf", "",
    ];

    /// Power BI's answers for quantities given in the order of `PRODUCTS`.
    #[test]
    fn tied_products_come_out_as_in_power_bi() {
        for (quantities, want) in [
            (
                [0; 9],
                "Sandals, Stove, Lamp, Boots, Tent, Jacket, Cap, Scarf, ",
            ),
            (
                [1, 0, 0, 0, 0, 0, 3, 0, 0],
                "Cap, Tent, Lamp, Boots, Jacket, Scarf, , Sandals, Stove",
            ),
            (
                [5, 0, 0, 4, 3, 0, 0, 0, 0],
                "Tent, Boots, Sandals, Lamp, Stove, Jacket, Cap, Scarf, ",
            ),
            (
                [5, 3, 0, 11, 11, 7, 5, 0, 0],
                "Boots, Sandals, Jacket, Tent, Cap, Stove, , Scarf, Lamp",
            ),
            (
                [8, 0, 0, 5, 0, 6, 5, 3, 0],
                "Tent, Jacket, Cap, Boots, Scarf, Sandals, Stove, Lamp, ",
            ),
        ] {
            let mut rows: Vec<(i32, &str)> = quantities.into_iter().zip(PRODUCTS).collect();
            sort_as_power_bi(&mut rows, |a, b| b.0.cmp(&a.0));
            let got: Vec<&str> = rows.iter().map(|r| r.1).collect();
            assert_eq!(got.join(", "), want);
        }
    }

    #[test]
    fn short_lists_keep_ties_in_place() {
        for n in 0..INSERTION {
            let mut rows: Vec<(usize, usize)> = (0..n).map(|i| (i % 2, i)).collect();
            let mut want = rows.clone();
            want.sort_by_key(|r| r.0);
            sort_as_power_bi(&mut rows, |a, b| a.0.cmp(&b.0));
            assert_eq!(rows, want);
        }
    }

    #[test]
    fn long_lists_are_sorted_without_quadratic_work() {
        const N: usize = 100_000;
        type Key = fn(usize) -> usize;
        let shapes: [(&str, Key); 6] = [
            ("tied", |_| 0),
            ("sorted", |i| i),
            ("reversed", |i| N - i),
            ("two values", |i| i % 2),
            ("organ pipe", |i| i.min(N - i)),
            ("mixed", |i| i.wrapping_mul(2_654_435_761) % 1_000),
        ];
        for (name, key) in shapes {
            let mut rows: Vec<(usize, usize)> = (0..N).map(|i| (key(i), i)).collect();
            let count = Cell::new(0usize);
            sort_as_power_bi(&mut rows, |a, b| {
                count.set(count.get() + 1);
                a.0.cmp(&b.0)
            });
            assert!(rows.is_sorted_by_key(|r| r.0), "{name}");
            let mut seen: Vec<usize> = rows.iter().map(|r| r.1).collect();
            seen.sort_unstable();
            assert!(seen.into_iter().eq(0..N), "{name} lost a row");
            assert!(count.get() < 60 * N, "{name}: {} comparisons", count.get());
        }
    }

    /// McIlroy's adversary ("A Killer Adversary for Quicksort", 1999): it decides the
    /// values while they are compared, so that each split is as bad as can be.
    #[test]
    fn a_hostile_order_is_cut_short() {
        const N: usize = 20_000;
        let gas = N;
        let value: Vec<Cell<usize>> = (0..N).map(|_| Cell::new(gas)).collect();
        let (solid, candidate, count) = (Cell::new(0), Cell::new(0), Cell::new(0usize));
        let mut rows: Vec<usize> = (0..N).collect();
        sort_as_power_bi(&mut rows, |&x, &y| {
            count.set(count.get() + 1);
            if value[x].get() == gas && value[y].get() == gas {
                let freeze = if x == candidate.get() { x } else { y };
                value[freeze].set(solid.get());
                solid.set(solid.get() + 1);
            }
            if value[x].get() == gas {
                candidate.set(x);
            } else if value[y].get() == gas {
                candidate.set(y);
            }
            value[x].get().cmp(&value[y].get())
        });
        assert!(count.get() < 120 * N, "{} comparisons", count.get());
    }
}
