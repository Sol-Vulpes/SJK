//! Socket errors that lose one datagram rather than the connection.
//!
//! The engine never drops a game connection over one failed `sendto` or `recvfrom`:
//! `NET_SendPacket` prints the error and the packet is lost, `NET_GetPacket` ignores
//! `EAGAIN` and `ECONNRESET` and prints the rest (`codemp/qcommon/net_ip.cpp:250-273`,
//! `330-354`). The netchan already lives with lost packets, and a server that is really
//! gone ends the connection by its timeout. SJK returned the error instead, which the
//! session took as fatal: a player was sent back to the menu with "(os error 10055)",
//! Windows' `WSAENOBUFS` (no buffer space, hub report #344).
//!
//! What is transient here: no buffer space (`WSAENOBUFS`, `ENOBUFS`), a full queue
//! (`WouldBlock`), the "port unreachable" Windows hands a UDP socket as a reset
//! (`WSAECONNRESET`, `ConnectionRefused` elsewhere), an interrupted call, and the
//! network itself briefly gone (a Wi-Fi or VPN drop: `NetworkUnreachable`,
//! `HostUnreachable`, `NetworkDown`). Anything else, a closed or invalid socket or a
//! datagram too large, stays an error.

use std::io;

/// No buffer space: `WSAENOBUFS` on Windows, `ENOBUFS` on Linux, and on macOS and the
/// BSDs.
pub(crate) const NO_BUFFER_SPACE: i32 = if cfg!(windows) {
    10055
} else if cfg!(target_os = "linux") {
    105
} else {
    55
};

/// Whether `error` from a game socket's send or receive loses that one datagram only.
pub(crate) fn lost_datagram(error: &io::Error) -> bool {
    use io::ErrorKind::*;
    matches!(
        error.kind(),
        WouldBlock
            | TimedOut
            | Interrupted
            | ConnectionReset
            | ConnectionRefused
            | NetworkUnreachable
            | HostUnreachable
            | NetworkDown
    ) || error.raw_os_error() == Some(NO_BUFFER_SPACE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_buffer_or_a_reset_loses_one_datagram_and_a_bad_socket_does_not() {
        assert!(lost_datagram(&io::Error::from_raw_os_error(
            NO_BUFFER_SPACE
        )));
        for kind in [
            io::ErrorKind::WouldBlock,
            io::ErrorKind::ConnectionReset,
            io::ErrorKind::ConnectionRefused,
            io::ErrorKind::NetworkUnreachable,
        ] {
            assert!(lost_datagram(&io::Error::from(kind)), "{kind:?}");
        }
        for kind in [
            io::ErrorKind::InvalidInput,
            io::ErrorKind::PermissionDenied,
            io::ErrorKind::NotConnected,
            io::ErrorKind::Other,
        ] {
            assert!(!lost_datagram(&io::Error::from(kind)), "{kind:?}");
        }
    }
}
