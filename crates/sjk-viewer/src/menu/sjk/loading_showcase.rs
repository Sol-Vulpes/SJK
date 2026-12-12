//! What the SJK UI's loading screen shows of the player (`docs/sjk-ui.md`, Loading): the
//! kyber they wear, a few things of their collection as small lit tiles, a tip, and the
//! stage light their model stands in.
//!
//! Nothing here reads a file or waits: what the player holds is taken from the identity
//! service's snapshot in memory once, as a join starts ([`gather_now`]), the settings it
//! needs are followed twice a second with the profile card's ([`refresh`]), and every
//! picture is one the client already has (the toys' quick wheel icons) or one that comes
//! when it comes (the kyber's still, [`crate::blade_stills`]): until then a tile shows
//! its words alone.

use super::effects::{self, elements};
use super::loading_tips::{LINE_CHARS, Tip, mix};
use super::{Frame, color, text, wrap};
use crate::menu_widgets::{MenuCanvas, TextFamily};
use crate::unlockables::Rarity;
use sjk_ui::{Color, DrawCommand, FontWeight, TextAlign, TextureId};
use std::sync::{Mutex, MutexGuard};

/// What a tile shows: the kind of thing it is.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Kind {
    Kyber,
    Tag,
    Finisher,
    Medal,
    Card,
    Toy,
}

impl Kind {
    /// The word over the tile's name.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Kyber => "Kyber",
            Self::Tag => "Tag",
            Self::Finisher => "Finisher",
            Self::Medal => "Medal",
            Self::Card => "Card",
            Self::Toy => "Toy",
        }
    }
}

/// One thing of the player's collection, as a tile shows it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Item {
    pub(crate) kind: Kind,
    pub(crate) name: String,
    /// Its tier, rank or finish in words ("Legendary", "Rank III Engraved"), or empty.
    pub(crate) detail: &'static str,
    /// Its tier's, medal's or card's colour: the tile's light.
    pub(crate) colour: Color,
    /// A picture the client already holds (a toy's icon).
    pub(crate) picture: Option<TextureId>,
}

/// The blade the player wears.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kyber {
    /// A kyber of the catalogue their profile holds (`cg_saberSkin`).
    Skin {
        id: &'static str,
        name: &'static str,
        number: u16,
        tier: Rarity,
    },
    /// The stock blade in its colour's word ([`super::blade_name`]).
    Stock { word: &'static str },
}

impl Default for Kyber {
    fn default() -> Self {
        Self::Stock { word: "blue" }
    }
}

/// What the screen may show of the player for one join.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Held {
    pub(crate) kyber: Kyber,
    /// The tag they wear (`cg_tag`, as the Collection's Tags tab has it), the middle
    /// tile's ([`pick`]); `None` for one this client does not know.
    pub(crate) tag: Option<Item>,
    /// Their things, a few of each kind at most ([`PER_KIND`]).
    pub(crate) items: Vec<Item>,
}

/// The most things of one kind [`gather`] keeps: enough for a choice, few enough that a
/// profile holding everything costs nothing.
const PER_KIND: usize = 24;
/// Tiles the screen shows.
pub(crate) const TILES: usize = 3;

/// The settings the screen follows ([`refresh`]).
#[derive(Debug)]
struct Inputs {
    enabled: bool,
    skin: String,
    tag: String,
    word: &'static str,
}

static INPUTS: Mutex<Inputs> = Mutex::new(Inputs {
    enabled: false,
    skin: String::new(),
    tag: String::new(),
    word: "blue",
});

