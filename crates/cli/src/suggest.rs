use std::cmp::Ordering;

const MAX_DISTANCE: usize = 3;
const MIN_SIMILARITY: f64 = 0.4;

fn edit_distance(a: &[char], b: &[char]) -> usize {
    if a.len().abs_diff(b.len()) > MAX_DISTANCE {
        return a.len().max(b.len());
    }
    let mut distances = vec![vec![0; b.len() + 1]; a.len() + 1];
    for (i, row) in distances.iter_mut().enumerate() {
        row[0] = i;
    }
    distances[0] = (0..=b.len()).collect();
    for j in 1..=b.len() {
        for i in 1..=a.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut distance = (distances[i - 1][j] + 1)
                .min(distances[i][j - 1] + 1)
                .min(distances[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                distance = distance.min(distances[i - 2][j - 2] + 1);
            }
            distances[i][j] = distance;
        }
    }
    distances[a.len()][b.len()]
}

pub(crate) fn similar<'a>(word: &str, candidates: impl IntoIterator<Item = &'a str>) -> String {
    let prefix = if word.starts_with("--") { "--" } else { "" };
    let word: Vec<_> = word[prefix.len()..].chars().collect();
    let (mut found, mut best): (Vec<&str>, _) = (Vec::new(), MAX_DISTANCE);
    for candidate in candidates {
        let candidate = candidate.strip_prefix(prefix).unwrap_or(candidate);
        let letters: Vec<_> = candidate.chars().collect();
        if letters.len() <= 1 || found.contains(&candidate) {
            continue;
        }
        let distance = edit_distance(&word, &letters);
        let length = word.len().max(letters.len());
        if (length - distance) as f64 / length as f64 <= MIN_SIMILARITY {
            continue;
        }
        match distance.cmp(&best) {
            Ordering::Less => {
                best = distance;
                found = vec![candidate];
            }
            Ordering::Equal => found.push(candidate),
            Ordering::Greater => {}
        }
    }
    found.sort_by_key(|candidate| candidate.to_lowercase());
    let found: Vec<_> = found
        .iter()
        .map(|found| format!("{prefix}{found}"))
        .collect();
    match found.as_slice() {
        [] => String::new(),
        [found] => format!("\n(Did you mean {found}?)"),
        found => format!("\n(Did you mean one of {}?)", found.join(", ")),
    }
}
