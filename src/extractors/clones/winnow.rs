//! Rabin-Karp window hashes and winnowing.
//!
//! The hash of the `window` tokens starting at `i` is the polynomial
//! `t[i]*B^(W-1) + ... + t[i+W-1]` modulo 2^64, rolled one token at a time. A
//! finalizer mixes the polynomial's weak low bits. Winnowing (Schleimer,
//! Wilkerson, Aiken 2003) then keeps the smallest hash of every run of
//! `winnow` consecutive window hashes, the rightmost on a tie, and records a
//! fingerprint only when the chosen position changes. Any run of at least
//! `window + winnow - 1` equal tokens shares at least one fingerprint with its
//! copy, and the number kept is about `2 / (winnow + 1)` of the windows.

use std::collections::VecDeque;

/// An odd multiplier: odd keeps the multiplication a bijection mod 2^64.
const BASE: u64 = 0x9e37_79b9_7f4a_7c15 | 1;

/// splitmix64's finalizer.
fn mix(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// The hash of every window of `window` tokens, in order. `seed` keeps hashes
/// of different language pools apart.
pub(super) fn window_hashes(tokens: &[u64], window: usize, seed: u64) -> Vec<u64> {
    if window == 0 || tokens.len() < window {
        return Vec::new();
    }
    let top = (0..window - 1).fold(1u64, |p, _| p.wrapping_mul(BASE));
    let mut hash = tokens[..window]
        .iter()
        .fold(0u64, |h, &t| h.wrapping_mul(BASE).wrapping_add(mix(t)));
    let mut out = Vec::with_capacity(tokens.len() - window + 1);
    out.push(mix(hash ^ seed));
    for i in window..tokens.len() {
        let leaving = mix(tokens[i - window]).wrapping_mul(top);
        hash = hash
            .wrapping_sub(leaving)
            .wrapping_mul(BASE)
            .wrapping_add(mix(tokens[i]));
        out.push(mix(hash ^ seed));
    }
    out
}

/// The selected `(hash, window start)` pairs. A file with fewer than `winnow`
/// windows is one run.
pub(super) fn winnow(hashes: &[u64], winnow: usize) -> Vec<(u64, u32)> {
    let mut selected: Vec<(u64, u32)> = Vec::new();
    if hashes.is_empty() {
        return selected;
    }
    let width = winnow.clamp(1, hashes.len());
    let mut candidates: VecDeque<usize> = VecDeque::new();
    let mut last: Option<usize> = None;
    for (i, &h) in hashes.iter().enumerate() {
        while candidates.back().is_some_and(|&b| hashes[b] >= h) {
            candidates.pop_back();
        }
        candidates.push_back(i);
        if candidates.front().is_some_and(|&f| f + width <= i) {
            candidates.pop_front();
        }
        if i + 1 >= width {
            let at = *candidates.front().expect("a candidate is always left");
            if last != Some(at) {
                selected.push((hashes[at], at as u32));
                last = Some(at);
            }
        }
    }
    selected
}

#[cfg(test)]
mod tests {
    use super::{mix, window_hashes, winnow};

    fn stream(n: usize, salt: u64) -> Vec<u64> {
        (0..n as u64).map(|i| mix(i ^ salt)).collect()
    }

    #[test]
    fn rolling_matches_hashing_each_window_from_scratch() {
        let tokens = stream(200, 1);
        let rolled = window_hashes(&tokens, 17, 5);
        assert_eq!(rolled.len(), 200 - 17 + 1);
        for (i, h) in rolled.iter().enumerate() {
            assert_eq!(window_hashes(&tokens[i..i + 17], 17, 5), vec![*h]);
        }
    }

    #[test]
    fn short_input_has_no_windows() {
        assert!(window_hashes(&stream(9, 0), 10, 0).is_empty());
        assert!(window_hashes(&stream(9, 0), 0, 0).is_empty());
    }

    #[test]
    fn the_seed_changes_every_hash() {
        let tokens = stream(40, 2);
        let a = window_hashes(&tokens, 10, 1);
        let b = window_hashes(&tokens, 10, 2);
        assert!(a.iter().zip(&b).all(|(x, y)| x != y));
    }

    #[test]
    fn winnowing_picks_the_minimum_of_every_run_and_leaves_no_gap() {
        let hashes: Vec<u64> = stream(300, 3).iter().map(|&t| mix(t)).collect();
        let w = 6;
        let picked = winnow(&hashes, w);
        let positions: Vec<usize> = picked.iter().map(|p| p.1 as usize).collect();
        for start in 0..=hashes.len() - w {
            let run = &hashes[start..start + w];
            let min = *run.iter().min().unwrap();
            assert!(
                positions
                    .iter()
                    .any(|&p| p >= start && p < start + w && hashes[p] == min),
                "run at {start} has no selected minimum"
            );
        }
        assert!(positions.windows(2).all(|p| p[0] < p[1]));
        assert!(picked.len() < hashes.len() / 2);
    }

    #[test]
    fn a_copied_block_shares_a_fingerprint_whatever_surrounds_it() {
        let (window, w) = (10, 5);
        let block = stream(window + w - 1, 9);
        let mut one = stream(37, 100);
        one.extend(&block);
        one.extend(stream(11, 101));
        let mut two = stream(5, 200);
        two.extend(&block);
        two.extend(stream(60, 201));
        let pick = |t: &[u64]| -> Vec<u64> {
            winnow(&window_hashes(t, window, 0), w)
                .into_iter()
                .map(|p| p.0)
                .collect()
        };
        let (a, b) = (pick(&one), pick(&two));
        assert!(a.iter().any(|h| b.contains(h)));
    }

    #[test]
    fn fewer_windows_than_the_run_is_one_run() {
        let hashes = [9, 4, 7];
        assert_eq!(winnow(&hashes, 8), vec![(4, 1)]);
        assert!(winnow(&[], 4).is_empty());
    }
}