fn inputs() -> MutexGuard<'static, Inputs> {
    INPUTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Follow the settings the kyber and the tag are read from (`cl_identity`,
/// `cg_saberSkin`, `color1`, `cg_tag`); called twice a second with the profile card's
/// refresh.
pub(crate) fn refresh(console: &crate::console::ViewerConsole) {
    let enabled = console.bool_cvar("cl_identity") == Some(true);
    let skin = console
        .text_value(crate::unlockables::SABER_SKIN_CVAR)
        .unwrap_or_default();
    let tag = console.text_value(crate::tags::CVAR).unwrap_or_default();
    let word = super::blade_name(console);
    let mut inputs = inputs();
    inputs.enabled = enabled;
    inputs.word = word;
    if inputs.skin != skin {
        inputs.skin.clear();
        inputs.skin.push_str(skin);
    }
    if inputs.tag != tag {
        inputs.tag.clear();
        inputs.tag.push_str(tag);
    }
}

/// What the player holds now, from the identity service's snapshot in memory: read once
/// as a join starts.
pub(crate) fn gather_now() -> Held {
    #[cfg(test)]
    if let Some(held) = PRETEND
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
    {
        return held;
    }
    let inputs = inputs();
    crate::player_identity::with_snapshot(|snapshot| {
        gather(
            inputs.enabled,
            Some(snapshot),
            &inputs.skin,
            &inputs.tag,
            inputs.word,
        )
    })
    .unwrap_or_else(|| gather(inputs.enabled, None, &inputs.skin, &inputs.tag, inputs.word))
}

/// What the world shots and tests have [`gather_now`] give instead of the snapshot.
#[cfg(test)]
pub(crate) static PRETEND: Mutex<Option<Held>> = Mutex::new(None);

/// What a player holds, with the identity `enabled` and the service's `snapshot`,
/// wearing blade skin `skin` (`cg_saberSkin`) on a stock blade of colour `word` and tag
/// `tag` (`cg_tag`).
pub(crate) fn gather(
    enabled: bool,
    snapshot: Option<&sjk_identity::Snapshot>,
    skin: &str,
    tag: &str,
    word: &'static str,
) -> Held {
    let worn_tag = worn_tag(tag);
    let worn = crate::unlockables::Holdings::of(enabled, snapshot).worn_blade_skin(skin);
    let kyber = worn.map_or(Kyber::Stock { word }, |skin| Kyber::Skin {
        id: skin.id,
        name: skin.name,
        number: skin.number,
        tier: skin.tier,
    });
    let me = snapshot
        .filter(|_| enabled)
        .and_then(|snapshot| snapshot.me.as_ref());
    let mut items = Vec::new();
    let mut counts = std::collections::HashMap::new();
    let mut add = |items: &mut Vec<Item>, item: Item| {
        let count = counts.entry(item.kind).or_insert(0_usize);
        if *count < PER_KIND {
            *count += 1;
            items.push(item);
        }
    };
    if let Some(me) = me {
        for award in crate::medals::awards(&me.medals) {
            add(
                &mut items,
                Item {
                    kind: Kind::Medal,
                    name: award.label(),
                    detail: award.rank.title(),
                    colour: award.medal.glow(),
                    picture: None,
                },
            );
        }
        for unlock in me.unlocks.iter().filter(|unlock| unlock.count > 0) {
            // Tags are left out: the worn one has its own tile.
            let (kind, name, tier) = if let Some(finisher) = crate::finishers::get(&unlock.id) {
                (Kind::Finisher, finisher.name, finisher.tier)
            } else if let Some(blade) = crate::unlockables::blade_skin(&unlock.id)
                && worn.is_none_or(|worn| worn.id != blade.id)
            {
                (Kind::Kyber, blade.name, blade.tier)
            } else {
                continue;
            };
            add(&mut items, tier_item(kind, name, tier));
        }
        let faces = crate::cards::faces::current();
        for stack in crate::cards::stacks(&me.cards) {
            add(
                &mut items,
                Item {
                    kind: Kind::Card,
                    name: stack.name_in(&faces),
                    detail: stack.finish.name,
                    colour: stack.rarity.colour_alpha(1.0),
                    picture: None,
                },
            );
        }
    }
    // The toys, everyone's.
    for (name, picture) in (0..).map_while(crate::console::collection_panel::toys::shown) {
        add(
            &mut items,
            Item {
                kind: Kind::Toy,
                name: name.to_owned(),
                detail: "",
                colour: color::gold(),
                picture: Some(picture),
            },
        );
    }
    Held {
        kyber,
        tag: worn_tag,
        items,
    }
}

/// The tile of the tag `cg_tag` names (`id`), the default when it is empty, as the
/// Collection's Tags tab reads it: a tag's name, tier and picture, a card's title, kind
/// and colour, a GIF tag as "GIF". `None` for the blank tag or an id this client does
/// not know.
fn worn_tag(id: &str) -> Option<Item> {
    let id = match id.trim() {
        "" => crate::tags::DEFAULT,
        id => id,
    };
    if !crate::tags::stickable(id) {
        return None;
    }
    if let Some(tag) = crate::tags::get(id) {
        return Some(Item {
            picture: crate::tag_icons::texture(tag.id),
            ..tier_item(Kind::Tag, shown_tag(tag.name), tag.tier)
        });
    }
    if crate::tags::gif_id(id).is_some() {
        return Some(Item {
            kind: Kind::Tag,
            name: "GIF".to_owned(),
            detail: "GIF tag",
            colour: Rarity::Rare.colour(),
            picture: None,
        });
    }
    let faces = crate::cards::faces::current();
    let (_, face) = faces.find(id)?;
    Some(Item {
        kind: Kind::Tag,
        name: face.name.clone(),
        detail: face.kind.name(),
        colour: face.tone().colour,
        picture: None,
    })
}

/// The middle tile when no tag this client knows is worn: "Tag" over "None", unlit.
fn no_tag() -> Item {
    Item {
        kind: Kind::Tag,
        name: "None".to_owned(),
        detail: "",
        colour: color::quiet(),
        picture: None,
    }
}

/// A tag's name on its tile, which already says "Tag": "GG" for "GG tag".
fn shown_tag(name: &str) -> &str {
    name.strip_suffix(" tag").unwrap_or(name)
}

fn tier_item(kind: Kind, name: &str, tier: Rarity) -> Item {
    Item {
        kind,
        name: name.to_owned(),
        detail: tier.label(),
        colour: tier.colour(),
        picture: None,
    }
}

/// The [`TILES`] things of `held` a join with `seed` shows: the tag worn in the middle
/// ("None" when no tag is), and round it the others, each of another kind where it can
/// (the toys, everyone's, only when the player holds too few kinds of their own), at
/// random within its kind. No other tag shows beside the worn one.
pub(crate) fn pick(held: &Held, seed: u64) -> Vec<Item> {
    let mut picked = pick_others(held, seed, TILES - 1);
    let tag = held.tag.clone().unwrap_or_else(no_tag);
    picked.insert(picked.len().min(1), tag);
    picked
}

/// `count` things of `held` but its tags, for [`pick`].
fn pick_others(held: &Held, seed: u64, count: usize) -> Vec<Item> {
    let mut kinds: Vec<Kind> = Vec::with_capacity(6);
    for item in held.items.iter().filter(|item| item.kind != Kind::Tag) {
        if !kinds.contains(&item.kind) {
            kinds.push(item.kind);
        }
    }
    // Shuffled by the seed, the toys last.
    kinds.sort_by_key(|kind| (*kind == Kind::Toy, mix(seed ^ ((*kind as u64) << 8))));
    let mut picked: Vec<Item> = Vec::with_capacity(count);
    let mut round = 0;
    while picked.len() < count && round < count {
        for kind in &kinds {
            if picked.len() == count {
                break;
            }
            let of_kind: Vec<&Item> = held
                .items
                .iter()
                .filter(|item| item.kind == *kind)
                .filter(|item| !picked.contains(item))
                .collect();
            if of_kind.is_empty() {
                continue;
            }
            let at = mix(seed.wrapping_add(round as u64 * 31) ^ (*kind as u64)) as usize;
            picked.push(of_kind[at % of_kind.len()].clone());
        }
        round += 1;
    }
    picked
}

fn push(ui: &mut MenuCanvas, command: DrawCommand) {
    let _ = ui.draw_list_mut().push(command);
}

/// How far an entrance has come at `seconds` after the screen began, starting `delay` in
/// and taking `length`, eased out; whole at once with the effects off.
pub(crate) fn entrance(seconds: f32, delay: f32, length: f32) -> f32 {
    if !effects::enabled() {
        return 1.0;
    }
    let t = ((seconds - delay) / length).clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// The stage the player's model stands on over `area` (frame pixels): a lamp hanging
/// over it, its cone falling on the model, and a pool of light at `feet` (frame pixels
/// down), `seconds` after the screen began.
pub(crate) fn stage(ui: &mut MenuCanvas, frame: &Frame, area: [f32; 4], feet: f32, seconds: f32) {
    let [x, y, width, height] = area;
    let s = frame.s;
    effects::lamp(ui, frame, [x, y, width, height], 6.0, width * 0.24, seconds);
    // The pool of light the feet stand in: soft rings, widest and faintest first.
    for (half, tall, alpha) in [(0.34, 34.0, 0.05), (0.26, 22.0, 0.07), (0.16, 12.0, 0.1)] {
        push(
            ui,
            DrawCommand::RoundedRect {
                rect: frame.rect(
                    x + width * (0.5 - half),
                    feet - tall * 0.5,
                    width * half * 2.0,
                    tall,
                ),
                radius: tall * 0.5 * s,
                color: color::alpha(color::gold(), alpha),
            },
        );
    }
}

/// A tile of dark glass over `rect` (frame pixels), lit from its top in `light`: a wash
/// of it down from the top edge, a bright line along it and, with the effects on, its
/// edge glowing round the top's middle.
pub(crate) fn lit_tile(ui: &mut MenuCanvas, frame: &Frame, rect: [f32; 4], light: Color) {
    let [x, y, width, height] = rect;
    let s = frame.s;
    let area = frame.rect(x, y, width, height);
    push(
        ui,
        DrawCommand::RoundedRect {
            rect: area,
            radius: RADIUS * s,
            color: color::alpha(color::glass(), 0.86),
        },
    );
    push(
        ui,
        DrawCommand::GradientRect {
            rect: area,
            radius: RADIUS * s,
            gradient: sjk_ui::Gradient {
                start: Color::new(light.r, light.g, light.b, 0.16),
                end: Color::new(light.r, light.g, light.b, 0.0),
                vertical: true,
            },
        },
    );
    push(
        ui,
        DrawCommand::Border {
            rect: area,
            radius: RADIUS * s,
            width: 1.2 * s,
            color: color::alpha(color::holo(), 0.3),
        },
    );
    push(
        ui,
        DrawCommand::RoundedRect {
            rect: frame.rect(x + width * 0.2, y + 1.0, width * 0.6, 1.5),
            radius: s,
            color: Color::new(light.r, light.g, light.b, 0.75),
        },
    );
    elements::glow_edge(
        ui,
        frame,
        rect,
        RADIUS,
        frame.point(x + width * 0.5, y - 30.0),
        0.55,
    );
}

/// The tiles' corners.
const RADIUS: f32 = 12.0;

/// The kyber the player wears on its tile at `rect` (frame pixels): "Kyber" over its
/// name in its tier's colour and its tier and number, its blade's loop beside the words
/// once it is in the atlas ([`crate::blade_stills`]); the stock blade drawn in its colour.
pub(crate) fn kyber(ui: &mut MenuCanvas, frame: &Frame, rect: [f32; 4], kyber: &Kyber) {
    let [x, y, width, height] = rect;
    let s = frame.s;
    let (light, name, detail) = match *kyber {
        Kyber::Skin {
            name, number, tier, ..
        } => (tier.colour(), name, Some((tier.label(), number))),
        Kyber::Stock { word } => (stock_colour(word), word, None),
    };
    lit_tile(ui, frame, rect, light);
    let blade = [x + 14.0, y + height - 52.0, width - 28.0, 44.0];
    match *kyber {
        Kyber::Skin { id, .. } => match crate::blade_stills::still(id, false) {
            Some(shown) => still(ui, frame, blade, shown),
            // Until its loop comes, a still blade in its tier's colour.
            None => crate::console::collection_panel::swatch::small_stock(
                ui.draw_list_mut(),
                frame,
                blade,
                light,
            ),
        },
        Kyber::Stock { .. } => {
            crate::console::collection_panel::swatch::small_stock(
                ui.draw_list_mut(),
                frame,
                blade,
                light,
            );
        }
    }
    text(
        ui,
        TextFamily::Display,
        format_args!("{}", Kind::Kyber.label().to_uppercase()),
        frame.rect(x + 16.0, y + 10.0, width - 32.0, 20.0),
        15.0 * s,
        color::gold(),
        FontWeight::Semibold,
        TextAlign::Start,
    );
    let name_rect = frame.rect(x + 16.0, y + 30.0, width - 32.0, 32.0);
    if detail.is_some() {
        text(
            ui,
            TextFamily::Display,
            format_args!("{name}"),
            name_rect,
            26.0 * s,
            light,
            FontWeight::Semibold,
            TextAlign::Start,
        );
    } else {
        text(
            ui,
            TextFamily::Display,
            format_args!("{} saber", super::loading::Capital(name)),
            name_rect,
            26.0 * s,
            color::text(),
            FontWeight::Semibold,
            TextAlign::Start,
        );
    }
    if let Some((tier, number)) = detail {
        text(
            ui,
            TextFamily::Body,
            format_args!("{tier} \u{b7} {number:03}"),
            frame.rect(x + 16.0, y + 30.0, width - 32.0, 32.0),
            16.0 * s,
            color::muted(),
            FontWeight::Regular,
            TextAlign::End,
        );
    }
}

/// A kyber's loop (`shown`) across `rect` (frame pixels), its two pictures sharing the
/// light as the Collection's strips do.
fn still(ui: &mut MenuCanvas, frame: &Frame, rect: [f32; 4], shown: crate::blade_stills::Shown) {
    let [x, y, width, height] = rect;
    let [across, high] = crate::blade_stills::UNITS;
    // The picture keeps its shape: as wide as the tile, as tall as that makes it.
    let tall = width * high / across;
    let mix = if shown.to == shown.from {
        0.0
    } else {
        shown.mix.clamp(0.0, 1.0)
    };
    for (texture, share) in [(shown.from, 1.0 - mix), (shown.to, mix)] {
        if share <= 0.004 {
            continue;
        }
        push(
            ui,
            DrawCommand::TexturedQuad {
                rect: frame.rect(x, y + (height - tall) * 0.5, width, tall),
                texture,
                color: Color::new(1.0, 1.0, 1.0, share),
            },
        );
    }
}

/// The stock blade's colour for its word ([`super::blade_name`]); the theme's gold for
/// a colour of the player's own.
fn stock_colour(word: &str) -> Color {
    match word {
        "red" => Color::new(1.0, 0.25, 0.2, 1.0),
        "orange" => Color::new(1.0, 0.55, 0.15, 1.0),
        "yellow" => Color::new(1.0, 0.92, 0.3, 1.0),
        "green" => Color::new(0.3, 1.0, 0.35, 1.0),
        "purple" => Color::new(0.75, 0.35, 1.0, 1.0),
        "blue" => Color::new(0.3, 0.55, 1.0, 1.0),
        _ => color::gold_bright(),
    }
}

/// One of the collection's tiles at `rect` (frame pixels): its kind small, its name in
/// up to two lines, its tier or rank in its colour, its picture when it has one.
pub(crate) fn tile(ui: &mut MenuCanvas, frame: &Frame, rect: [f32; 4], item: &Item) {
    let [x, y, width, height] = rect;
    let s = frame.s;
    lit_tile(ui, frame, rect, item.colour);
    let words_x = x + 14.0;
    if let Some(picture) = item.picture {
        let side = 40.0;
        push(
            ui,
            DrawCommand::TexturedQuad {
                rect: frame.rect(x + width - side - 12.0, y + 12.0, side, side),
                texture: picture,
                color: Color::new(1.0, 1.0, 1.0, 0.9),
            },
        );
    }
    let words_width = width - 28.0;
    text(
        ui,
        TextFamily::Display,
        format_args!("{}", item.kind.label().to_uppercase()),
        frame.rect(words_x, y + 10.0, words_width, 18.0),
        14.0 * s,
        color::gold(),
        FontWeight::Semibold,
        TextAlign::Start,
    );
    let mut line_y = y + 34.0;
    for part in wrap(&item.name, 18).take(2) {
        text(
            ui,
            TextFamily::Display,
            format_args!("{part}"),
            frame.rect(words_x, line_y, words_width, 24.0),
            20.0 * s,
            color::text(),
            FontWeight::Semibold,
            TextAlign::Start,
        );
        line_y += 23.0;
    }
    if !item.detail.is_empty() {
        text(
            ui,
            TextFamily::Body,
            format_args!("{}", item.detail),
            frame.rect(words_x, y + height - 28.0, words_width, 20.0),
            15.0 * s,
            item.colour,
            FontWeight::Regular,
            TextAlign::Start,
        );
    }
}

/// The tip at `rect` (frame pixels): "Tip" in gold, then its words in up to two lines,
/// fading in `seconds` after the screen began.
pub(crate) fn tip(ui: &mut MenuCanvas, frame: &Frame, rect: [f32; 4], tip: &Tip, seconds: f32) {
    let [x, y, width, _] = rect;
    let s = frame.s;
    let shown = entrance(seconds, 0.9, 0.8);
    if shown <= 0.0 {
        return;
    }
    ui.push_opacity(shown);
    let rise = (1.0 - shown) * 8.0;
    text(
        ui,
        TextFamily::Display,
        format_args!("TIP"),
        frame.rect(x, y + rise, 60.0, 24.0),
        17.0 * s,
        color::gold_bright(),
        FontWeight::Semibold,
        TextAlign::Start,
    );
    for (index, part) in wrap(tip.text, LINE_CHARS).take(2).enumerate() {
        text(
            ui,
            TextFamily::Body,
            format_args!("{part}"),
            frame.rect(x + 52.0, y + rise + index as f32 * 27.0, width - 52.0, 26.0),
            19.0 * s,
            color::alpha(color::text(), 0.9),
            FontWeight::Regular,
            TextAlign::Start,
        );
    }
    ui.pop_opacity();
}

/// Draw `draw` risen into place: `shown` of the way up from 22 frame pixels below and
/// faded in as far, for a tile coming in.
pub(crate) fn risen(
    ui: &mut MenuCanvas,
    frame: &Frame,
    shown: f32,
    draw: impl FnOnce(&mut MenuCanvas, &Frame),
) {
    if shown <= 0.0 {
        return;
    }
    let lowered = frame.shifted(0.0, (1.0 - shown) * 22.0);
    ui.push_opacity(shown);
    draw(ui, &lowered);
    ui.pop_opacity();
}

/// The model's picture over `area` (frame pixels), once the renderer has drawn one.
pub(crate) fn model(ui: &mut MenuCanvas, frame: &Frame, area: [f32; 4], shown: f32) {
    let [x, y, width, height] = area;
    push(
        ui,
        DrawCommand::TexturedQuad {
            rect: frame.rect(x, y, width, height),
            texture: crate::ui_renderer::PREVIEW_TEXTURE,
            color: Color::new(1.0, 1.0, 1.0, shown),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: Kind, name: &str) -> Item {
        Item {
            kind,
            name: name.to_owned(),
            detail: "",
            colour: Color::new(1.0, 1.0, 1.0, 1.0),
            picture: None,
        }
    }

    #[test]
    fn the_worn_tag_is_in_the_middle_and_the_others_differ_and_toys_come_last() {
        let held = Held {
            kyber: Kyber::default(),
            tag: Some(item(Kind::Tag, "Gonk")),
            items: vec![
                item(Kind::Toy, "Ragdoll"),
                item(Kind::Toy, "Drone"),
                item(Kind::Medal, "Tester"),
                item(Kind::Card, "Sol"),
                item(Kind::Finisher, "Disintegrate"),
            ],
        };
        for seed in 0..20 {
            let picked = pick(&held, seed);
            assert_eq!(picked.len(), TILES);
            assert_eq!(picked[1].name, "Gonk", "{seed}");
            assert!(picked.iter().all(|item| item.kind != Kind::Toy), "{seed}");
            let kinds: std::collections::HashSet<_> = picked.iter().map(|i| i.kind).collect();
            assert_eq!(kinds.len(), TILES, "{seed}");
        }
        // Too few kinds of their own: the toys; with nothing, the tag alone.
        let few = Held {
            kyber: Kyber::default(),
            tag: Some(item(Kind::Tag, "GG")),
            items: vec![item(Kind::Medal, "Tester"), item(Kind::Toy, "Drone")],
        };
        let picked = pick(&few, 3);
        assert_eq!(picked.len(), 3);
        assert_eq!(picked[1].name, "GG");
        assert_eq!(picked[2].kind, Kind::Toy);
        let alone = pick(&Held::default(), 3);
        assert_eq!(alone.len(), 1);
        assert_eq!((alone[0].kind, alone[0].name.as_str()), (Kind::Tag, "None"));
    }

    #[test]
    fn the_worn_tag_is_read_as_the_collection_reads_it() {
        let gonk = worn_tag("tag_gonk").unwrap();
        assert_eq!((gonk.kind, gonk.name.as_str()), (Kind::Tag, "Gonk"));
        assert_eq!(gonk.detail, Rarity::Uncommon.label());
        // Nothing chosen is the default tag; the blank and unknown ids are no tag.
        assert_eq!(worn_tag("  ").unwrap().name, "SJK");
        assert!(worn_tag(crate::tags::BLANK).is_none());
        assert!(worn_tag("tag_nope").is_none());
        assert_eq!(worn_tag("gif:abc123").unwrap().name, "GIF");
    }

    #[test]
    fn without_an_identity_the_worn_tag_and_toys_show_and_the_stock_blade() {
        let held = gather(false, None, "saber_sun", "tag_fox", "green");
        assert_eq!(held.kyber, Kyber::Stock { word: "green" });
        assert_eq!(held.tag.as_ref().map(|tag| tag.name.as_str()), Some("Fox"));
        assert!(held.items.iter().all(|item| item.kind != Kind::Tag));
        assert!(held.items.iter().any(|item| item.kind == Kind::Toy));
        assert!(held.items.iter().all(|item| item.kind != Kind::Medal));
    }
}
