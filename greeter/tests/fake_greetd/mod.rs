//! A stand-in for greetd on a private socket, for the end-to-end tests.
//!
//! It speaks greetd's protocol with greetd's own codec (`greetd_ipc`) and
//! behaves as greetd 0.10.3 does where the greeter can tell (its
//! `context.rs`, `server.rs`, `session/conv.rs`): one conversation at a time
//! (`create_session` while one is open is an error), a failed conversation
//! stays until it is cancelled, and cancelling it answers `error` (greetd's
//! session worker has exited after the failure, so greetd cannot send it the
//! cancel: "unable to send message: Connection refused"), though the
//! conversation is gone all the same; an info or error message answered with
//! text, or a question answered with none, fails the conversation (greetd's
//! PAM conversation function refuses it: `auth_error`); `start_session` only
//! once the conversation succeeded. The conversations are scripted per user:
//!
//! - `alice`, `carol`: a secret "Password: ", right if it is [`PASSWORD`];
//! - `bob`: an info message, an error message, a secret "Password: ", then
//!   a visible "Verification code: ", right if they are [`PASSWORD`] and
//!   [`CODE`];
//! - `dora` (no account: typed in as "Other user"): a secret "Password: ",
//!   right if it is [`COMPOSED`];
//! - anyone else: "Password: ", always wrong.
//!
//! What happened is kept as lines (`create alice`, `secret`, `visible 424242`,
//! `ack`, `auth_error`, `success`, `start ...`, `cancel`, and `error ...` for
//! a request greetd would refuse); answers to secret questions are never
//! written down, only whether they were right.

use std::{
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use greetd_ipc::{AuthMessageType as T, ErrorType, Request, Response, codec::SyncCodec};

/// Test data, nobody's password.
pub const PASSWORD: &str = "correct horse";
pub const CODE: &str = "424242";
/// Typed with a dead key and a second layout (`e2e.rs`, `type_composed`).
pub const COMPOSED: &str = "café йц";

enum Step {
    Ask(T, &'static str),
}

struct Conversation {
    script: Vec<Step>,
    at: usize,
    answers: Vec<Option<String>>,
    failed: bool,
    ok: bool,
}

fn script(user: &str) -> Vec<Step> {
    match user {
        "bob" => vec![
            Step::Ask(T::Info, "Welcome back, Bob."),
            Step::Ask(T::Error, "Your password expires in 3 days."),
            Step::Ask(T::Secret, "Password: "),
            Step::Ask(T::Visible, "Verification code: "),
        ],
        _ => vec![Step::Ask(T::Secret, "Password: ")],
    }
}

fn right(user: &str, answers: &[Option<String>]) -> bool {
    let a = |i: usize| answers.get(i).cloned().flatten();
    match user {
        "alice" | "carol" => a(0).as_deref() == Some(PASSWORD),
        "bob" => a(2).as_deref() == Some(PASSWORD) && a(3).as_deref() == Some(CODE),
        "dora" => a(0).as_deref() == Some(COMPOSED),
        _ => false,
    }
}

#[derive(Clone, Default)]
pub struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    fn say(&self, line: String) {
        self.0.lock().unwrap().push(line);
    }

    pub fn lines(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }

    pub fn count(&self, line: &str) -> usize {
        self.lines().iter().filter(|l| *l == line).count()
    }

    pub fn has_start(&self) -> Option<String> {
        self.lines().into_iter().find(|l| l.starts_with("start "))
    }
}

pub struct FakeGreetd {
    pub path: PathBuf,
    pub log: Log,
}

impl FakeGreetd {
    /// Listens at `path`; serves one greeter after another until the test ends.
    pub fn start(path: &Path) -> Self {
        let listener = UnixListener::bind(path).expect("the fake greetd's socket");
        let log = Log::default();
        let served = log.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { break };
                let log = served.clone();
                std::thread::spawn(move || serve(stream, &log));
            }
        });
        Self {
            path: path.to_owned(),
            log,
        }
    }
}

fn question(c: &Conversation) -> Response {
    match &c.script[c.at] {
        Step::Ask(kind, text) => Response::AuthMessage {
            auth_message_type: match kind {
                T::Visible => T::Visible,
                T::Secret => T::Secret,
                T::Info => T::Info,
                T::Error => T::Error,
            },
            auth_message: (*text).to_owned(),
        },
    }
}

fn refuse(log: &Log, why: &str) -> Response {
    log.say(format!("error {why}"));
    Response::Error {
        error_type: ErrorType::Error,
        description: why.to_owned(),
    }
}

fn serve(mut stream: UnixStream, log: &Log) {
    let mut current: Option<(String, Conversation)> = None;
    loop {
        let request = match Request::read_from(&mut stream) {
            Ok(r) => r,
            Err(_) => return,
        };
        let response = match request {
            Request::CreateSession { username } => {
                log.say(format!("create {username}"));
                if current.is_some() {
                    refuse(log, "a session is already being configured")
                } else {
                    let c = Conversation {
                        script: script(&username),
                        at: 0,
                        answers: Vec::new(),
                        failed: false,
                        ok: false,
                    };
                    let q = question(&c);
                    current = Some((username, c));
                    q
                }
            }
            Request::PostAuthMessageResponse { response } => match &mut current {
                None => refuse(log, "no session under configuration"),
                Some((_, c)) if c.failed || c.ok => refuse(log, "session has no pending questions"),
                Some((user, c)) => {
                    let Step::Ask(kind, _) = &c.script[c.at];
                    // greetd's conversation: info and error messages take no
                    // answer, questions need one.
                    let fits = matches!(kind, T::Info | T::Error) == response.is_none();
                    match kind {
                        T::Info | T::Error => log.say(if response.is_none() {
                            "ack".into()
                        } else {
                            "ack with text".into()
                        }),
                        T::Secret => log.say("secret".into()),
                        T::Visible => log.say(format!("visible {}", response.clone().unwrap_or_default())),
                    }
                    c.answers.push(response);
                    c.at += 1;
                    if !fits {
                        c.failed = true;
                        log.say("auth_error".into());
                        Response::Error {
                            error_type: ErrorType::AuthError,
                            description: "pam_authenticate: CONV_ERR".into(),
                        }
                    } else if c.at < c.script.len() {
                        question(c)
                    } else if right(user, &c.answers) {
                        c.ok = true;
                        log.say("success".into());
                        Response::Success
                    } else {
                        // PAM takes its time after a wrong answer.
                        std::thread::sleep(Duration::from_millis(300));
                        c.failed = true;
                        log.say("auth_error".into());
                        Response::Error {
                            error_type: ErrorType::AuthError,
                            description: "pam_authenticate: AUTH_ERR".into(),
                        }
                    }
                }
            },
            Request::StartSession { cmd, env } => match &current {
                Some((_, c)) if c.ok => {
                    log.say(format!("start {} | {}", cmd.join(" "), env.join(" ")));
                    current = None;
                    Response::Success
                }
                Some(_) => refuse(log, "session is not ready"),
                None => refuse(log, "no session active"),
            },
            Request::CancelSession => {
                log.say("cancel".into());
                match current.take() {
                    // greetd's worker exited after the failure: the cancel
                    // cannot reach it, which greetd reports, though the
                    // conversation is gone.
                    Some((_, c)) if c.failed => Response::Error {
                        error_type: ErrorType::Error,
                        description: "unable to send message: Connection refused (os error 111)".into(),
                    },
                    _ => Response::Success,
                }
            }
        };
        if response.write_to(&mut stream).is_err() {
            return;
        }
    }
}
