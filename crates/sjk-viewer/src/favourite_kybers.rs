//! The player's favourite kybers kept on this PC (`docs/sjk-ui.md`, Collection, "Marks";
//! 18/12/2026, Creo's idea: "I have to type the name of my old saber after every time I try
//! on a new one"). The star of the Kybers page, the Forge and the trade picker reads them
//! from [`CVAR`] while the hub keeps no marks of its own (its economy does not say
//! [`sjk_identity::MARKS_ABILITY`]); a hub that keeps them keeps the favourites there, as
//! before.
//!
//! [`CVAR`] holds one blade skin id a word (`saber_storm saber_sun`), sorted, each once, so
//! the same favourites are always the same text, as `cg_saberSkinOptions` keeps its words
//! ([`crate::saber_skin_options`]). A word that names no kyber this build knows (one a later
//! build adds, a typo) is kept as it is and simply shows nothing.

/// Archived: the favourite kybers, blade skin ids separated by spaces.
pub(crate) const CVAR: &str = "cg_favouriteKybers";

/// The ids `setting` names, sorted, each once, unknown ones included.
pub(crate) fn ids(setting: &str) -> Vec<&str> {
    let mut ids: Vec<&str> = setting.split_whitespace().collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// `setting` with kyber `id` starred (`on`) or not: its word there once or gone, the
/// others (unknown ones too) kept, sorted, each once.
pub(crate) fn with(setting: &str, id: &str, on: bool) -> String {
    let id = id.trim();
    let mut words: Vec<&str> = setting
        .split_whitespace()
        .filter(|word| *word != id)
        .collect();
    if on && !id.is_empty() {
        words.push(id);
    }
    words.sort_unstable();
    words.dedup();
    words.join(" ")
}

/// A cheap stamp of `setting`'s words, so a page reads the favourites again only when they
/// changed (FNV-1a over the words, spaces folded).
pub(crate) fn stamp(setting: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for word in setting.split_whitespace() {
        for byte in word.bytes().chain(std::iter::once(b' ')) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words come back sorted, each once, an unknown id among them.
    #[test]
    fn the_setting_reads_sorted_once_each_unknown_kept() {
        assert_eq!(
            ids("  saber_sun saber_storm\tsaber_sun saber_from_later  "),
            ["saber_from_later", "saber_storm", "saber_sun"]
        );
        assert!(ids("").is_empty() && ids("   ").is_empty());
    }

    /// Starring adds the id once, sorted; unstarring takes it away; other words, unknown
    /// ones too, stay.
    #[test]
    fn starring_keeps_one_sorted_word_and_the_rest() {
        let on = with("saber_void saber_from_later", "saber_aurora", true);
        assert_eq!(on, "saber_aurora saber_from_later saber_void");
        assert_eq!(with(&on, "saber_aurora", true), on, "twice is once");
        assert_eq!(
            with(&on, "saber_aurora", false),
            "saber_from_later saber_void"
        );
        assert_eq!(with("saber_void", "saber_sun", false), "saber_void");
        assert_eq!(
            with("b a a", "c", true),
            "a b c",
            "an untidy setting tidied"
        );
        assert_eq!(with("", "", true), "", "no empty word");
    }

    /// The stamp changes with the words, not with how they are spaced.
    #[test]
    fn the_stamp_follows_the_words() {
        assert_eq!(
            stamp("saber_sun saber_void"),
            stamp(" saber_sun   saber_void ")
        );
        assert_ne!(stamp("saber_sun"), stamp("saber_void"));
        assert_ne!(stamp("saber_sun"), stamp(""));
        assert_ne!(stamp("ab c"), stamp("a bc"));
    }
}
