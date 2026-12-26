//! Seasons of map edits (Sol, 10/12/2026: "make all the stuffs Kushina pushed recently on
//! map edit a new thing, seasonal edits (xmas theme), allow an ez toggle for people to just
//! toggle off that part of the edits").
//!
//! An edit belongs to a season or to the whole year. A seasonal edit is drawn only while
//! `cg_mapEditsSeasonal` is on (Settings > Game, "Seasonal decorations", on by default):
//! off, its placed model, hidden prop or surface, remap, shown face, weather, light or lamp
//! is not applied, and the map's other edits stay. Tactical, and Do not disturb in a duel,
//! also leave out the seasonal placed models (Creo, #ideas 09/12/2026: the Christmas props
//! stood in a duel's way; [`crate::tactical::hides_decorations`]). The map editor's panel
//! shows every edit, so staff always see what they edit.
//!
//! An edit's season is, in order ([`of`]):
//! - its own `season` field ([`super::document::Edit::season`]), which the editor writes
//!   (`mapedit_season`) and publishing carries to the hub; an empty one says "the whole
//!   year" (an edit of a season's folder kept all year);
//! - else the season of the folder its placed model comes from ([`Season::folders`]);
//! - else the season of an edit published before the field existed ([`Season::edits`]).
//!
//! The seasons are [`SEASONS`], one entry each with why: a new season is an entry, not
//! code. A season a newer client knows and this one does not is still a season here
//! (its edits go with the toggle), named by its id.

use super::document::{Document, Edit};

/// One season.
pub(crate) struct Season {
    /// What an edit's `season` field says (`xmas`).
    pub(crate) id: &'static str,
    /// What the editor and the edits list call it.
    pub(crate) name: &'static str,
    /// Folders whose placed models belong to it, as an edit names them, each ending in
    /// `/`.
    pub(crate) folders: &'static [&'static str],
    /// Edits of it published before edits carried their season, which no folder tells.
    pub(crate) edits: &'static [Pinned],
    /// Its first and last day, `(month, day)`, on this computer's clock (it may run over
    /// the new year). The map's edits do not ask: they are taken off the hub instead.
    pub(crate) days: [(u8, u8); 2],
    /// Whether light snow falls over the SJK UI's main page in it
    /// ([`crate::menu::sjk::effects::snow`]).
    pub(crate) snow: bool,
    /// What the season is and where it comes from.
    #[allow(dead_code)]
    pub(crate) why: &'static str,
}

impl Season {
    /// Whether it is on at `(month, day)`.
    fn covers(&self, day: (u8, u8)) -> bool {
        let [first, last] = self.days;
        if first <= last {
            (first..=last).contains(&day)
        } else {
            day >= first || day <= last
        }
    }
}

/// One edit of a season, by its map, its BSP checksum and its id (ids are kept when a
/// document is saved again), with the evidence.
pub(crate) struct Pinned {
    pub(crate) map: &'static str,
    pub(crate) checksum: i32,
    pub(crate) id: u32,
    #[allow(dead_code)]
    pub(crate) why: &'static str,
}

/// Every season.
pub(crate) const SEASONS: &[Season] = &[Season {
    id: "xmas",
    name: "Christmas",
    folders: &["models/map_objects/sjk_xmas/"],
    edits: &[Pinned {
        map: "t1_danger",
        checksum: 658_704_424,
        id: 1,
        why: "snow and wind weather, the first edit of the document whose 32 others are \
              sjk_xmas props, all published 04/12/2026 in Kushina's Christmas session (hub \
              revision 7 read 10/12/2026)",
    }],
    days: [(12, 1), (1, 6)],
    snow: true,
    why: "Kushina's Christmas decorations: the hub pack sjk_xmas (04/12/2026, 24 props) \
          placed on 12 maps from 04/12/2026, temporary (Sol: the pack leaves the hub after \
          the season)",
}];

/// The season called `id`, when this client knows it.
pub(crate) fn find(id: &str) -> Option<&'static Season> {
    SEASONS
        .iter()
        .find(|season| season.id.eq_ignore_ascii_case(id))
}

/// The season on at `month` and `day`, if any.
pub(crate) fn on(month: u8, day: u8) -> Option<&'static Season> {
    SEASONS.iter().find(|season| season.covers((month, day)))
}

/// What the editor and the edits list call season `id`: its name, or the id of a season
/// this client does not know.
pub(crate) fn name(id: &str) -> &str {
    find(id).map_or(id, |season| season.name)
}

/// The season of `edit` in `document` (see the module's order), `None` for the whole
/// year.
pub(crate) fn of<'a>(edit: &'a Edit, document: &Document) -> Option<&'a str> {
    if let Some(own) = &edit.season {
        return (!own.is_empty()).then_some(own.as_str());
    }
    derived(edit, document)
}

/// The season after `season` in the editor's choice: the whole year, then each of
/// [`SEASONS`] in turn.
pub(crate) fn next(season: Option<&str>) -> Option<&'static str> {
    let at = season.and_then(|id| SEASONS.iter().position(|season| season.id == id));
    match at {
        None => SEASONS.first().map(|season| season.id),
        Some(index) => SEASONS.get(index + 1).map(|season| season.id),
    }
}

/// The season `edit` has without its own field: its placed model's folder's, or its
/// entry's in a season's [`Season::edits`].
pub(crate) fn derived(edit: &Edit, document: &Document) -> Option<&'static str> {
    let model = match &edit.kind {
        super::document::Kind::Place { model, .. } => Some(model.replace('\\', "/")),
        _ => None,
    };
    SEASONS
        .iter()
        .find(|season| {
            model.as_deref().is_some_and(|model| {
                season.folders.iter().any(|folder| {
                    model
                        .get(..folder.len())
                        .is_some_and(|start| start.eq_ignore_ascii_case(folder))
                })
            }) || season.edits.iter().any(|pinned| {
                pinned.id == edit.id
                    && pinned.checksum == document.checksum
                    && pinned.map.eq_ignore_ascii_case(&document.map)
            })
        })
        .map(|season| season.id)
}

