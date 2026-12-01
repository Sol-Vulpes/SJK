//! Completion/help metadata for locally dispatched selection commands.

/// Register metadata; execution is intercepted by GameplayInput before shell fallback.
pub(super) fn register(shell: &mut sjk_shell::Shell) -> Result<(), sjk_shell::CommandError> {
    for (name, help) in [
        (
            "forcenext",
            "Select next usable Force power (Use held: inventory)",
        ),
        (
            "forceprev",
            "Select previous usable Force power (Use held: inventory)",
        ),
        (
            "forceselect",
            "Select Force wheel entry N (forcePowers_t number; 18-20 JoF's)",
        ),
        (
            "weapmelee",
            "Select the melee weapon (fists), never the saber; does nothing if already selected",
        ),
        ("invnext", "Select next inventory item"),
        ("invprev", "Select previous inventory item"),
        (
            "toy_illuminate",
            "Toy: turn the Illuminate holocron's light on or off",
        ),
        (
            crate::ragdoll::COMMAND,
            "Toy: go limp as a ragdoll, or get up (other SJK players see the same fall)",
        ),
        (
            crate::boombox::COMMAND,
            "Toy: Boombox on or off (a stereo on your shoulder playing your boombox tracks to the SJK players close by; verified players)",
        ),
        (
            crate::boombox::PLACE_COMMAND,
            "Stand your boombox on the floor in front of you (putting it on first), its music playing from there; again picks it back up",
        ),
        (
            crate::drone::COMMAND,
            "Toy: Drone on or off (on, players may peek at you; freecam and peek fly a drone others see)",
        ),
        (
            crate::monitor::COMMAND,
            "Toy: Force Throw on or off (on, you hurl junk with monitor_throw and thrown junk knocks you flying)",
        ),
        (
            crate::tags::COMMAND,
            "Toy: stick your tag (cg_tag) where you look, on a wall or the floor; toy_tag clear takes it off (other SJK players on the map see it)",
        ),
        (
            crate::monitor::THROW_COMMAND,
            "Force-throw junk the way you look (the Force Throw toy on); it sends players who have it on flying",
        ),
        (
            crate::box_hunt::COMMAND,
            "Toy: Box hunt on or off (on, you may become the mark (one every 10 minutes), and killing the mark wins you a free mystery box roll; only players with it on take part)",
        ),
        (
            crate::quests::COMMAND,
            "Toy: Quests on or off (on, you may be given a quest, such as hugging or kissing two other players within a minute, for credits, or be named in one; only players with it on take part)",
        ),
    ] {
        shell.commands.register(name, help, |_| {
            Err(sjk_shell::CommandError::Handler(
                "Viewer input dispatcher required".into(),
            ))
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The toy is listed, with its help; the old name runs it (the input dispatcher
    /// takes it, `input.rs`) but is registered nowhere, so completion and `cmdlist`
    /// never show it.
    #[test]
    fn the_toy_is_listed_and_its_old_name_is_not() {
        let mut shell = sjk_shell::Shell::new(
            sjk_shell::CvarRegistry::default(),
            sjk_shell::BindTable::default(),
        );
        register(&mut shell).unwrap();
        assert!(shell.commands.contains("toy_illuminate"));
        assert!(!shell.commands.contains("force_illuminate"));
        // Force Throw's switch likewise (`toy_force`, `toy_monitor` before 01/12/2026).
        assert!(shell.commands.contains("toy_force"));
        assert!(!shell.commands.contains("toy_monitor"));
        let help = shell
            .commands
            .iter()
            .find(|(name, _)| *name == "toy_illuminate")
            .map(|(_, help)| help)
            .unwrap();
        assert!(!help.contains("cg_illuminate") && !help.contains("Force wheel"));
        let forceselect = shell
            .commands
            .iter()
            .find(|(name, _)| *name == "forceselect")
            .map(|(_, help)| help)
            .unwrap();
        assert!(!forceselect.contains("Illuminate"));
    }
}
