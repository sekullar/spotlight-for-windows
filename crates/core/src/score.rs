/// Letters present in a normalised text, one bit per character (collisions are fine: it is only a pre-filter).
/// A name can only match a query when every bit of the query is also set in the name.
pub fn mask(s: &str) -> u64 {
    let mut m = 0u64;
    for c in s.chars() {
        m |= 1u64 << ((c as u32) & 63);
    }
    m
}

/// Match score of a normalised name `n` for a normalised query `q` (0 = no match). Port of `score` in the 1.x JavaScript.
pub fn score(n: &str, q: &str) -> i32 {
    if n == q {
        return 100;
    }
    if n.starts_with(q) {
        return 90;
    }
    // query at the start of a word (after a space, - _ or .)
    for (i, _) in n.match_indices(q) {
        if i > 0 && matches!(n.as_bytes()[i - 1], b' ' | b'-' | b'_' | b'.') {
            return 75;
        }
    }
    if n.contains(q) {
        return 60;
    }
    if q.chars().count() >= 2 {
        // letters of the query in order, with gaps costing points
        let mut hay = n.char_indices().map(|(_, c)| c).enumerate();
        let mut gaps = 0i32;
        let mut prev: i64 = -1;
        for ch in q.chars() {
            let mut found: Option<usize> = None;
            for (j, c) in hay.by_ref() {
                if c == ch {
                    found = Some(j);
                    break;
                }
            }
            let Some(j) = found else { return 0 };
            if prev >= 0 && j as i64 != prev + 1 {
                gaps += 1;
            }
            prev = j as i64;
        }
        return std::cmp::max(5, 35 - gaps * 4);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::score;

    #[test]
    fn tiers() {
        assert_eq!(score("chrome", "chrome"), 100);
        assert_eq!(score("chrome", "chr"), 90);
        assert_eq!(score("google chrome", "chrome"), 75);
        assert_eq!(score("my-chrome", "chrome"), 75);
        assert_eq!(score("xchromex", "chrome"), 60);
        assert_eq!(score("visual studio code", "vsc"), 35 - 2 * 4);
        assert_eq!(score("abc", "z"), 0);
    }
}