/// `document` without its seasonal edits: what is applied while seasonal decorations
/// are off.
pub(crate) fn out_of_season(document: &Document) -> Document {
    let mut shown = Document::new(&document.map, document.checksum);
    shown.revision = document.revision;
    shown.unpublished = document.unpublished;
    shown.edits = document
        .edits
        .iter()
        .filter(|edit| of(edit, document).is_none())
        .cloned()
        .collect();
    shown
}

/// Write each edit's season into its own field where only its folder or a pinned entry
/// gave it, so what is published says it (publishing does this): a client that reads
/// the field needs neither the folder nor the entry. Answers how many it wrote.
pub(crate) fn stamp(document: &mut Document) -> usize {
    let found: Vec<(usize, &'static str)> = document
        .edits
        .iter()
        .enumerate()
        .filter(|(_, edit)| edit.season.is_none())
        .filter_map(|(index, edit)| derived(edit, document).map(|season| (index, season)))
        .collect();
    for (index, season) in &found {
        document.edits[*index].season = Some((*season).to_owned());
    }
    found.len()
}

#[cfg(test)]
mod tests {
    use super::super::document::Kind;
    use super::*;

    fn place(model: &str) -> Kind {
        Kind::Place {
            model: model.into(),
            origin: [0.0; 3],
            angles: [0.0; 3],
            scale: [1.0; 3],
        }
    }

    #[test]
    fn the_christmas_folder_is_a_season_and_nothing_else() {
        let mut document = Document::new("mp/ffa3", 1);
        let tree = document.add(place("models/map_objects/sjk_xmas/tree_lowpoly.md3"), None);
        let gift = document.add(place("Models\\Map_Objects\\SJK_Xmas\\gift.md3"), None);
        let crate_ = document.add(place("models/map_objects/imperial/crate.md3"), None);
        let near = document.add(place("models/map_objects/sjk_xmas.md3"), None);
        let season = |id: u32| {
            let edit = document.edits.iter().find(|edit| edit.id == id).unwrap();
            of(edit, &document)
        };
        assert_eq!(season(tree), Some("xmas"));
        assert_eq!(season(gift), Some("xmas"));
        assert_eq!(season(crate_), None);
        assert_eq!(season(near), None);
        for season in SEASONS {
            assert!(!season.why.is_empty() && !season.name.is_empty());
            assert!(season.folders.iter().all(|folder| folder.ends_with('/')));
            assert!(season.edits.iter().all(|pinned| !pinned.why.is_empty()));
            assert_eq!(find(season.id).map(|found| found.id), Some(season.id));
        }
        assert_eq!(name("xmas"), "Christmas");
        assert_eq!(next(None), Some("xmas"));
        assert_eq!(next(Some("xmas")), None, "after the last, the whole year");
        assert_eq!(
            name("halloween"),
            "halloween",
            "a season this client does not know"
        );
    }

    /// An edit's own field wins: a season of its own (one this client may not know), or
    /// the whole year for a model of a season's folder.
    #[test]
    fn an_edits_own_season_wins() {
        let mut document = Document::new("mp/ffa3", 1);
        let remap = document.add(
            Kind::Remap {
                from: "textures/a".into(),
                to: "textures/snow".into(),
            },
            None,
        );
        let tree = document.add(place("models/map_objects/sjk_xmas/tree.md3"), None);
        document.get_mut(remap).unwrap().season = Some("halloween".into());
        document.get_mut(tree).unwrap().season = Some(String::new());
        assert_eq!(of(&document.edits[0], &document), Some("halloween"));
        assert_eq!(of(&document.edits[1], &document), None);
    }

    /// The pinned edits are seasonal on their map and checksum only.
    #[test]
    fn a_pinned_edit_is_seasonal_on_its_map_only() {
        let weather = Kind::Weather {
            commands: vec!["snow".into(), "wind".into()],
        };
        let mut danger = Document::new("t1_danger", 658_704_424);
        danger.add(weather.clone(), None);
        assert_eq!(of(&danger.edits[0], &danger), Some("xmas"));
        let mut other = Document::new("t1_danger", 5);
        other.add(weather, None);
        assert_eq!(of(&other.edits[0], &other), None);
    }

    /// Out of season, a document keeps its other edits; stamping writes the derived
    /// seasons into the edits, which then read the same everywhere.
    #[test]
    fn out_of_season_keeps_the_rest_and_stamping_writes_the_field() {
        let mut document = Document::new("mp/ffa3", 1);
        document.add(place("models/map_objects/sjk_xmas/tree.md3"), None);
        let kept = document.add(place("models/map_objects/imperial/crate.md3"), None);
        let snow = document.add(
            Kind::Remap {
                from: "textures/a".into(),
                to: "textures/snow".into(),
            },
            None,
        );
        document.get_mut(snow).unwrap().season = Some("xmas".into());
        let shown = out_of_season(&document);
        assert_eq!(
            shown.edits.iter().map(|edit| edit.id).collect::<Vec<_>>(),
            [kept]
        );
        assert_eq!((shown.map.as_str(), shown.checksum), ("mp/ffa3", 1));
        assert_eq!(stamp(&mut document), 1);
        assert_eq!(document.edits[0].season.as_deref(), Some("xmas"));
        assert_eq!(document.edits[1].season, None);
        assert_eq!(stamp(&mut document), 0, "once written, nothing to write");
    }
}
