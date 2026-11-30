//! Packets the socket could not send, told in the session log at most every
//! [`EVERY`].
//!
//! The connection loses such a packet as `NET_SendPacket` does instead of ending the
//! session (`sjk_network`'s transient errors, hub report #344). A send that fails once
//! is harmless, but one that keeps failing (a PC out of network buffers, a VPN down)
//! explains a player's lag or timeout, so it reaches the logs a player sends.

use std::time::{Duration, Instant};

/// The least time between two lines.
pub(crate) const EVERY: Duration = Duration::from_secs(10);

/// What the log has been told so far.
#[derive(Debug, Default)]
pub(crate) struct LostSends {
    told: u64,
    at: Option<Instant>,
}

impl LostSends {
    /// The line to log for the connection's `traffic` at `now`, when packets were lost
    /// since the last line and it is at least [`EVERY`] old.
    pub(crate) fn line(
        &mut self,
        traffic: &sjk_network::ConnectionTraffic,
        now: Instant,
    ) -> Option<String> {
        let lost = traffic.send_failed.checked_sub(self.told)?;
        if lost == 0 || self.at.is_some_and(|at| now.duration_since(at) < EVERY) {
            return None;
        }
        self.told = traffic.send_failed;
        self.at = Some(now);
        let (kind, code) = traffic.last_send_error?;
        let code = code.map_or_else(String::new, |code| format!(" (os error {code})"));
        Some(format!(
            "network: {lost} packet(s) could not be sent and were lost ({kind}{code}); \
             {} lost since connecting, the connection goes on",
            traffic.send_failed
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn traffic(failed: u64) -> sjk_network::ConnectionTraffic {
        sjk_network::ConnectionTraffic {
            send_failed: failed,
            last_send_error: (failed > 0).then_some((std::io::ErrorKind::Other, Some(10055))),
            ..Default::default()
        }
    }

    #[test]
    fn lost_packets_are_told_once_every_ten_seconds() {
        let mut lost = LostSends::default();
        let start = Instant::now();
        assert_eq!(lost.line(&traffic(0), start), None);
        let first = lost.line(&traffic(1), start).expect("the first loss");
        assert!(
            first.contains("1 packet(s)") && first.contains("10055"),
            "{first}"
        );
        assert_eq!(lost.line(&traffic(40), start + EVERY / 2), None, "too soon");
        let later = lost
            .line(&traffic(40), start + EVERY)
            .expect("ten seconds on");
        assert!(later.contains("39 packet(s)"), "{later}");
        assert_eq!(lost.line(&traffic(40), start + EVERY * 3), None, "none new");
    }
}
