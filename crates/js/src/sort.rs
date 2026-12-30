use std::{cell::OnceCell, mem};

use cargohold_contracts::Result;

const RUN: usize = 64;

pub(crate) fn sort<T>(items: &mut Vec<T>, order: &impl Fn(&T, &T) -> f64) {
    if items.len() < RUN {
        return insert(items, order);
    }
    let mut last = items.split_off(items.len() / 2);
    let mut first = mem::take(items);
    sort(&mut first, order);
    sort(&mut last, order);
    let (mut first, mut last) = (first.into_iter().peekable(), last.into_iter().peekable());
    while let (Some(one), Some(two)) = (first.peek(), last.peek()) {
        let is_later = order(two, one) < 0.0;
        items.extend(if is_later { last.next() } else { first.next() });
    }
    items.extend(first.chain(last));
}

pub(crate) fn try_sort<T>(
    items: &mut Vec<T>,
    order: &impl Fn(&T, &T) -> Result<f64>,
) -> Result<()> {
    let failure = OnceCell::new();
    sort(items, &|one, two| match failure.get() {
        Some(_) => 0.0,
        None => order(one, two).unwrap_or_else(|error| {
            let _ = failure.set(error);
            0.0
        }),
    });
    failure.into_inner().map_or(Ok(()), Err)
}

fn insert<T>(items: &mut [T], order: &impl Fn(&T, &T) -> f64) {
    let is_falling = |at: usize| order(&items[at], &items[at - 1]) < 0.0;
    if items.len() < 2 {
        return;
    }
    let falls = is_falling(1);
    let run = (2..items.len()).find(|at| is_falling(*at) != falls);
    let run = run.unwrap_or(items.len());
    if falls {
        items[..run].reverse();
    }
    for at in run..items.len() {
        let (mut left, mut right) = (0, at);
        while left < right {
            let middle = usize::midpoint(left, right);
            match order(&items[at], &items[middle]) < 0.0 {
                true => right = middle,
                false => left = middle + 1,
            }
        }
        items[left..=at].rotate_right(1);
    }
}
