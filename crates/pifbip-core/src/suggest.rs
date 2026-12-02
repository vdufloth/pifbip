//! Ordering and fuzzy ranking of destination subfolder names. Pure functions,
//! so front-ends can rank suggestions on every keystroke without touching
//! the (possibly remote) destination.

use fuzzy_matcher::FuzzyMatcher;
use fuzzy_matcher::skim::SkimMatcherV2;

/// Most recently used first (`recent[0]` = latest), then the rest
/// alphabetically. Recent names that no longer exist are dropped.
///
/// ```
/// use pifbip_core::suggest::order_by_recent;
/// let dirs = ["b", "a", "c"].map(String::from);
/// assert_eq!(order_by_recent(&dirs, &["c".into()]), ["c", "a", "b"]);
/// ```
pub fn order_by_recent(dirs: &[String], recent: &[String]) -> Vec<String> {
    let mut remaining = dirs.to_vec();
    remaining.sort();
    let mut ordered = Vec::with_capacity(remaining.len());
    for name in recent {
        if let Some(pos) = remaining.iter().position(|d| d == name) {
            ordered.push(remaining.remove(pos));
        }
    }
    ordered.extend(remaining);
    ordered
}

/// Fuzzy-rank `dirs` against `input`, best first; non-matches are dropped.
/// An empty input keeps `dirs` in its given order.
///
/// ```
/// use pifbip_core::suggest::rank_subdirs;
/// let dirs = vec!["vacation".to_string(), "invoices".to_string()];
/// assert_eq!(rank_subdirs(&dirs, "vac"), ["vacation"]);
/// ```
pub fn rank_subdirs(dirs: &[String], input: &str) -> Vec<String> {
    if input.is_empty() {
        return dirs.to_vec();
    }
    let matcher = SkimMatcherV2::default();
    let mut scored: Vec<(&String, i64)> = dirs
        .iter()
        .filter_map(|d| matcher.fuzzy_match(d, input).map(|score| (d, score)))
        .collect();
    // Stable sort keeps the recent-first order among equal scores.
    scored.sort_by_key(|entry| std::cmp::Reverse(entry.1));
    scored.into_iter().map(|(d, _)| d.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn recent_first_then_alphabetical_and_missing_recent_dropped() {
        let dirs = names(&["sports", "documents", "fruits", "instruments"]);
        let recent = names(&["sports", "fruits", "missing"]);
        assert_eq!(
            order_by_recent(&dirs, &recent),
            names(&["sports", "fruits", "documents", "instruments"])
        );
    }

    #[test]
    fn empty_input_keeps_order() {
        let dirs = names(&["z", "a"]);
        assert_eq!(rank_subdirs(&dirs, ""), dirs);
    }

    #[test]
    fn best_match_comes_first() {
        let dirs = names(&["vac-misc", "vacation-2026", "invoices"]);
        let ranked = rank_subdirs(&dirs, "vacation");
        assert_eq!(ranked.first().map(String::as_str), Some("vacation-2026"));
        assert!(!ranked.contains(&"invoices".to_string()));
    }
}
