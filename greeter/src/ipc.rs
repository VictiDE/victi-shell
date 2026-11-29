//! The greetd IPC protocol (greetd-ipc(7)), the greeter's end.
//!
//! Each message is a 32-bit length in native byte order followed by that
//! many bytes of JSON. The greeter sends requests (`create_session`,
//! `post_auth_message_response`, `start_session`, `cancel_session`) and
//! reads one response for each (`success`, `error`, `auth_message`). The
//! names and fields are greetd's own (`greetd_ipc` 0.10.3, read from its
//! source): `auth_message_type` / `auth_message`, `error_type` /
//! `description`.
//!
//! Requests without a secret go through serde. The one that carries an
//! answer is written by hand, straight from the caller's buffer to the
//! socket in small pieces through a stack buffer that is wiped after each
//! piece, so no `String` or `Vec` ever holds the password.

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};

use crate::secret::wipe;

/// The largest response read: greetd's are a few hundred bytes; more is a
/// broken peer, not a message.
pub const MAX_RESPONSE: usize = 64 * 1024;

// greetd's names for its requests.
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Plain<'a> {
    CreateSession { username: &'a str },
    StartSession { cmd: &'a [String], env: &'a [String] },
    CancelSession,
}

/// What kind of message PAM sent through greetd.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthKind {
    /// A question whose answer is shown while it is typed.
    Visible,
    /// A question whose answer is hidden (a password).
    Secret,
    /// Something to read, no answer.
    Info,
    /// An error to read, no answer.
    Error,
}

/// What kind of failure greetd reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// Authentication failed (a wrong password, mostly). Not fatal.
    AuthError,
    /// Anything else; the description says what.
    Error,
}

/// One response from greetd.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    Success,
    Error {
        error_type: ErrorKind,
        description: String,
    },
    AuthMessage {
        auth_message_type: AuthKind,
        auth_message: String,
    },
}

fn frame(out: &mut impl Write, payload: &[u8]) -> io::Result<()> {
    let len = u32::try_from(payload.len()).map_err(|_| io::Error::other("message too long"))?;
    out.write_all(&len.to_ne_bytes())?;
    out.write_all(payload)?;
    out.flush()
}

fn plain(out: &mut impl Write, request: &Plain) -> io::Result<()> {
    let payload = serde_json::to_vec(request).map_err(io::Error::other)?;
    frame(out, &payload)
}

/// `create_session`: starts a login for `username`.
pub fn create_session(out: &mut impl Write, username: &str) -> io::Result<()> {
    plain(out, &Plain::CreateSession { username })
}

/// `start_session`: the session to run once the greeter has exited.
pub fn start_session(out: &mut impl Write, cmd: &[String], env: &[String]) -> io::Result<()> {
    plain(out, &Plain::StartSession { cmd, env })
}

/// `cancel_session`: ends the login being set up.
pub fn cancel_session(out: &mut impl Write) -> io::Result<()> {
    plain(out, &Plain::CancelSession)
}

const ANSWER_HEAD: &[u8] = br#"{"type":"post_auth_message_response","response":"#;
const ANSWER_NONE: &[u8] = br#"{"type":"post_auth_message_response","response":null}"#;

/// How a byte of a JSON string is written: itself, or an escape.
fn escaped(b: u8, out: &mut [u8; 6]) -> usize {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    match b {
        b'"' | b'\\' => {
            out[0] = b'\\';
            out[1] = b;
            2
        }
        0x00..=0x1f => {
            out[..4].copy_from_slice(b"\\u00");
            out[4] = HEX[usize::from(b >> 4)];
            out[5] = HEX[usize::from(b & 0xf)];
            6
        }
        _ => {
            out[0] = b;
            1
        }
    }
}

/// `post_auth_message_response`: the answer to the last question, or none
/// (for an info or error message). `answer` must be UTF-8 (what the keyboard
/// typed); it is escaped as a JSON string on the way out and copied only
/// into a wiped stack buffer.
pub fn answer(out: &mut impl Write, answer: Option<&[u8]>) -> io::Result<()> {
    let Some(answer) = answer else {
        return frame(out, ANSWER_NONE);
    };
    if std::str::from_utf8(answer).is_err() {
        return Err(io::Error::other("the answer is not UTF-8"));
    }
    let mut piece = [0u8; 6];
    let body: usize = answer.iter().map(|b| escaped(*b, &mut piece)).sum();
    wipe(&mut piece);
    let len = ANSWER_HEAD.len() + 1 + body + 2;
    let len = u32::try_from(len).map_err(|_| io::Error::other("answer too long"))?;
    out.write_all(&len.to_ne_bytes())?;
    out.write_all(ANSWER_HEAD)?;
    out.write_all(b"\"")?;
    let mut buf = [0u8; 96];
    let mut used = 0;
    let mut result = Ok(());
    for b in answer {
        let n = escaped(*b, &mut piece);
        if used + n > buf.len() {
            result = out.write_all(&buf[..used]);
            wipe(&mut buf);
            used = 0;
            if result.is_err() {
                break;
            }
        }
        buf[used..used + n].copy_from_slice(&piece[..n]);
        used += n;
    }
    if result.is_ok() && used > 0 {
        result = out.write_all(&buf[..used]);
    }
    wipe(&mut buf);
    wipe(&mut piece);
    result?;
    out.write_all(b"\"}")?;
    out.flush()
}

