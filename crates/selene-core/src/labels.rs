use std::collections::HashSet;

pub(crate) fn unique<'a>(name: &str, others: impl Iterator<Item = &'a str>) -> String {
    let name = name.trim();
    let taken: HashSet<_> = others.map(|value| value.trim().to_lowercase()).collect();
    if !taken.contains(&name.to_lowercase()) {
        return name.to_owned();
    }

    let base = name
        .strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
        .filter(|(base, n)| {
            n.parse::<u32>().is_ok_and(|n| n >= 2) && taken.contains(&base.to_lowercase())
        })
        .map_or(name, |(base, _)| base);

    let mut index = 2;
    loop {
        let suffix = format!(" ({index})");
        let prefix: String = base.chars().take(64 - suffix.len()).collect();
        let candidate = format!("{}{suffix}", prefix.trim_end());
        if !taken.contains(&candidate.to_lowercase()) {
            return candidate;
        }
        index += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_copies_without_changing_original_spelling() {
        let taken = [" ЛУНА ", "Луна (2)", "Луна (4)"];
        assert_eq!(unique("Луна", taken.into_iter()), "Луна (3)");
        assert_eq!(unique("Луна (2)", taken.into_iter()), "Луна (3)");
        assert_eq!(unique("Солнце ", taken.into_iter()), "Солнце");
        assert_eq!(
            unique("Мир (2026)", ["Мир (2026)"].into_iter()),
            "Мир (2026) (2)"
        );
    }

    #[test]
    fn keeps_the_suffix_within_the_name_limit() {
        let name = "я".repeat(64);
        let second = unique(&name, [name.as_str()].into_iter());
        assert_eq!(second.chars().count(), 64);
        assert!(second.ends_with(" (2)"));
        let third = unique(&name, [name.as_str(), second.as_str()].into_iter());
        assert!(third.ends_with(" (3)"));
    }
}
