//! A size in bytes for the journal: `1.4Gi`, `999`.

/// Shows `0` in the largest unit that leaves something before the point, one digit after it
/// (cut, not rounded, so 1023 KiB never reads as 1.0Mi).
pub(crate) struct SizeText(pub u64);

impl std::fmt::Display for SizeText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        const UNITS: [&str; 7] = ["", "Ki", "Mi", "Gi", "Ti", "Pi", "Ei"];
        let n = self.0.checked_ilog2().unwrap_or(0) / 10;
        if n == 0 {
            return write!(f, "{}", self.0);
        }
        let (whole, rest) = (self.0 >> (10 * n), self.0 & ((1 << (10 * n)) - 1));
        let tenth = (u128::from(rest) * 10) >> (10 * n);
        write!(f, "{whole}.{tenth}{}", UNITS[n as usize])
    }
}

#[cfg(test)]
mod tests {
    use super::SizeText;

    #[test]
    fn a_size_is_told_in_its_unit() {
        for (bytes, text) in [
            (0, "0"),
            (999, "999"),
            (1023, "1023"),
            (1024, "1.0Ki"),
            (1536, "1.5Ki"),
            (1024 * 1024 - 1, "1023.9Ki"),
            (42 * 1024 * 1024, "42.0Mi"),
            (1_503_238_553, "1.3Gi"),
            (u64::MAX, "15.9Ei"),
        ] {
            assert_eq!(SizeText(bytes).to_string(), text);
        }
    }
}
