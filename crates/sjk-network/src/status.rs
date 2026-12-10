//! The connectionless `getstatus` query: the server's full cvar set plus one
//! `score ping "name"` line per connected client.

use crate::{NetworkError, OOB_PREFIX, connectionless_packet};
use sjk_protocol::InfoString;
use std::net::SocketAddr;
use std::time::Duration;

/// One connected client as reported by `statusResponse`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StatusPlayer {
    pub score: i32,
    pub ping: i32,
    /// Name as sent, colour codes included.
    pub name: String,
}

/// A parsed `statusResponse`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ServerStatus {
    /// Every server cvar the server publishes (`sv_hostname`, `version`,
    /// `gamename`, limits, mod flags, …).
    pub info: InfoString,
    pub players: Vec<StatusPlayer>,
}

/// Ask `server` for its status and wait at most `timeout` for the reply.
pub fn query_server_status(
    server: SocketAddr,
    timeout: Duration,
) -> Result<ServerStatus, NetworkError> {
    let packet =
        crate::query::first_response(server, &connectionless_packet("getstatus sjk")?, timeout)?;
    parse_status_response(&packet)
}

/// Ask every server in `servers` for its status at once, as
/// [`crate::query_server_infos`] asks for their info, and hand each answer to `found`
/// as it arrives; servers that never answer are simply absent. The server browser's
/// player search reads who plays where from these answers, as retail's Find Player
/// asked every listed server for its status.
pub fn query_server_statuses(
    servers: &[SocketAddr],
    timeout: Duration,
    mut found: impl FnMut(SocketAddr, ServerStatus),
) -> Result<(), NetworkError> {
    crate::query_servers(
        servers,
        "getstatus sjk",
        timeout,
        parse_status_response,
        |server, status, _| found(server, status),
    )
}

/// Parse a raw `statusResponse` packet (OOB prefix included).
pub fn parse_status_response(packet: &[u8]) -> Result<ServerStatus, NetworkError> {
    let payload = packet
        .strip_prefix(&OOB_PREFIX)
        .ok_or(NetworkError::MissingConnectionlessPrefix)?;
    let body = payload
        .strip_prefix(b"statusResponse\n")
        .or_else(|| payload.strip_prefix(b"statusResponse\r\n"))
        .ok_or(NetworkError::UnexpectedResponse)?;
    let body = body.split(|byte| *byte == 0).next().unwrap_or_default();
    // Player names are raw bytes in the server's charset (Windows-1252: `§`, `»`): read
    // them as the game does, byte by byte, not as `?`.
    let text = sjk_protocol::decode_legacy_text(body);
    let mut lines = text.lines();
    let info = InfoString::parse(lines.next().unwrap_or_default())?;
    let players = lines.filter_map(parse_status_player).collect();
    Ok(ServerStatus { info, players })
}

fn parse_status_player(line: &str) -> Option<StatusPlayer> {
    let mut fields = line.trim_end_matches('\r').splitn(3, ' ');
    Some(StatusPlayer {
        score: fields.next()?.parse().ok()?,
        ping: fields.next()?.parse().ok()?,
        name: fields.next()?.trim_matches('"').to_owned(),
    })
}

#[cfg(test)]
mod charset_tests {
    use super::parse_status_response;

    /// A player name in Windows-1252 reads as its characters, not as `?` (Creyon's
    /// report, 11/10/2026: `jof§entinel·rollem2` showed as `?jof?entinel?rollem2`).
    #[test]
    fn windows_1252_names_read_as_their_characters() {
        let mut packet =
            b"\xff\xff\xff\xffstatusResponse\n\\sv_hostname\\\xbbJoF\xab Temple\n0 20 \"".to_vec();
        packet.extend_from_slice(b"\xb7jof\xa7entinel\xb7rollem2\"\n");
        let status = parse_status_response(&packet).expect("a status");
        assert_eq!(
            status.players[0].name,
            "\u{b7}jof\u{a7}entinel\u{b7}rollem2"
        );
        assert_eq!(
            status.info.get("sv_hostname"),
            Some("\u{bb}JoF\u{ab} Temple")
        );
    }
}

#[cfg(test)]
mod many_tests {
    use super::query_server_statuses;
    use std::net::UdpSocket;
    use std::time::Duration;

    /// Every server asked answers with its players; one asked with `getstatus`.
    #[test]
    fn several_servers_say_who_plays_there() {
        let servers: Vec<UdpSocket> = (0..3)
            .map(|_| UdpSocket::bind("127.0.0.1:0").expect("a local server"))
            .collect();
        let addresses: Vec<_> = servers
            .iter()
            .map(|server| server.local_addr().unwrap())
            .collect();
        let answering = std::thread::spawn(move || {
            let mut packet = [0_u8; 1_400];
            for (index, server) in servers.iter().enumerate() {
                server
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let (length, client) = server.recv_from(&mut packet).expect("a getstatus");
                assert!(packet[..length].starts_with(b"\xff\xff\xff\xffgetstatus"));
                let mut answer = vec![0xff; 4];
                answer.extend(
                    format!("statusResponse\n\\sv_hostname\\s{index}\n3 40 \"^1Kyle{index}\"\n")
                        .bytes(),
                );
                server.send_to(&answer, client).unwrap();
            }
        });
        let mut names = Vec::new();
        query_server_statuses(&addresses, Duration::from_millis(500), |_, status| {
            names.push(status.players[0].name.clone());
        })
        .expect("the query");
        answering.join().unwrap();
        names.sort();
        assert_eq!(names, ["^1Kyle0", "^1Kyle1", "^1Kyle2"]);
    }
}
