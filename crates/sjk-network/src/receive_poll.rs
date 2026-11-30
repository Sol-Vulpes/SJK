//! Immediate receive, separate from blocking handshake/download deadlines.
use std::io;
use std::net::{SocketAddr, UdpSocket};

/// Poll an exclusively owned blocking socket, restoring its mode before returning.
/// `codemp/qcommon/net_ip.cpp:250-273,442-448`: non-blocking receive returns on EAGAIN.
/// Unlike stock's shared event socket, this connection also serves blocking bootstrap calls;
/// scope non-blocking mode to the receive so sends and deliberate waits retain their contract.
pub(crate) fn poll(
    socket: &UdpSocket,
    packet: &mut [u8],
) -> io::Result<Option<(usize, SocketAddr)>> {
    socket.set_nonblocking(true)?;
    let received = once(|| socket.recv_from(packet));
    // Restore even on WouldBlock or another receive error; no cloned fd, allocation or lock.
    socket.set_nonblocking(false)?;
    received
}

/// Reads after a lost datagram (a reset, no buffer space) before the poll gives up for
/// this frame: each failed read consumes the error, so the next one reads on.
const LOST_RETRIES: usize = 8;

/// The first datagram `receive` gives, `None` when nothing is queued. An error that
/// loses one datagram only ([`crate::transient`]; `NET_GetPacket` drops `ECONNRESET`
/// and goes on) is read past, never handed up as fatal.
fn once<T>(mut receive: impl FnMut() -> io::Result<T>) -> io::Result<Option<T>> {
    for _ in 0..LOST_RETRIES {
        match receive() {
            Ok(value) => return Ok(Some(value)),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(None),
            Err(error) if crate::transient::lost_datagram(&error) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reset_is_read_past_and_a_real_error_is_not() {
        let mut errors = vec![
            Ok(7),
            Err(io::Error::from(io::ErrorKind::ConnectionReset)),
            Err(io::Error::from_raw_os_error(
                crate::transient::NO_BUFFER_SPACE,
            )),
        ];
        assert_eq!(once(|| errors.pop().unwrap()).unwrap(), Some(7));
        assert_eq!(
            once(|| Err::<u8, _>(io::Error::from(io::ErrorKind::WouldBlock))).unwrap(),
            None
        );
        assert_eq!(
            once(|| Err::<u8, _>(io::Error::from(io::ErrorKind::ConnectionReset))).unwrap(),
            None,
            "resets only: nothing this frame"
        );
        assert!(once(|| Err::<u8, _>(io::Error::from(io::ErrorKind::InvalidInput))).is_err());
    }
}
