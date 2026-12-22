//! `plugindisable` (JoF EternalJK's `pluginDisable`, `cg_consolecmds.c`): the JA+ and
//! jaPRO plugin options of `cp_pluginDisable` as a numbered list in the console, each
//! named after its feature with its state ("3 Black sabers: On"), and `plugindisable
//! <number>` switching one on or off, so nobody has to add up bit values. Typing
//! `cp_pluginDisable` alone shows the list too, under the setting's value.
//!
//! The options, their numbers (EternalJK's order), which way each bit works and which
//! SJK offers are the mods' tables ([`sjk_mod_japlus::plugin`],
//! [`sjk_mod_japro::plugin`], the same as Settings' Mods page); an option SJK does not
//! offer yet is listed apart, and asking for it says why. On a JA+ or jaPRO server the
//! command lists that family's options; anywhere else both, each switched by naming it
//! (`plugindisable japlus 3`). The change is saved to `cp_pluginDisable`, a userinfo
//! cvar, so a server the player is on gets it at once.

use sjk_mod::ServerKind;
use sjk_mod::plugin_options::{CVAR, PluginOptions, parse_bits};

/// The command's name.
pub(crate) const COMMAND: &str = "plugindisable";
/// Help text for completion and `cmdlist`.
pub(crate) const HELP: &str = "List the plugin options (cp_pluginDisable) with their numbers \
     and On/Off; plugindisable <number> switches one";

/// Each family this build carries: its word in the command, its server kind and options.
const FAMILIES: &[(&str, ServerKind, PluginOptions)] = &[
    #[cfg(feature = "mod-japlus")]
    (
        "japlus",
        ServerKind::JaPlus,
        sjk_mod_japlus::plugin::OPTIONS,
    ),
    #[cfg(feature = "mod-japro")]
    ("japro", ServerKind::JaPro, sjk_mod_japro::plugin::OPTIONS),
];

/// Whether `typed` is the setting's name alone (`cp_pluginDisable`, `/cp_plugindisable`),
/// which then shows the list as well.
pub(crate) fn names_the_setting(typed: &str) -> bool {
    typed
        .trim()
        .trim_start_matches(['/', '\\'])
        .eq_ignore_ascii_case(CVAR)
}

/// `options` as the command shows them: switched by `command`.
fn as_command(options: PluginOptions, command: &'static str) -> PluginOptions {
    PluginOptions { command, ..options }
}

/// The command's commands for each family off a plugin server.
fn family_command(word: &str) -> &'static str {
    match word {
        "japlus" => "plugindisable japlus",
        _ => "plugindisable japro",
    }
}

/// The command: on a server of `kind`, with `cp_pluginDisable` `bits` (its text), the
/// lines to print and the new bits when one option was switched.
pub(crate) fn run(
    kind: Option<ServerKind>,
    bits: &str,
    args: &[String],
) -> Result<(Vec<String>, Option<u32>), String> {
    let bits = parse_bits(bits).ok_or_else(|| {
        format!("{CVAR} is {bits}, not a bit mask: set it to 0 or more first ({CVAR} 1536)")
    })?;
    if FAMILIES.is_empty() {
        return Err(format!("{COMMAND}: this build has no plugin options"));
    }
    let on_server = FAMILIES.iter().find(|(_, family, _)| Some(*family) == kind);
    // A family named first (`plugindisable japro 3`), else the server's.
    let (named, rest) = match args.split_first() {
        Some((word, rest)) => match FAMILIES
            .iter()
            .find(|(id, _, _)| id.eq_ignore_ascii_case(word))
        {
            Some(family) => (Some(family), rest),
            None => (None, args),
        },
        None => (None, args),
    };
    let chosen = named.or(on_server);
    match (rest, chosen) {
        ([], Some((id, _, options))) => {
            let command = if named.is_some() || on_server.is_none() {
                family_command(id)
            } else {
                COMMAND
            };
            Ok((as_command(*options, command).listing(bits), None))
        }
        ([], None) => {
            let mut lines = vec![
                "^3Not on a JA+ or jaPRO server:^7 each list applies on its own servers."
                    .to_owned(),
            ];
            for (id, _, options) in FAMILIES {
                lines.extend(as_command(*options, family_command(id)).listing(bits));
            }
            Ok((lines, None))
        }
        ([number], Some((id, _, options))) => {
            let command = if named.is_some() || on_server.is_none() {
                family_command(id)
            } else {
                COMMAND
            };
            let (bits, line) = as_command(*options, command).switch(bits, number)?;
            Ok((vec![line], Some(bits)))
        }
        ([number], None) => Err(format!(
            "Not on a JA+ or jaPRO server: name the list, as {}",
            FAMILIES
                .iter()
                .map(|(id, _, _)| format!("{} {number}", family_command(id)))
                .collect::<Vec<_>>()
                .join(" or ")
        )),
        _ => Err(format!("usage: {COMMAND} [japlus|japro] [number]")),
    }
}

