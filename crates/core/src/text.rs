use unicode_normalization::UnicodeNormalization;

/// Search form of a name: lower case, dotless i folded to i, accents removed. Same as `norm` in the 1.x JavaScript.
pub fn norm(s: &str) -> String {
    s.to_lowercase()
        .replace('ı', "i")
        .nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::norm;

    #[test]
    fn folds_turkish_and_accents() {
        assert_eq!(norm("ÇIKIŞ"), "cikis");
        assert_eq!(norm("İstanbul"), "istanbul");
        assert_eq!(norm("Şu Ğüzel ö"), "su guzel o");
        assert_eq!(norm("café"), "cafe");
    }
}
