//! Seasonal decorations among the placed models (Creo, #ideas 09/12/2026: "remove the
//! Christmas decorations from tactical or DND mode in duel; it blocks part of the
//! duelling area and my camera").
//!
//! Staff dress maps for a season with placed models ([`super`]'s `place` edits) from a
//! hub pack. They are drawn only, never solid, but they still stand in a duel's way
//! and between the camera and the player. While Tactical is on at any level (`cg_tactical`,
//! or `cg_tacticalDuel` in a duel), or Do not disturb is on in a duel
//! (`cg_doNotDisturb`, which `cg_doNotDisturbDuel` can turn on), the placed models from
//! the folders of [`FOLDERS`] are not drawn ([`crate::tactical::hides_decorations`]).
//! The rest of a map's edits (hidden props, remaps, lights, other placed models) stays.
//! The map editor's panel shows them all, so staff always see what they edit.
//!
//! A folder is an entry of [`FOLDERS`], one per pack, with why: supporting another
//! season's pack is a new entry, not code.

/// A folder whose placed models are decorations, and why.
pub(crate) struct Folder {
    /// The models' folder, as an edit names them, ending in `/`.
    pub(crate) path: &'static str,
    /// What the pack is and where it comes from.
    #[allow(dead_code)]
    pub(crate) why: &'static str,
}

/// Every decoration folder.
pub(crate) const FOLDERS: &[Folder] = &[Folder {
    path: "models/map_objects/sjk_xmas/",
    why: "Kushina's Christmas props, the hub pack sjk_xmas (04/12/2026), placed by staff in \
          Christmas map edits for the season",
}];

/// Whether `model` (a placed edit's MD3 path) is a decoration.
pub(crate) fn is_decoration(model: &str) -> bool {
    let model = model.replace('\\', "/");
    FOLDERS.iter().any(|folder| {
        model
            .get(..folder.path.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(folder.path))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_christmas_pack_is_a_decoration_and_nothing_else() {
        assert!(is_decoration(
            "models/map_objects/sjk_xmas/tree_lowpoly.md3"
        ));
        assert!(is_decoration("Models\\Map_Objects\\SJK_Xmas\\gift.md3"));
        assert!(!is_decoration("models/map_objects/imperial/crate.md3"));
        assert!(!is_decoration("models/map_objects/sjk_xmas.md3"));
        for folder in FOLDERS {
            assert!(folder.path.ends_with('/'), "{}", folder.path);
            assert!(!folder.why.is_empty());
        }
    }
}