impl crate::GpuState {
    /// `plugindisable [japlus|japro] [number]`.
    pub(crate) fn plugin_disable_command(
        &mut self,
        args: &[String],
    ) -> Result<Vec<String>, String> {
        let kind = self
            .live_session
            .as_ref()
            .map(|session| crate::mods::server_kind(session.compat_profile()));
        let console = self.console.as_mut().ok_or("Console unavailable")?;
        let text = console
            .integer_cvar(CVAR)
            .map(|value| value.to_string())
            .unwrap_or_else(|| sjk_client::PLUGIN_DISABLE_DEFAULT.to_string());
        let (lines, bits) = run(kind, &text, args)?;
        if let Some(bits) = bits {
            console.set_cvar(CVAR, &bits.to_string());
        }
        Ok(lines)
    }
}

#[cfg(all(test, feature = "mod-japlus", feature = "mod-japro"))]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    /// On a JA+ server: that list, numbered, and `plugindisable 3` switches black sabers.
    #[test]
    fn on_a_server_the_number_switches_its_option() {
        let (lines, bits) = run(Some(ServerKind::JaPlus), "1536", &[]).unwrap();
        assert!(bits.is_none());
        assert!(lines[0].starts_with("^5JA+ plugin options"), "{lines:?}");
        assert!(lines[0].contains("plugindisable <number>"), "{lines:?}");
        assert!(lines.iter().any(|line| line.contains("Black sabers: ^2On")));
        let (lines, bits) = run(Some(ServerKind::JaPlus), "1536", &args(&["3"])).unwrap();
        assert_eq!(bits, Some(1536 | (1 << 3)));
        assert_eq!(lines, ["^5Black sabers^7: ^1Off"]);
        // Again: back on.
        let (lines, bits) = run(Some(ServerKind::JaPlus), "1544", &args(&["3"])).unwrap();
        assert_eq!(bits, Some(1536));
        assert_eq!(lines, ["^5Black sabers^7: ^2On"]);
    }

    /// An option SJK does not offer yet says why, and nothing changes.
    #[test]
    fn a_hidden_option_says_why() {
        let error = run(Some(ServerKind::JaPlus), "1536", &args(&["0"])).unwrap_err();
        assert!(
            error.starts_with("New drain effect is not in SJK yet"),
            "{error}"
        );
    }

    /// Off a plugin server: both lists, each switched by naming it.
    #[test]
    fn off_a_server_both_lists_are_named() {
        let (lines, _) = run(None, "1536", &[]).unwrap();
        assert!(lines[0].contains("Not on a JA+ or jaPRO server"));
        assert!(
            lines
                .iter()
                .any(|line| line.contains("plugindisable japlus <number>"))
        );
        assert!(
            lines
                .iter()
                .any(|line| line.contains("plugindisable japro <number>"))
        );
        let error = run(Some(ServerKind::BaseJka), "1536", &args(&["3"])).unwrap_err();
        assert!(error.contains("plugindisable japlus 3"), "{error}");
        let (_, bits) = run(None, "1536", &args(&["JAPRO", "9"])).unwrap();
        assert_eq!(bits, Some(1536 | (1 << 27)));
    }

    #[test]
    fn the_setting_alone_shows_the_list_and_bad_masks_are_told() {
        assert!(names_the_setting("cp_plugindisable"));
        assert!(names_the_setting(" /CP_pluginDisable "));
        assert!(!names_the_setting("cp_pluginDisable 1536"));
        assert!(run(None, "-1", &[]).unwrap_err().contains("not a bit mask"));
        assert!(
            run(Some(ServerKind::JaPlus), "1536", &args(&["1", "2"]))
                .unwrap_err()
                .starts_with("usage")
        );
    }
}