/// Reads one response.
pub fn read_response(input: &mut impl Read) -> io::Result<Response> {
    let mut len = [0u8; 4];
    input.read_exact(&mut len)?;
    let len = u32::from_ne_bytes(len) as usize;
    if len > MAX_RESPONSE {
        return Err(io::Error::other(format!("greetd sent a message of {len} bytes")));
    }
    let mut payload = vec![0u8; len];
    input.read_exact(&mut payload)?;
    serde_json::from_slice(&payload).map_err(|e| io::Error::other(format!("greetd sent something unreadable: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The payload of one framed message, checking the length.
    fn unframe(bytes: &[u8]) -> &[u8] {
        let len = u32::from_ne_bytes(bytes[..4].try_into().unwrap()) as usize;
        assert_eq!(bytes.len(), 4 + len, "the length says {len}");
        &bytes[4..]
    }

    fn reference(bytes: &[u8]) -> greetd_ipc::Request {
        serde_json::from_slice(unframe(bytes)).expect("greetd_ipc reads it")
    }

    #[test]
    fn requests_are_what_greetd_reads() {
        let mut out = Vec::new();
        create_session(&mut out, "me").unwrap();
        // Byte for byte as recorded from the reference codec (serde_json, compact).
        let json = br#"{"type":"create_session","username":"me"}"#;
        let mut recorded = 41u32.to_ne_bytes().to_vec();
        assert_eq!(json.len(), 41);
        recorded.extend_from_slice(json);
        assert_eq!(out, recorded);
        assert!(matches!(reference(&out), greetd_ipc::Request::CreateSession { username } if username == "me"));

        let mut out = Vec::new();
        cancel_session(&mut out).unwrap();
        assert_eq!(unframe(&out), br#"{"type":"cancel_session"}"#);
        assert!(matches!(reference(&out), greetd_ipc::Request::CancelSession));

        let mut out = Vec::new();
        let cmd = vec!["victi-session".to_owned()];
        let env = vec![
            "XDG_SESSION_TYPE=wayland".to_owned(),
            "XDG_CURRENT_DESKTOP=victi".to_owned(),
        ];
        start_session(&mut out, &cmd, &env).unwrap();
        match reference(&out) {
            greetd_ipc::Request::StartSession { cmd: c, env: e } => {
                assert_eq!(c, cmd);
                assert_eq!(e, env);
            }
            other => panic!("{other:?}"),
        }
    }

    /// The man page's example (greetd-ipc(7), with spaces greetd's own
    /// writer does not put) is read by the reference codec like ours.
    #[test]
    fn the_man_pages_example_is_a_create_session() {
        let bytes: [u8; 48] = [
            0x2c, 0x00, 0x00, 0x00, 0x7b, 0x22, 0x74, 0x79, 0x70, 0x65, 0x22, 0x3a, 0x20, 0x22, 0x63, 0x72, 0x65, 0x61,
            0x74, 0x65, 0x5f, 0x73, 0x65, 0x73, 0x73, 0x69, 0x6f, 0x6e, 0x22, 0x2c, 0x20, 0x22, 0x75, 0x73, 0x65, 0x72,
            0x6e, 0x61, 0x6d, 0x65, 0x22, 0x3a, 0x20, 0x22, 0x6d, 0x65, 0x22, 0x7d,
        ];
        const { assert!(cfg!(target_endian = "little")) };
        assert!(matches!(reference(&bytes), greetd_ipc::Request::CreateSession { username } if username == "me"));
    }

    #[test]
    fn an_answer_is_escaped_and_read_back_whole() {
        for secret in [
            "hunter2",
            "",
            "pa\"ss\\wörd",
            "tab\there\nnew\u{1}line",
            "€uro ☃ 🦀",
            &"x".repeat(300),
        ] {
            let mut out = Vec::new();
            answer(&mut out, Some(secret.as_bytes())).unwrap();
            match reference(&out) {
                greetd_ipc::Request::PostAuthMessageResponse { response } => {
                    assert_eq!(response.as_deref(), Some(secret), "{secret:?}")
                }
                other => panic!("{other:?}"),
            }
        }
        let mut out = Vec::new();
        answer(&mut out, None).unwrap();
        assert!(matches!(
            reference(&out),
            greetd_ipc::Request::PostAuthMessageResponse { response: None }
        ));
        assert!(answer(&mut Vec::new(), Some(&[0xff, 0xfe])).is_err());
    }

    /// A writer that keeps each piece it was handed: the answer must reach
    /// the socket in pieces small enough that no big copy of it exists.
    #[test]
    fn an_answer_goes_out_in_small_pieces() {
        struct Pieces(Vec<usize>, Vec<u8>);
        impl Write for Pieces {
            fn write(&mut self, b: &[u8]) -> io::Result<usize> {
                self.0.push(b.len());
                self.1.extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut p = Pieces(Vec::new(), Vec::new());
        answer(&mut p, Some("y".repeat(500).as_bytes())).unwrap();
        assert!(p.0.iter().all(|n| *n <= 96), "{:?}", p.0);
        assert!(
            matches!(reference(&p.1), greetd_ipc::Request::PostAuthMessageResponse { response: Some(r) } if r.len() == 500)
        );
    }

    fn encoded(r: &greetd_ipc::Response) -> Vec<u8> {
        let payload = serde_json::to_vec(r).unwrap();
        let mut out = (payload.len() as u32).to_ne_bytes().to_vec();
        out.extend(payload);
        out
    }

    #[test]
    fn responses_from_greetd_are_read() {
        use greetd_ipc::{AuthMessageType as T, ErrorType as E, Response as R};
        let cases = [
            (R::Success, Response::Success),
            (
                R::AuthMessage {
                    auth_message_type: T::Secret,
                    auth_message: "Password: ".into(),
                },
                Response::AuthMessage {
                    auth_message_type: AuthKind::Secret,
                    auth_message: "Password: ".into(),
                },
            ),
            (
                R::AuthMessage {
                    auth_message_type: T::Visible,
                    auth_message: "Code:".into(),
                },
                Response::AuthMessage {
                    auth_message_type: AuthKind::Visible,
                    auth_message: "Code:".into(),
                },
            ),
            (
                R::AuthMessage {
                    auth_message_type: T::Info,
                    auth_message: "Touch the key".into(),
                },
                Response::AuthMessage {
                    auth_message_type: AuthKind::Info,
                    auth_message: "Touch the key".into(),
                },
            ),
            (
                R::AuthMessage {
                    auth_message_type: T::Error,
                    auth_message: "Expired".into(),
                },
                Response::AuthMessage {
                    auth_message_type: AuthKind::Error,
                    auth_message: "Expired".into(),
                },
            ),
            (
                R::Error {
                    error_type: E::AuthError,
                    description: "pam_authenticate: AUTH_ERR".into(),
                },
                Response::Error {
                    error_type: ErrorKind::AuthError,
                    description: "pam_authenticate: AUTH_ERR".into(),
                },
            ),
            (
                R::Error {
                    error_type: E::Error,
                    description: "a session is already being configured".into(),
                },
                Response::Error {
                    error_type: ErrorKind::Error,
                    description: "a session is already being configured".into(),
                },
            ),
        ];
        // All of them back to back, as they would come over one socket.
        let mut stream = Vec::new();
        for (theirs, _) in &cases {
            stream.extend(encoded(theirs));
        }
        let mut input = &stream[..];
        for (_, ours) in &cases {
            assert_eq!(&read_response(&mut input).unwrap(), ours);
        }
        assert!(read_response(&mut input).is_err(), "nothing more");
    }

    /// A recorded exchange of a password login, both directions, as bytes.
    #[test]
    fn a_recorded_password_login() {
        let said = |json: &str| {
            let mut v = (json.len() as u32).to_ne_bytes().to_vec();
            v.extend_from_slice(json.as_bytes());
            v
        };
        let from_greetd = [
            said(r#"{"type":"auth_message","auth_message_type":"secret","auth_message":"Password: "}"#),
            said(r#"{"type":"success"}"#),
            said(r#"{"type":"success"}"#),
        ]
        .concat();
        let mut to_greetd = Vec::new();
        let mut input = &from_greetd[..];
        create_session(&mut to_greetd, "alice").unwrap();
        assert_eq!(
            read_response(&mut input).unwrap(),
            Response::AuthMessage {
                auth_message_type: AuthKind::Secret,
                auth_message: "Password: ".into()
            }
        );
        answer(&mut to_greetd, Some(b"s3cret")).unwrap();
        assert_eq!(read_response(&mut input).unwrap(), Response::Success);
        start_session(
            &mut to_greetd,
            &["victi-session".into()],
            &["XDG_SESSION_TYPE=wayland".into()],
        )
        .unwrap();
        assert_eq!(read_response(&mut input).unwrap(), Response::Success);
        let expected = [
            said(r#"{"type":"create_session","username":"alice"}"#),
            said(r#"{"type":"post_auth_message_response","response":"s3cret"}"#),
            said(r#"{"type":"start_session","cmd":["victi-session"],"env":["XDG_SESSION_TYPE=wayland"]}"#),
        ]
        .concat();
        assert_eq!(to_greetd, expected);
    }

    #[test]
    fn a_huge_or_broken_response_is_an_error() {
        let mut big = (10_000_000u32).to_ne_bytes().to_vec();
        big.extend_from_slice(b"{}");
        assert!(read_response(&mut &big[..]).is_err());
        let mut odd = 7u32.to_ne_bytes().to_vec();
        odd.extend_from_slice(b"{\"x\":1}");
        assert!(read_response(&mut &odd[..]).is_err());
        let short = 9u32.to_ne_bytes();
        assert!(read_response(&mut &short[..]).is_err());
    }
}
