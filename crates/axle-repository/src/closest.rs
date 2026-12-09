pub fn to<'a>(name: &str, candidates: impl Iterator<Item = &'a str>) -> Option<String> {
    let allowed = (name.chars().count() / 2).clamp(1, 3);
    candidates
        .map(|candidate| (distance(name, candidate), candidate))
        .filter(|(distance, _)| *distance <= allowed)
        .min()
        .map(|(_, candidate)| candidate.to_owned())
}

fn distance(left: &str, right: &str) -> usize {
    let right: Vec<char> = right.chars().collect();
    let mut row: Vec<usize> = (0..=right.len()).collect();
    for (i, from) in left.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, to) in right.iter().enumerate() {
            let replaced = diagonal + usize::from(from != *to);
            diagonal = row[j + 1];
            row[j + 1] = replaced.min(diagonal + 1).min(row[j] + 1);
        }
    }
    row[right.len()]
}

#[cfg(test)]
mod tests {
    use super::to;

    #[test]
    fn finds_the_closest_name() {
        let names = ["build", "test", "bundle"];
        assert_eq!(to("biuld", names.into_iter()), Some("build".to_owned()));
        assert_eq!(to("buld", names.into_iter()), Some("build".to_owned()));
        assert_eq!(to("tset", names.into_iter()), Some("test".to_owned()));
    }

    #[test]
    fn finds_nothing_close_to_an_unrelated_name() {
        assert_eq!(to("deploy", ["build", "test"].into_iter()), None);
    }
}
