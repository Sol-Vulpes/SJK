//! Console devmap launches use the ordinary owned server and join lifecycle.
use super::*;

/// The game type the next `devmap` starts in, by its stock number, as in the reference,
/// where the console and the local server share the variable. Kept for the session only.
pub(crate) const GAMETYPE_CVAR: &str = "g_gametype";

/// `sjk-server --gametype`'s name for each `gametype_t` number (`bg_public.h`). 5 is
/// `GT_SINGLE_PLAYER`, which the server does not run.
const GAMETYPES: [(i64, &str); 9] = [
    (0, "ffa"),
    (1, "holocron"),
    (2, "jm"),
    (3, "duel"),
    (4, "powerduel"),
    (6, "team"),
    (7, "siege"),
    (8, "ctf"),
    (9, "cty"),
];

/// The server's name for game type `number`, or what to tell the player.
fn gametype(number: i64) -> Result<&'static str, String> {
    GAMETYPES
        .iter()
        .find(|(known, _)| *known == number)
        .map(|(_, name)| *name)
        .ok_or_else(|| {
            let known: Vec<String> = GAMETYPES
                .iter()
                .map(|(number, name)| format!("{number} {name}"))
                .collect();
            format!(
                "{GAMETYPE_CVAR} {number} is not a game type ({})",
                known.join(", ")
            )
        })
}

/// A private, empty map with no match limits for development testing.
fn settings(map: String, gametype: &'static str) -> HostSettings {
    HostSettings {
        map,
        gametype,
        hostname: "SJK development".into(),
        bots: Vec::new(),
        bot_skill: 3,
        fraglimit: 0,
        timelimit: 0,
        capturelimit: 0,
        allow_lan: false,
        cheats: true,
        // devmap is a development map of the base game, whatever Create game chose.
        server_mod: local_server::BASE_SERVER_MOD,
    }
}

impl crate::GpuState {
    /// Validate the local request before replacing a session; never forward it
    /// to the connected remote server or change that server's cheat policy.
    pub(crate) fn start_development_map(&mut self, map: String) {
        let path = format!("maps/{map}.bsp");
        let gametype = gametype(
            self.console
                .as_ref()
                .and_then(|console| console.integer_cvar(GAMETYPE_CVAR))
                .unwrap_or(0),
        );
        let error = if self.client_menu.is_none() {
            Some("The client menu is unavailable".to_owned())
        } else if !self
            .vfs
            .as_ref()
            .is_some_and(|vfs| vfs.contains(&path).unwrap_or(false))
        {
            Some(format!("Can't find installed map {path}"))
        } else if !local_server::locate_server_binary().is_some_and(|path| path.is_file()) {
            Some(
                "sjk-server was not found; install it beside the client or set JKA_DEDICATED"
                    .to_owned(),
            )
        } else {
            gametype.as_ref().err().cloned()
        };
        if let Some(error) = error {
            if let Some(console) = &mut self.console {
                console.push_log(format!("^1devmap: {error}"));
            }
            return;
        }
        self.start_local_game(settings(map, gametype.unwrap_or("ffa")));
        if let Some(console) = &mut self.console {
            console.push_log(format!(
                "^3Tip: ^7{} lists NPCs, vehicles and cheats to run with a click",
                crate::console::spawn_panel::COMMAND
            ));
            let mut keys = String::new();
            console.write_keys_for_command(crate::devmap_bar::HOLD_COMMAND, &mut keys);
            let line = if keys == "unbound" {
                format!(
                    "^3Tip: ^7bind a key to {} (bind MOUSE4 {}) and hold it for the devmap bar of cheat buttons",
                    crate::devmap_bar::HOLD_COMMAND,
                    crate::devmap_bar::HOLD_COMMAND
                )
            } else {
                format!(
                    "^3Tip: ^7hold {keys} for the devmap bar of cheat buttons; {} 1 keeps it on screen",
                    crate::devmap_bar::CVAR
                )
            };
            console.push_log(line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `--gametype` a `devmap` under `g_gametype number` starts the server with.
    fn started_with(number: i64) -> String {
        let arguments = settings("mp/ctf1".into(), gametype(number).unwrap())
            .arguments(std::path::Path::new("GameData"), 0);
        let at = arguments
            .iter()
            .position(|word| word == "--gametype")
            .unwrap();
        arguments[at + 1].to_string_lossy().into_owned()
    }

    #[test]
    fn devmap_takes_the_stock_gametype_numbers() {
        let names = [0, 1, 2, 3, 4, 6, 7, 8, 9].map(started_with);
        assert_eq!(
            names,
            [
                "ffa",
                "holocron",
                "jm",
                "duel",
                "powerduel",
                "team",
                "siege",
                "ctf",
                "cty"
            ]
        );
    }

    #[test]
    fn a_number_the_server_does_not_run_is_refused() {
        for number in [-1, 5, 10] {
            let error = gametype(number).unwrap_err();
            assert!(error.contains(&format!("g_gametype {number} ")), "{error}");
            assert!(error.contains("8 ctf"), "{error}");
        }
    }

    #[test]
    fn g_gametype_starts_at_ffa_and_is_not_saved() {
        let directory = tempfile::tempdir().unwrap();
        let config = directory.path().join("config.cfg");
        let mut console = crate::console::ViewerConsole::new(config.clone()).unwrap();
        assert_eq!(console.integer_cvar(GAMETYPE_CVAR), Some(0));
        console.set_cvar(GAMETYPE_CVAR, "8");
        assert_eq!(console.integer_cvar(GAMETYPE_CVAR), Some(8));
        drop(console);
        let next = crate::console::ViewerConsole::new(config).unwrap();
        assert_eq!(next.integer_cvar(GAMETYPE_CVAR), Some(0));
    }
}
