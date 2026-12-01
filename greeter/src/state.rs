//! What the login screen is doing, without any I/O: keys, presses and what
//! greetd said in; orders for greetd and the rest out, and what the scene
//! shows. Time is passed in, so tests step it.
//!
//! - **The list.** The people who can log in, and "Other user…". Up and Down
//!   choose (a letter jumps to the next name that starts with it), Enter
//!   picks. The user who logged in last is picked at start, so their
//!   password field is there at once; with one account it is picked too.
//! - **Other user.** A name typed in; Enter starts a login for it.
//! - **A login** is greetd's conversation with PAM: `create_session`, then
//!   whatever PAM asks, one message at a time. A question (secret: dots;
//!   visible: the text) is answered with what is typed and Enter; an info or
//!   error message is shown and acknowledged at once (a fingerprint reader
//!   says "place your finger" and goes on waiting). `success` means PAM is
//!   satisfied: `start_session` with the chosen session's command, and once
//!   greetd says yes the greeter is done.
//! - **Failures.** An `auth_error` clears the field, says so, cancels the
//!   conversation (greetd keeps a failed one until it is cancelled) and starts
//!   a new one for the same user. From the third failure in a row on, the
//!   next answer waits: 5 s, doubling, at most 60 s (typing goes on, Enter
//!   waits). Any other error, or a failure before anything was typed (an
//!   account PAM refuses without asking), is shown and waits for Enter, so a
//!   broken PAM never makes the greeter ask greetd in a loop.
//! - **Escape** clears the field, then goes back to the list (cancelling the
//!   conversation in the background). While greetd has not answered yet, it
//!   is remembered and done when greetd answers.
//! - **The bar.** Tab and Shift+Tab move the focus round the field (or the
//!   list), the session, the keyboard layout (with more than one), the
//!   accessibility menu, and suspend, restart and power off (those logind
//!   allows). Left and Right move along the bar, Up or Escape go back to the
//!   field, Enter or Space press. The session and accessibility buttons open
//!   a menu (Up, Down, Enter, Escape); a power button asks first (Enter does
//!   it, Escape does not).
//!
//! Everything a pointer can press comes in as a [`Ui`] event and does what
//! the same key would.

use std::time::{Duration, Instant};

use crate::{
    ipc::{AuthKind, ErrorKind, Response},
    link::{Heard, Order},
    memory::{Access, Memory},
    secret::Secret,
    sessions::{self, Session, Wrappers},
    users::{self, User},
};

/// What a key means here.
#[derive(Clone, PartialEq, Eq)]
pub enum Key {
    /// Text the key produced: a piece of a name or a password, wiped when
    /// the key is dropped.
    Text(String),
    Backspace,
    Enter,
    Escape,
    /// Ctrl+U: clear the field.
    ClearLine,
    Up,
    Down,
    Left,
    Right,
    Tab,
    BackTab,
    Home,
    End,
}

impl Drop for Key {
    fn drop(&mut self) {
        if let Key::Text(text) = self {
            // SAFETY: zeros are valid UTF-8.
            crate::secret::wipe(unsafe { text.as_bytes_mut() });
        }
    }
}

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Key::Text(_) => f.write_str("Text(..)"),
            Key::Backspace => f.write_str("Backspace"),
            Key::Enter => f.write_str("Enter"),
            Key::Escape => f.write_str("Escape"),
            Key::ClearLine => f.write_str("ClearLine"),
            Key::Up => f.write_str("Up"),
            Key::Down => f.write_str("Down"),
            Key::Left => f.write_str("Left"),
            Key::Right => f.write_str("Right"),
            Key::Tab => f.write_str("Tab"),
            Key::BackTab => f.write_str("BackTab"),
            Key::Home => f.write_str("Home"),
            Key::End => f.write_str("End"),
        }
    }
}

/// Where the keyboard is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// The list, or the field.
    Main,
    Session,
    Layout,
    Access,
    Suspend,
    Reboot,
    PowerOff,
}

impl Focus {
    pub fn name(self) -> &'static str {
        match self {
            Focus::Main => "main",
            Focus::Session => "session",
            Focus::Layout => "layout",
            Focus::Access => "access",
            Focus::Suspend => "suspend",
            Focus::Reboot => "reboot",
            Focus::PowerOff => "poweroff",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    Suspend,
    Reboot,
    Off,
}

impl Power {
    pub fn name(self) -> &'static str {
        match self {
            Power::Suspend => "suspend",
            Power::Reboot => "reboot",
            Power::Off => "poweroff",
        }
    }
}

/// The accessibility menu's rows.
pub const ACCESS_ROWS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    None,
    Sessions {
        sel: usize,
    },
    Access {
        sel: usize,
    },
    /// `sel` 0 is "Cancel", 1 does it.
    Confirm {
        what: Power,
        sel: usize,
    },
}

/// A press in the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ui {
    /// A row of the list, by its place in the whole list ("Other user" last).
    Row(usize),
    /// The field.
    Field,
    /// The card's back button.
    Back,
    /// A button of the bar.
    Bar(Focus),
    /// A row of the open menu.
    MenuRow(usize),
    /// The confirmation's buttons.
    Confirm(bool),
    /// Somewhere outside an open menu.
    Dismiss,
}

/// What the caller must do.
#[derive(Debug)]
pub enum Action {
    Send(Order),
    /// greetd will start the session once the greeter has gone.
    Started,
    NextLayout,
    Power(Power),
    /// Flip this row of the accessibility menu, and theme the scene again.
    Access(usize),
    /// Write the memory.
    Save,
}

/// Failures in a row that are free; from the next one on, each waits.
pub const FREE_FAILURES: u32 = 2;
pub const FIRST_WAIT: Duration = Duration::from_secs(5);
pub const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// How long to wait after the `failures`th failure in a row.
pub fn wait_after(failures: u32) -> Duration {
    if failures <= FREE_FAILURES {
        return Duration::ZERO;
    }
    let doublings = (failures - FREE_FAILURES - 1).min(8);
    (FIRST_WAIT * 2u32.pow(doublings)).min(LONGEST_WAIT)
}

/// Where Escape (and the card's back button) goes from a login: the list.
pub const BACK: &str = "other users";

/// How many rows of the list show at once.
pub const ROWS: usize = 5;
/// How many PAM messages show at once (the last ones).
pub const NOTES: usize = 3;
/// The longest user name typed in.
pub const MAX_NAME: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Line {
    None,
    Checking,
    /// A failure; `wrong_password` when only secrets were asked.
    Failed {
        wrong_password: bool,
    },
    Error(String),
    StartFailed(String),
    Starting,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Prompt {
    secret: bool,
    text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Note {
    error: bool,
    text: String,
    attempt: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Talking,
    Starting,
    Started,
}

#[derive(Debug, Clone)]
struct Auth {
    login: String,
    /// The listed user, if it is one.
    user: Option<usize>,
    prompt: Option<Prompt>,
    notes: Vec<Note>,
    line: Line,
    /// Something typed was sent in this attempt; `visible` if any of it
    /// was an open answer.
    answered: bool,
    visible: bool,
    stage: Stage,
}

#[derive(Debug, Clone)]
enum View {
    List,
    Other,
    Auth(Auth),
}

/// What to do once greetd has answered a cancel.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Then {
    /// A new conversation for the same user.
    Retry,
    /// Nothing: the field waits for Enter.
    Idle,
    /// A login for someone else.
    Begin(String, Option<usize>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Pending {
    Create,
    Answer,
    Start,
    Cancel(Then),
}

/// One row of the list as shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowShown {
    pub name: String,
    pub login: String,
    pub initials: String,
    pub face: String,
    pub hue: u8,
    pub other: bool,
}

/// The person the card is about.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Who {
    pub name: String,
    pub login: String,
    pub initials: String,
    pub face: String,
    pub hue: u8,
}

/// Everything the scene shows; see greeter.scn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// `list`, `other` or `auth`.
    pub view: &'static str,
    /// `list`, `other`, `waiting` (greetd has it), `prompt`, `failed`,
    /// `backoff`, `idle`, `starting`, `started`.
    pub phase: &'static str,
    pub rows: Vec<RowShown>,
    /// The place of `rows[0]` in the whole list.
    pub first: usize,
    /// The selected row among `rows`.
    pub row_sel: usize,
    pub more_above: bool,
    pub more_below: bool,
    pub who: Who,
    pub prompt: String,
    /// The field is shown, hidden (dots) or open (text).
    pub field: bool,
    pub secret: bool,
    pub dots: usize,
    /// What an open field holds (never a secret one's).
    pub typed: String,
    /// PAM's messages, oldest first: (is an error, text).
    pub notes: Vec<(bool, String)>,
    pub message: String,
    /// `none`, `info`, `danger`.
    pub tone: &'static str,
    pub hint: String,
    pub focus: Focus,
    /// `none`, `sessions`, `access`, `confirm`.
    pub menu: &'static str,
    pub menu_sel: usize,
    pub confirm: Power,
    pub sessions: Vec<(String, &'static str)>,
    pub session: usize,
    pub session_name: String,
    pub can: [bool; 3],
    pub failures: u32,
    /// Whose wallpaper the backdrop shows: the person last picked (at the
    /// start, who logged in last), if they are listed.
    pub wall_uid: Option<u32>,
}

pub struct Greeter {
    users: Vec<User>,
    sessions: Vec<Session>,
    wrappers: Wrappers,
    pub memory: Memory,
    session: usize,
    view: View,
    list_sel: usize,
    list_first: usize,
    field: Secret,
    focus: Focus,
    menu: Menu,
    pending: Option<Pending>,
    /// Out of the conversation once greetd answers what it has.
    wanted: Option<Then>,
    /// greetd has a conversation of ours (between `create` and `cancel`).
    live: bool,
    failures: u32,
    wait_until: Option<Instant>,
    attempt: u32,
    can: [bool; 3],
    layouts: bool,
    lost: Option<String>,
    /// The listed person last picked, whose wallpaper is shown.
    wall_user: Option<usize>,
}

impl Greeter {
    /// The screen at start, and what to do at once (a login for the last
    /// user, or the only one).
    pub fn new(
        mut users: Vec<User>,
        sessions: Vec<Session>,
        wrappers: Wrappers,
        memory: Memory,
    ) -> (Self, Vec<Action>) {
        // Someone who logged in last by typing their name is listed too.
        if let Some(last) = &memory.last_user
            && !users.iter().any(|u| &u.login == last)
            && !last.is_empty()
        {
            users.push(users::named(last));
        }
        let mut g = Greeter {
            users,
            sessions,
            wrappers,
            memory,
            session: 0,
            view: View::List,
            list_sel: 0,
            list_first: 0,
            field: Secret::new(),
            focus: Focus::Main,
            menu: Menu::None,
            pending: None,
            wanted: None,
            live: false,
            failures: 0,
            wait_until: None,
            attempt: 0,
            can: [false; 3],
            layouts: false,
            lost: None,
            wall_user: None,
        };
        g.session = g.default_session(None);
        let last = g
            .memory
            .last_user
            .as_ref()
            .and_then(|l| g.users.iter().position(|u| &u.login == l));
        let mut actions = Vec::new();
        match (last, g.users.len()) {
            (Some(i), _) => {
                g.select(i);
                actions.extend(g.begin_user(i));
            }
            (None, 1) => actions.extend(g.begin_user(0)),
            (None, 0) => g.view = View::Other,
            _ => {}
        }
        (g, actions)
    }

    #[cfg(test)]
    pub fn users(&self) -> &[User] {
        &self.users
    }

    /// What logind allows: suspend, restart, power off.
    pub fn set_power(&mut self, can: [bool; 3]) {
        self.can = can;
        if !self.focus_order().contains(&self.focus) {
            self.focus = Focus::Main;
        }
    }

    /// The keymap has more than one layout.
    pub fn set_layouts(&mut self, more_than_one: bool) {
        self.layouts = more_than_one;
        if !self.focus_order().contains(&self.focus) {
            self.focus = Focus::Main;
        }
    }

    pub fn access(&self) -> Access {
        self.memory.access
    }

    /// The session `login` gets unless they choose: their last, else
    /// VictiDE, else the first.
    fn default_session(&self, login: Option<&str>) -> usize {
        login
            .and_then(|l| self.memory.session_of(l))
            .and_then(|id| self.sessions.iter().position(|s| s.id == id))
            .or_else(|| self.sessions.iter().position(|s| s.id == sessions::VICTI))
            .unwrap_or(0)
    }

    fn auth(&self) -> Option<&Auth> {
        match &self.view {
            View::Auth(a) => Some(a),
            _ => None,
        }
    }

    fn auth_mut(&mut self) -> Option<&mut Auth> {
        match &mut self.view {
            View::Auth(a) => Some(a),
            _ => None,
        }
    }

    /// The rows of the list: the users, then "Other user".
    fn rows(&self) -> usize {
        self.users.len() + 1
    }

    fn select(&mut self, i: usize) {
        self.list_sel = i.min(self.rows() - 1);
        if self.list_sel < self.list_first {
            self.list_first = self.list_sel;
        }
        if self.list_sel >= self.list_first + ROWS {
            self.list_first = self.list_sel + 1 - ROWS;
        }
    }

    fn waiting(&self, now: Instant) -> bool {
        self.wait_until.is_some_and(|t| now < t)
    }

    // ── talking to greetd ────────────────────────────────────────────

    fn send(&mut self, order: Order, pending: Pending) -> Action {
        self.pending = Some(pending);
        Action::Send(order)
    }

    fn begin_user(&mut self, i: usize) -> Vec<Action> {
        let login = self.users[i].login.clone();
        self.begin(login, Some(i))
    }

    /// A login for `login`.
    fn begin(&mut self, login: String, user: Option<usize>) -> Vec<Action> {
        self.menu = Menu::None;
        self.focus = Focus::Main;
        self.field.clear();
        self.session = self.default_session(Some(&login));
        if user.is_some() {
            self.wall_user = user;
        }
        self.attempt += 1;
        self.view = View::Auth(Auth {
            login: login.clone(),
            user,
            prompt: None,
            notes: Vec::new(),
            line: Line::None,
            answered: false,
            visible: false,
            stage: Stage::Talking,
        });
        if self.lost.is_some() {
            return Vec::new();
        }
        match &mut self.pending {
            None => {
                self.live = true;
                vec![self.send(Order::Create(login), Pending::Create)]
            }
            Some(Pending::Cancel(then)) => {
                *then = Then::Begin(login, user);
                Vec::new()
            }
            Some(_) => {
                self.wanted = Some(Then::Begin(login, user));
                Vec::new()
            }
        }
    }

    fn cancel(&mut self, then: Then) -> Vec<Action> {
        vec![self.send(Order::Cancel, Pending::Cancel(then))]
    }

    /// Back to the list, ending the conversation in the background.
    fn back_to_list(&mut self) -> Vec<Action> {
        if let Some(i) = self.auth().and_then(|a| a.user) {
            self.select(i);
        }
        self.view = View::List;
        self.field.clear();
        self.leave()
    }

    /// Ends the conversation, whatever stage it is at.
    fn leave(&mut self) -> Vec<Action> {
        match &mut self.pending {
            Some(Pending::Cancel(then)) => {
                *then = Then::Idle;
                Vec::new()
            }
            Some(Pending::Create | Pending::Answer) => {
                self.wanted = Some(Then::Idle);
                Vec::new()
            }
            Some(Pending::Start) => Vec::new(),
            None if self.live => self.cancel(Then::Idle),
            None => Vec::new(),
        }
    }

    fn then(&mut self, then: Then) -> Vec<Action> {
        self.live = false;
        match then {
            Then::Idle => Vec::new(),
            Then::Retry => {
                let Some(login) = self.auth().map(|a| a.login.clone()) else {
                    return Vec::new();
                };
                self.attempt += 1;
                if let Some(a) = self.auth_mut() {
                    a.answered = false;
                    a.visible = false;
                }
                self.live = true;
                vec![self.send(Order::Create(login), Pending::Create)]
            }
            Then::Begin(login, user) => self.begin(login, user),
        }
    }

    /// greetd said something.
    pub fn heard(&mut self, heard: Heard, now: Instant) -> Vec<Action> {
        let reply = match heard {
            Heard::Reply(r) => r,
            Heard::Broken(e) => {
                self.pending = None;
                self.live = false;
                self.lost = Some(e);
                return Vec::new();
            }
        };
        match self.pending.take() {
            None => Vec::new(),
            Some(Pending::Cancel(then)) => self.then(then),
            Some(Pending::Start) => match reply {
                Response::Success => {
                    if let Some(a) = self.auth_mut() {
                        a.stage = Stage::Started;
                    }
                    let login = self.auth().map(|a| a.login.clone()).unwrap_or_default();
                    if let Some(s) = self.sessions.get(self.session) {
                        let id = s.id.clone();
                        self.memory.started(&login, &id);
                    }
                    vec![Action::Save, Action::Started]
                }
                Response::Error { description, .. } => {
                    if let Some(a) = self.auth_mut() {
                        a.stage = Stage::Talking;
                        a.line = Line::StartFailed(description);
                    }
                    self.cancel(Then::Idle)
                }
                Response::AuthMessage { .. } => {
                    if let Some(a) = self.auth_mut() {
                        a.stage = Stage::Talking;
                        a.line = Line::StartFailed("greetd asked something more".into());
                    }
                    self.cancel(Then::Idle)
                }
            },
            Some(Pending::Create | Pending::Answer) => {
                if let Some(then) = self.wanted.take() {
                    return self.cancel(then);
                }
                if self.auth().is_none() {
                    return self.cancel(Then::Idle);
                }
                self.conversation(reply, now)
            }
        }
    }

    fn conversation(&mut self, reply: Response, now: Instant) -> Vec<Action> {
        let attempt = self.attempt;
        match reply {
            Response::Success => {
                let Some(s) = self.sessions.get(self.session) else {
                    if let Some(a) = self.auth_mut() {
                        a.line = Line::Error("there is no session to start".into());
                    }
                    return self.cancel(Then::Idle);
                };
                let (cmd, env) = sessions::command(s, &self.wrappers);
                self.failures = 0;
                self.wait_until = None;
                if let Some(a) = self.auth_mut() {
                    a.stage = Stage::Starting;
                    a.prompt = None;
                    a.line = Line::Starting;
                }
                vec![self.send(Order::Start { cmd, env }, Pending::Start)]
            }
            Response::AuthMessage {
                auth_message_type: kind @ (AuthKind::Info | AuthKind::Error),
                auth_message,
            } => {
                if let Some(a) = self.auth_mut() {
                    // A new attempt's messages replace an earlier one's.
                    a.notes.retain(|n| n.attempt == attempt);
                    a.notes.push(Note {
                        error: kind == AuthKind::Error,
                        text: auth_message.trim().to_owned(),
                        attempt,
                    });
                }
                vec![self.send(Order::Answer(None), Pending::Answer)]
            }
            Response::AuthMessage {
                auth_message_type: kind,
                auth_message,
            } => {
                self.field.clear();
                if let Some(a) = self.auth_mut() {
                    a.prompt = Some(Prompt {
                        secret: kind == AuthKind::Secret,
                        text: prompt_text(&auth_message),
                    });
                    if a.line == Line::Checking {
                        a.line = Line::None;
                    }
                }
                Vec::new()
            }
            Response::Error {
                error_type,
                description,
            } => {
                self.failures += 1;
                let wait = wait_after(self.failures);
                self.wait_until = (!wait.is_zero()).then(|| now + wait);
                self.field.clear();
                let mut retry = false;
                if let Some(a) = self.auth_mut() {
                    a.prompt = None;
                    match error_type {
                        ErrorKind::AuthError => {
                            a.line = Line::Failed {
                                wrong_password: !a.visible,
                            };
                            retry = a.answered;
                        }
                        ErrorKind::Error => a.line = Line::Error(description),
                    }
                }
                self.cancel(if retry { Then::Retry } else { Then::Idle })
            }
        }
    }

    // ── keys ─────────────────────────────────────────────────────────

    /// The focus stops, in order.
    fn focus_order(&self) -> Vec<Focus> {
        let mut out = vec![Focus::Main];
        if !self.sessions.is_empty() {
            out.push(Focus::Session);
        }
        if self.layouts {
            out.push(Focus::Layout);
        }
        out.push(Focus::Access);
        for (can, f) in self.can.iter().zip([Focus::Suspend, Focus::Reboot, Focus::PowerOff]) {
            if *can {
                out.push(f);
            }
        }
        out
    }

    fn move_focus(&mut self, by: isize) {
        let order = self.focus_order();
        let at = order.iter().position(|f| *f == self.focus).unwrap_or(0) as isize;
        let n = order.len() as isize;
        self.focus = order[(at + by).rem_euclid(n) as usize];
    }

    /// Along the bar only (Left and Right): stops at its ends.
    fn move_on_bar(&mut self, by: isize) {
        let order: Vec<Focus> = self.focus_order().into_iter().filter(|f| *f != Focus::Main).collect();
        let at = order.iter().position(|f| *f == self.focus).unwrap_or(0) as isize;
        self.focus = order[(at + by).clamp(0, order.len() as isize - 1) as usize];
    }

    /// A key was pressed (or repeated).
    pub fn key(&mut self, key: Key, now: Instant) -> Vec<Action> {
        self.tick(now);
        if self.auth().is_some_and(|a| a.stage != Stage::Talking) {
            return Vec::new();
        }
        if self.menu != Menu::None {
            return self.menu_key(&key);
        }
        match key {
            Key::Tab => {
                self.move_focus(1);
                return Vec::new();
            }
            Key::BackTab => {
                self.move_focus(-1);
                return Vec::new();
            }
            _ => {}
        }
        if self.focus != Focus::Main {
            return match key {
                Key::Left => {
                    self.move_on_bar(-1);
                    Vec::new()
                }
                Key::Right => {
                    self.move_on_bar(1);
                    Vec::new()
                }
                Key::Up | Key::Escape => {
                    self.focus = Focus::Main;
                    Vec::new()
                }
                Key::Enter => self.press(self.focus),
                Key::Text(ref t) if t == " " => self.press(self.focus),
                _ => Vec::new(),
            };
        }
        if self.lost.is_some() {
            return Vec::new();
        }
        match &self.view {
            View::List => self.list_key(key),
            View::Other => self.other_key(key),
            View::Auth(_) => self.auth_key(key, now),
        }
    }

    fn list_key(&mut self, key: Key) -> Vec<Action> {
        match key {
            Key::Up => self.select(self.list_sel.saturating_sub(1)),
            Key::Down => self.select(self.list_sel + 1),
            Key::Home => self.select(0),
            Key::End => self.select(self.rows() - 1),
            Key::Enter => return self.pick(self.list_sel),
            Key::Text(ref t) => {
                let t = t.to_lowercase();
                let n = self.users.len();
                if n > 0 && !t.trim().is_empty() {
                    let found = (1..=n).map(|k| (self.list_sel + k) % n).find(|&i| {
                        self.users[i].name.to_lowercase().starts_with(&t) || self.users[i].login.starts_with(&t)
                    });
                    if let Some(i) = found {
                        self.select(i);
                    }
                }
            }
            _ => {}
        }
        Vec::new()
    }

    fn pick(&mut self, row: usize) -> Vec<Action> {
        self.select(row);
        if row >= self.users.len() {
            self.view = View::Other;
            self.field.clear();
            return Vec::new();
        }
        self.begin_user(row)
    }

    fn type_into_field(&mut self, text: &str, limit: usize) -> bool {
        if text.is_empty() || text.chars().any(char::is_control) || self.field.bytes().len() + text.len() > limit {
            return false;
        }
        self.field.push_str(text)
    }

    fn other_key(&mut self, key: Key) -> Vec<Action> {
        match key {
            Key::Text(ref t) => {
                self.type_into_field(t, MAX_NAME);
            }
            Key::Backspace => self.field.pop(),
            Key::ClearLine => self.field.clear(),
            Key::Escape => {
                self.field.clear();
                self.view = View::List;
            }
            Key::Enter => {
                let login = String::from_utf8_lossy(self.field.bytes()).trim().to_owned();
                if login.is_empty() {
                    return Vec::new();
                }
                self.field.clear();
                let user = self.users.iter().position(|u| u.login == login);
                return self.begin(login, user);
            }
            _ => {}
        }
        Vec::new()
    }

    fn auth_key(&mut self, key: Key, now: Instant) -> Vec<Action> {
        let Some(a) = self.auth() else {
            return Vec::new();
        };
        let has_prompt = a.prompt.is_some();
        let secret = a.prompt.as_ref().is_some_and(|p| p.secret);
        let busy = self.pending.is_some();
        if busy && !has_prompt {
            // greetd has it: only Escape counts, done when it answers.
            if key == Key::Escape {
                return self.back_to_list();
            }
            return Vec::new();
        }
        match key {
            Key::Text(ref t) if has_prompt => {
                self.type_into_field(t, crate::secret::CAPACITY);
            }
            Key::Backspace if has_prompt => self.field.pop(),
            Key::ClearLine if has_prompt => self.field.clear(),
            Key::Escape => {
                if !self.field.is_empty() {
                    self.field.clear();
                } else {
                    return self.back_to_list();
                }
            }
            Key::Enter if has_prompt => {
                if self.waiting(now) || (secret && self.field.is_empty()) {
                    return Vec::new();
                }
                let attempt = self.attempt;
                let answer = self.field.take();
                if let Some(a) = self.auth_mut() {
                    a.notes.retain(|n| n.attempt == attempt);
                    a.answered = true;
                    a.visible |= !secret;
                    a.prompt = None;
                    a.line = Line::Checking;
                }
                return vec![self.send(Order::Answer(Some(answer)), Pending::Answer)];
            }
            Key::Enter if !busy && !self.live => {
                // After an error: try again.
                if self.waiting(now) {
                    return Vec::new();
                }
                let login = self.auth().map(|a| a.login.clone()).unwrap_or_default();
                self.attempt += 1;
                if let Some(a) = self.auth_mut() {
                    a.answered = false;
                    a.visible = false;
                }
                self.live = true;
                return vec![self.send(Order::Create(login), Pending::Create)];
            }
            _ => {}
        }
        Vec::new()
    }

    /// A button of the bar pressed.
    fn press(&mut self, f: Focus) -> Vec<Action> {
        self.focus = f;
        match f {
            Focus::Main => {}
            Focus::Session => {
                if !self.sessions.is_empty() {
                    self.menu = Menu::Sessions { sel: self.session };
                }
            }
            Focus::Layout => return vec![Action::NextLayout],
            Focus::Access => self.menu = Menu::Access { sel: 0 },
            Focus::Suspend => {
                self.menu = Menu::Confirm {
                    what: Power::Suspend,
                    sel: 1,
                }
            }
            Focus::Reboot => {
                self.menu = Menu::Confirm {
                    what: Power::Reboot,
                    sel: 1,
                }
            }
            Focus::PowerOff => {
                self.menu = Menu::Confirm {
                    what: Power::Off,
                    sel: 1,
                }
            }
        }
        Vec::new()
    }

    fn menu_key(&mut self, key: &Key) -> Vec<Action> {
        let activate = matches!(key, Key::Enter) || matches!(key, Key::Text(t) if t == " ");
        match self.menu {
            Menu::None => Vec::new(),
            Menu::Sessions { sel } => {
                let n = self.sessions.len().max(1);
                match key {
                    Key::Up => {
                        self.menu = Menu::Sessions {
                            sel: sel.saturating_sub(1),
                        }
                    }
                    Key::Down => {
                        self.menu = Menu::Sessions {
                            sel: (sel + 1).min(n - 1),
                        }
                    }
                    Key::Home => self.menu = Menu::Sessions { sel: 0 },
                    Key::End => self.menu = Menu::Sessions { sel: n - 1 },
                    Key::Escape | Key::Tab | Key::BackTab => self.menu = Menu::None,
                    _ if activate => return self.menu_row(sel),
                    _ => {}
                }
                Vec::new()
            }
            Menu::Access { sel } => {
                match key {
                    Key::Up => {
                        self.menu = Menu::Access {
                            sel: sel.saturating_sub(1),
                        }
                    }
                    Key::Down => {
                        self.menu = Menu::Access {
                            sel: (sel + 1).min(ACCESS_ROWS - 1),
                        }
                    }
                    Key::Escape | Key::Tab | Key::BackTab => self.menu = Menu::None,
                    _ if activate => return self.menu_row(sel),
                    _ => {}
                }
                Vec::new()
            }
            Menu::Confirm { what, sel } => {
                match key {
                    Key::Left | Key::Right | Key::Tab | Key::BackTab => {
                        self.menu = Menu::Confirm { what, sel: 1 - sel };
                    }
                    Key::Escape => self.menu = Menu::None,
                    _ if activate => return self.confirm(sel == 1),
                    _ => {}
                }
                Vec::new()
            }
        }
    }

    fn menu_row(&mut self, row: usize) -> Vec<Action> {
        match self.menu {
            Menu::Sessions { .. } => {
                if row < self.sessions.len() {
                    self.session = row;
                }
                self.menu = Menu::None;
                Vec::new()
            }
            Menu::Access { .. } => {
                let row = row.min(ACCESS_ROWS - 1);
                self.menu = Menu::Access { sel: row };
                vec![Action::Access(row), Action::Save]
            }
            _ => Vec::new(),
        }
    }

    fn confirm(&mut self, yes: bool) -> Vec<Action> {
        let Menu::Confirm { what, .. } = self.menu else {
            return Vec::new();
        };
        self.menu = Menu::None;
        if yes { vec![Action::Power(what)] } else { Vec::new() }
    }

    /// Flips one of the accessibility settings; `current` is what is shown
    /// now (the system's setting or the remembered one).
    pub fn toggle_access(&mut self, row: usize, current: Access) {
        let a = &mut self.memory.access;
        match row {
            0 => a.high_contrast = Some(!current.high_contrast.unwrap_or(false)),
            1 => a.large_text = Some(!current.large_text.unwrap_or(false)),
            2 => a.reduced_motion = Some(!current.reduced_motion.unwrap_or(false)),
            _ => a.light = Some(!current.light.unwrap_or(false)),
        }
    }

    /// A press in the scene.
    pub fn ui(&mut self, ui: Ui, now: Instant) -> Vec<Action> {
        self.tick(now);
        if self.auth().is_some_and(|a| a.stage != Stage::Talking) {
            return Vec::new();
        }
        match ui {
            Ui::Dismiss => {
                self.menu = Menu::None;
                Vec::new()
            }
            Ui::MenuRow(i) => self.menu_row(i),
            Ui::Confirm(yes) => self.confirm(yes),
            Ui::Bar(f) => {
                let again = self.menu != Menu::None && self.focus == f;
                self.menu = Menu::None;
                if again || !self.focus_order().contains(&f) {
                    return Vec::new();
                }
                self.press(f)
            }
            _ if self.menu != Menu::None => {
                self.menu = Menu::None;
                Vec::new()
            }
            Ui::Field => {
                self.focus = Focus::Main;
                Vec::new()
            }
            Ui::Back => {
                self.focus = Focus::Main;
                match self.view {
                    View::Auth(_) => self.back_to_list(),
                    View::Other => {
                        self.field.clear();
                        self.view = View::List;
                        Vec::new()
                    }
                    View::List => Vec::new(),
                }
            }
            Ui::Row(i) => {
                self.focus = Focus::Main;
                if matches!(self.view, View::List) && i < self.rows() && self.lost.is_none() {
                    self.pick(i)
                } else {
                    Vec::new()
                }
            }
        }
    }

    // ── time ─────────────────────────────────────────────────────────

    /// Time went by: a wait may be over. True while something shown changes
    /// with time (the countdown).
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.wait_until.is_some_and(|t| now >= t) {
            self.wait_until = None;
            return true;
        }
        self.wait_until.is_some()
    }

    /// When `tick` should be called next, if it should.
    pub fn next_tick(&self, now: Instant) -> Option<Instant> {
        let until = self.wait_until?;
        let left = until.saturating_duration_since(now);
        let fraction = Duration::from_nanos((left.as_nanos() % 1_000_000_000) as u64);
        Some(
            now + if fraction.is_zero() {
                Duration::from_secs(1).min(left)
            } else {
                fraction
            },
        )
    }

    fn seconds_left(&self, now: Instant) -> u64 {
        match self.wait_until {
            Some(until) => {
                let left = until.saturating_duration_since(now);
                left.as_secs() + u64::from(left.subsec_nanos() > 0)
            }
            None => 0,
        }
    }

    /// Whether the greeter is done (greetd will start the session).
    #[cfg(test)]
    pub fn started(&self) -> bool {
        self.auth().is_some_and(|a| a.stage == Stage::Started)
    }

    /// The connection to greetd is gone.
    #[cfg(test)]
    pub fn lost(&self) -> Option<&str> {
        self.lost.as_deref()
    }

    // ── what is shown ────────────────────────────────────────────────

    fn who(&self, a: &Auth) -> Who {
        match a.user.and_then(|i| self.users.get(i)) {
            Some(u) => Who {
                name: u.name.clone(),
                login: u.login.clone(),
                initials: u.initials.clone(),
                face: face(u),
                hue: u.hue,
            },
            None => {
                let u = users::named(&a.login);
                Who {
                    name: u.name,
                    login: u.login,
                    initials: u.initials,
                    face: String::new(),
                    hue: u.hue,
                }
            }
        }
    }

    pub fn shown(&self, now: Instant) -> Shown {
        let session_name = self
            .sessions
            .get(self.session)
            .map(|s| s.name.clone())
            .unwrap_or_default();
        let rows = (self.list_first..(self.list_first + ROWS).min(self.rows()))
            .map(|i| match self.users.get(i) {
                Some(u) => RowShown {
                    name: u.name.clone(),
                    login: u.login.clone(),
                    initials: u.initials.clone(),
                    face: face(u),
                    hue: u.hue,
                    other: false,
                },
                None => RowShown {
                    name: "Other user…".into(),
                    login: String::new(),
                    initials: String::new(),
                    face: String::new(),
                    hue: 0,
                    other: true,
                },
            })
            .collect();
        let mut s = Shown {
            view: "list",
            phase: "list",
            rows,
            first: self.list_first,
            row_sel: self.list_sel - self.list_first,
            more_above: self.list_first > 0,
            more_below: self.list_first + ROWS < self.rows(),
            who: Who::default(),
            prompt: String::new(),
            field: false,
            secret: false,
            dots: 0,
            typed: String::new(),
            notes: Vec::new(),
            message: String::new(),
            tone: "none",
            hint: "↑ ↓ choose · Enter continues · Tab for more".into(),
            focus: self.focus,
            menu: match self.menu {
                Menu::None => "none",
                Menu::Sessions { .. } => "sessions",
                Menu::Access { .. } => "access",
                Menu::Confirm { .. } => "confirm",
            },
            menu_sel: match self.menu {
                Menu::None => 0,
                Menu::Sessions { sel } | Menu::Access { sel } | Menu::Confirm { sel, .. } => sel,
            },
            confirm: match self.menu {
                Menu::Confirm { what, .. } => what,
                _ => Power::Off,
            },
            sessions: self.sessions.iter().map(|s| (s.name.clone(), s.kind.name())).collect(),
            session: self.session,
            session_name: session_name.clone(),
            can: self.can,
            failures: self.failures,
            wall_uid: self.wall_user.and_then(|i| self.users.get(i)).and_then(|u| u.uid),
        };
        match &self.view {
            View::List => {}
            View::Other => {
                s.view = "other";
                s.phase = "other";
                s.prompt = "User name".into();
                s.field = true;
                s.typed = String::from_utf8_lossy(self.field.bytes()).into_owned();
                s.hint = "Enter continues · Escape goes back".into();
            }
            View::Auth(a) => {
                s.view = "auth";
                s.who = self.who(a);
                s.notes = a
                    .notes
                    .iter()
                    .rev()
                    .take(NOTES)
                    .rev()
                    .map(|n| (n.error, n.text.clone()))
                    .collect();
                let waiting = self.waiting(now);
                s.phase = match (&a.prompt, a.stage, &a.line) {
                    (_, Stage::Starting, _) => "starting",
                    (_, Stage::Started, _) => "started",
                    (Some(_), _, _) if waiting => "backoff",
                    (Some(_), _, Line::None) => "prompt",
                    (Some(_), _, _) => "failed",
                    (None, _, _) if self.pending.is_some() => "waiting",
                    (None, _, _) => "idle",
                };
                if let Some(p) = &a.prompt {
                    s.prompt = p.text.clone();
                    s.field = true;
                    s.secret = p.secret;
                    if p.secret {
                        s.dots = self.field.chars();
                    } else {
                        s.typed = String::from_utf8_lossy(self.field.bytes()).into_owned();
                    }
                }
                let failed = |wrong: bool| if wrong { "Wrong password" } else { "Login failed" };
                let (message, tone) = match &a.line {
                    Line::None if self.pending.is_some() && a.prompt.is_none() => ("One moment…".to_owned(), "info"),
                    Line::None => (String::new(), "none"),
                    Line::Checking => ("Checking…".to_owned(), "info"),
                    Line::Failed { wrong_password } if waiting => (
                        format!("{}. Try again in {} s", failed(*wrong_password), self.seconds_left(now)),
                        "danger",
                    ),
                    Line::Failed { wrong_password } => (failed(*wrong_password).to_owned(), "danger"),
                    Line::Error(e) => (format!("Cannot log in: {e}"), "danger"),
                    Line::StartFailed(e) => (format!("Cannot start the session: {e}"), "danger"),
                    Line::Starting => (format!("Starting {session_name}…"), "info"),
                };
                s.message = message;
                s.tone = tone;
                s.hint = match (a.stage, &a.prompt) {
                    (Stage::Starting | Stage::Started, _) => String::new(),
                    (_, Some(p)) if p.secret => format!("Enter logs in · Escape: {BACK}"),
                    (_, Some(_)) => format!("Enter answers · Escape: {BACK}"),
                    (_, None) if self.pending.is_none() && !self.live => format!("Enter tries again · Escape: {BACK}"),
                    (_, None) => format!("Escape: {BACK}"),
                };
            }
        }
        if let Some(e) = &self.lost {
            s.message = format!("The login service is gone ({e})");
            s.tone = "danger";
            s.hint = String::new();
        }
        s
    }
}

/// A picture's path for the scene, or "".
fn face(u: &User) -> String {
    u.face
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// PAM's question as a label: `Password: ` is `Password`.
pub fn prompt_text(message: &str) -> String {
    let t = message.trim();
    let t = t.strip_suffix(':').unwrap_or(t).trim_end();
    if t.is_empty() {
        "Answer".to_owned()
    } else {
        t.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::{AuthKind as K, ErrorKind as E, Response as R};
    use std::path::PathBuf;

    fn user(login: &str, name: &str) -> User {
        User {
            login: login.into(),
            name: name.into(),
            initials: users::initials(name),
            face: None,
            hue: 1,
            uid: None,
        }
    }

    fn session(id: &str, name: &str) -> Session {
        Session {
            id: id.into(),
            name: name.into(),
            kind: sessions::Kind::Wayland,
            exec: vec![format!("start-{id}")],
            desktop_names: vec![],
            path: PathBuf::from(format!("/s/{id}.desktop")),
        }
    }

    fn people() -> Vec<User> {
        vec![user("alice", "Alice"), user("bob", "Bob"), user("carol", "Carol")]
    }

    fn places() -> Vec<Session> {
        vec![
            session("victi", "VictiDE"),
            session("plasma", "Plasma"),
            session("sway", "Sway"),
        ]
    }

    fn greeter(memory: Memory) -> (Greeter, Vec<Action>) {
        Greeter::new(people(), places(), Wrappers::default(), memory)
    }

    /// The orders in `actions`, as strings (never with secrets).
    fn orders(actions: &[Action]) -> Vec<String> {
        actions
            .iter()
            .filter_map(|a| match a {
                Action::Send(Order::Create(l)) => Some(format!("create {l}")),
                Action::Send(Order::Answer(Some(s))) => Some(format!("answer {}", String::from_utf8_lossy(s.bytes()))),
                Action::Send(Order::Answer(None)) => Some("ack".into()),
                Action::Send(Order::Start { cmd, env }) => Some(format!("start {} {}", cmd.join(" "), env.join(" "))),
                Action::Send(Order::Cancel) => Some("cancel".into()),
                _ => None,
            })
            .collect()
    }

    fn typed(g: &mut Greeter, text: &str, now: Instant) {
        for c in text.chars() {
            assert!(g.key(Key::Text(c.to_string()), now).is_empty());
        }
    }

    fn reply(g: &mut Greeter, r: R, now: Instant) -> Vec<String> {
        orders(&g.heard(Heard::Reply(r), now))
    }

    fn secret(text: &str) -> R {
        R::AuthMessage {
            auth_message_type: K::Secret,
            auth_message: text.into(),
        }
    }

    fn msg(kind: K, text: &str) -> R {
        R::AuthMessage {
            auth_message_type: kind,
            auth_message: text.into(),
        }
    }

    fn auth_error() -> R {
        R::Error {
            error_type: E::AuthError,
            description: "pam_authenticate: AUTH_ERR".into(),
        }
    }

    #[test]
    fn the_list_comes_first_and_enter_starts_a_login() {
        let now = Instant::now();
        let (mut g, actions) = greeter(Memory::default());
        assert!(actions.is_empty());
        let s = g.shown(now);
        assert_eq!((s.view, s.phase), ("list", "list"));
        assert_eq!(s.rows.len(), 4);
        assert!(s.rows[3].other);
        g.key(Key::Down, now);
        assert_eq!(g.shown(now).row_sel, 1);
        assert_eq!(orders(&g.key(Key::Enter, now)), ["create bob"]);
        let s = g.shown(now);
        assert_eq!((s.view, s.phase), ("auth", "waiting"));
        assert_eq!(s.who.name, "Bob");
        assert_eq!(reply(&mut g, secret("Password: "), now), Vec::<String>::new());
        let s = g.shown(now);
        assert_eq!((s.phase, s.prompt.as_str(), s.secret), ("prompt", "Password", true));
        typed(&mut g, "pässword", now);
        assert_eq!(g.shown(now).dots, 8);
        assert_eq!(g.shown(now).typed, "", "a secret is never shown as text");
        assert_eq!(orders(&g.key(Key::Enter, now)), ["answer pässword"]);
        assert_eq!(g.shown(now).dots, 0);
        assert_eq!(g.shown(now).message, "Checking…");
        // Keys while greetd has it do nothing.
        assert!(g.key(Key::Text("x".into()), now).is_empty());
        assert!(g.key(Key::Enter, now).is_empty());
        assert_eq!(
            reply(&mut g, R::Success, now),
            [
                "start start-victi XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=victi XDG_SESSION_DESKTOP=victi DESKTOP_SESSION=victi"
            ]
        );
        assert_eq!(g.shown(now).phase, "starting");
        assert_eq!(g.shown(now).message, "Starting VictiDE…");
        let done = g.heard(Heard::Reply(R::Success), now);
        assert!(matches!(done[..], [Action::Save, Action::Started]));
        assert!(g.started());
        assert_eq!(g.memory.last_user.as_deref(), Some("bob"));
        assert_eq!(g.memory.session_of("bob"), Some("victi"));
        assert!(g.key(Key::Escape, now).is_empty(), "nothing after the start");
    }

    #[test]
    fn the_last_user_is_picked_at_start_with_their_session() {
        let now = Instant::now();
        let mut memory = Memory::default();
        memory.started("carol", "sway");
        let (mut g, actions) = greeter(memory);
        assert_eq!(orders(&actions), ["create carol"]);
        assert_eq!(g.shown(now).session_name, "Sway");
        reply(&mut g, secret("Password:"), now);
        typed(&mut g, "x", now);
        g.key(Key::Enter, now);
        let start = reply(&mut g, R::Success, now);
        assert!(start[0].starts_with("start start-sway "), "{start:?}");
        // Someone else gets the default, not carol's.
        let (mut g, _) = greeter(Memory::default());
        g.key(Key::Enter, now);
        assert_eq!(g.shown(now).session_name, "VictiDE");
    }

    /// The usual way: started again, the last person's question is there
    /// with their last session; Escape (or the back button) goes to the list
    /// with them selected, from where another person or, on the bar,
    /// another session is chosen. The backdrop shows the wallpaper of the
    /// person last picked.
    #[test]
    fn the_last_login_comes_back_and_the_list_is_one_escape_away() {
        let now = Instant::now();
        let mut users = people();
        for (i, u) in users.iter_mut().enumerate() {
            u.uid = Some(1000 + i as u32);
        }
        let mut memory = Memory::default();
        memory.started("bob", "plasma");
        let (mut g, actions) = Greeter::new(users, places(), Wrappers::default(), memory);
        assert_eq!(orders(&actions), ["create bob"]);
        reply(&mut g, secret("Password:"), now);
        let s = g.shown(now);
        assert_eq!((s.view, s.phase, s.who.login.as_str()), ("auth", "prompt", "bob"));
        assert_eq!(s.session_name, "Plasma");
        assert_eq!(s.wall_uid, Some(1001));
        assert_eq!(s.hint, "Enter logs in · Escape: other users");
        // Something typed: the first Escape clears it, the second goes back.
        typed(&mut g, "abc", now);
        assert!(g.key(Key::Escape, now).is_empty());
        assert_eq!(g.shown(now).dots, 0);
        assert_eq!(orders(&g.key(Key::Escape, now)), ["cancel"]);
        let s = g.shown(now);
        assert_eq!((s.view, s.row_sel), ("list", 1));
        assert_eq!(s.wall_uid, Some(1001), "the wallpaper stays until another is picked");
        reply(&mut g, R::Success, now);
        g.key(Key::Down, now);
        assert_eq!(orders(&g.key(Key::Enter, now)), ["create carol"]);
        let s = g.shown(now);
        assert_eq!(s.wall_uid, Some(1002));
        assert_eq!(s.session_name, "VictiDE", "carol has no session of her own yet");
        // Someone typed in has no wallpaper of their own: the last one stays.
        g.ui(Ui::Back, now);
        reply(&mut g, R::Success, now);
        g.key(Key::End, now);
        g.key(Key::Enter, now);
        typed(&mut g, "zed", now);
        g.key(Key::Enter, now);
        assert_eq!(g.shown(now).wall_uid, Some(1002));
    }

    #[test]
    fn one_account_is_picked_at_once_and_none_asks_for_a_name() {
        let (_, actions) = Greeter::new(
            vec![user("solo", "Solo")],
            places(),
            Wrappers::default(),
            Memory::default(),
        );
        assert_eq!(orders(&actions), ["create solo"]);
        let (g, actions) = Greeter::new(vec![], places(), Wrappers::default(), Memory::default());
        assert!(actions.is_empty());
        assert_eq!(g.shown(Instant::now()).view, "other");
        // A remembered name that is not listed (typed last time) is listed.
        let mut memory = Memory::default();
        memory.started("ldapuser", "victi");
        let (g, actions) = Greeter::new(people(), places(), Wrappers::default(), memory);
        assert_eq!(orders(&actions), ["create ldapuser"]);
        assert_eq!(g.users().len(), 4);
    }

    #[test]
    fn a_wrong_password_says_so_and_starts_again() {
        let now = Instant::now();
        let (mut g, _) = greeter(Memory::default());
        g.key(Key::Enter, now);
        reply(&mut g, secret("Password: "), now);
        typed(&mut g, "wrong", now);
        g.key(Key::Enter, now);
        // greetd's failed conversation is cancelled, then a new one starts.
        assert_eq!(reply(&mut g, auth_error(), now), ["cancel"]);
        let s = g.shown(now);
        assert_eq!(
            (s.phase, s.message.as_str(), s.tone),
            ("waiting", "Wrong password", "danger")
        );
        assert_eq!(reply(&mut g, R::Success, now), ["create alice"]);
        assert_eq!(reply(&mut g, secret("Password: "), now), Vec::<String>::new());
        let s = g.shown(now);
        assert_eq!((s.phase, s.message.as_str()), ("failed", "Wrong password"));
        typed(&mut g, "right", now);
        assert_eq!(orders(&g.key(Key::Enter, now)), ["answer right"]);
        assert_eq!(g.shown(now).message, "Checking…");
    }

    /// greetd 0.10.3 answers the cancel of a failed conversation with an
    /// `error` (its session worker has exited, so the cancel cannot reach
    /// it; the conversation is gone all the same): the greeter begins the
    /// next one as after a `success`, and says nothing of it.
    #[test]
    fn a_cancel_greetd_could_not_deliver_still_starts_again() {
        let now = Instant::now();
        let (mut g, _) = greeter(Memory::default());
        g.key(Key::Enter, now);
        reply(&mut g, secret("Password: "), now);
        typed(&mut g, "wrong", now);
        g.key(Key::Enter, now);
        assert_eq!(reply(&mut g, auth_error(), now), ["cancel"]);
        let refused = R::Error {
            error_type: E::Error,
            description: "unable to send message: Connection refused (os error 111)".into(),
        };
        assert_eq!(reply(&mut g, refused, now), ["create alice"]);
        reply(&mut g, secret("Password: "), now);
        let s = g.shown(now);
        assert_eq!((s.phase, s.message.as_str()), ("failed", "Wrong password"));
        assert!(!s.message.contains("Connection"));
    }

    #[test]
    fn repeated_failures_back_off() {
        assert_eq!(wait_after(2), Duration::ZERO);
        assert_eq!(wait_after(3), Duration::from_secs(5));
        assert_eq!(wait_after(4), Duration::from_secs(10));
        assert_eq!(wait_after(50), Duration::from_secs(60));
        let start = Instant::now();
        let (mut g, _) = greeter(Memory::default());
        g.key(Key::Enter, start);
        for _ in 0..3 {
            reply(&mut g, secret("Password: "), start);
            typed(&mut g, "nope", start);
            g.key(Key::Enter, start);
            reply(&mut g, auth_error(), start);
            reply(&mut g, R::Success, start);
        }
        reply(&mut g, secret("Password: "), start);
        let s = g.shown(start);
        assert_eq!(s.phase, "backoff");
        assert_eq!(s.message, "Wrong password. Try again in 5 s");
        typed(&mut g, "next", start);
        assert!(g.key(Key::Enter, start).is_empty(), "Enter waits");
        let later = start + Duration::from_millis(2500);
        assert_eq!(g.next_tick(later), Some(later + Duration::from_millis(500)));
        assert!(g.tick(later));
        assert_eq!(g.shown(later).message, "Wrong password. Try again in 3 s");
        let done = start + Duration::from_secs(5);
        assert!(g.tick(done));
        assert_eq!(g.next_tick(done), None);
        // What was typed while waiting is kept and goes now.
        assert_eq!(orders(&g.key(Key::Enter, done)), ["answer next"]);
        reply(&mut g, R::Success, done);
        assert_eq!(g.shown(done).failures, 0, "a login resets the count");
    }

    #[test]
    fn every_shape_of_pam_conversation() {
        let now = Instant::now();
        let (mut g, _) = greeter(Memory::default());
        g.key(Key::Enter, now);
        // Info and error messages are shown and acknowledged at once.
        assert_eq!(reply(&mut g, msg(K::Info, "Welcome, alice"), now), ["ack"]);
        assert_eq!(
            reply(&mut g, msg(K::Error, "Your password expires in 3 days"), now),
            ["ack"]
        );
        assert_eq!(g.shown(now).phase, "waiting");
        reply(&mut g, secret("Password: "), now);
        let s = g.shown(now);
        assert_eq!(
            s.notes,
            [
                (false, "Welcome, alice".to_owned()),
                (true, "Your password expires in 3 days".to_owned())
            ]
        );
        typed(&mut g, "pw", now);
        assert_eq!(orders(&g.key(Key::Enter, now)), ["answer pw"]);
        // A second question, open this time: its text is shown.
        reply(&mut g, msg(K::Visible, "Verification code:"), now);
        let s = g.shown(now);
        assert_eq!((s.prompt.as_str(), s.secret), ("Verification code", false));
        typed(&mut g, "4242", now);
        assert_eq!(g.shown(now).typed, "4242");
        g.key(Key::Backspace, now);
        typed(&mut g, "3", now);
        // An empty open answer is allowed; this one is not empty.
        assert_eq!(orders(&g.key(Key::Enter, now)), ["answer 4243"]);
        // A wrong code: "Login failed", not "Wrong password".
        assert_eq!(reply(&mut g, auth_error(), now), ["cancel"]);
        assert_eq!(g.shown(now).message, "Login failed");
        reply(&mut g, R::Success, now);
        // The notes of the failed attempt stay until the next one says
        // something of its own, or is answered.
        assert_eq!(g.shown(now).notes.len(), 2);
        reply(&mut g, msg(K::Info, "Welcome, alice"), now);
        reply(&mut g, secret("Password: "), now);
        assert_eq!(g.shown(now).notes, [(false, "Welcome, alice".to_owned())]);
        typed(&mut g, "pw", now);
        g.key(Key::Enter, now);
        assert_eq!(g.shown(now).notes, [(false, "Welcome, alice".to_owned())]);
        // A secret question with nothing typed does not go.
        reply(&mut g, secret("New password:"), now);
        assert!(g.key(Key::Enter, now).is_empty());
        typed(&mut g, "n", now);
        assert_eq!(orders(&g.key(Key::Enter, now)), ["answer n"]);
        assert!(reply(&mut g, R::Success, now)[0].starts_with("start "));
    }

    #[test]
    fn an_error_without_an_answer_waits_for_enter() {
        let now = Instant::now();
        let (mut g, _) = greeter(Memory::default());
        g.key(Key::Enter, now);
        // PAM refuses at once (the account is locked): no loop.
        assert_eq!(reply(&mut g, msg(K::Error, "The account is locked"), now), ["ack"]);
        assert_eq!(reply(&mut g, auth_error(), now), ["cancel"]);
        assert_eq!(reply(&mut g, R::Success, now), Vec::<String>::new());
        let s = g.shown(now);
        assert_eq!(s.phase, "idle");
        assert_eq!(s.hint, "Enter tries again · Escape: other users");
        assert_eq!(s.notes, [(true, "The account is locked".to_owned())]);
        assert_eq!(orders(&g.key(Key::Enter, now)), ["create alice"]);
        // A greetd error is said, and waits too.
        let err = R::Error {
            error_type: E::Error,
            description: "unable to get user info".into(),
        };
        assert_eq!(reply(&mut g, err, now), ["cancel"]);
        reply(&mut g, R::Success, now);
        assert_eq!(g.shown(now).message, "Cannot log in: unable to get user info");
        // Escape goes back without another cancel (none is open).
        assert!(orders(&g.key(Key::Escape, now)).is_empty());
        assert_eq!(g.shown(now).view, "list");
    }

    #[test]
    fn escape_clears_then_goes_back_and_cancels() {
        let now = Instant::now();
        let (mut g, _) = greeter(Memory::default());
        g.key(Key::Down, now);
        g.key(Key::Enter, now);
        reply(&mut g, secret("Password: "), now);
        typed(&mut g, "abc", now);
        assert!(g.key(Key::Escape, now).is_empty());
        assert_eq!(g.shown(now).dots, 0);
        assert_eq!(g.shown(now).view, "auth");
        assert_eq!(orders(&g.key(Key::Escape, now)), ["cancel"]);
        let s = g.shown(now);
        assert_eq!((s.view, s.row_sel), ("list", 1), "back on bob");
        // Picking someone while the cancel is out: done once it is answered.
        g.key(Key::Up, now);
        assert!(orders(&g.key(Key::Enter, now)).is_empty());
        assert_eq!(g.shown(now).who.login, "alice");
        assert_eq!(reply(&mut g, R::Success, now), ["create alice"]);
        // Escape while greetd thinks: remembered, done when it answers.
        reply(&mut g, secret("Password: "), now);
        typed(&mut g, "pw", now);
        g.key(Key::Enter, now);
        assert!(orders(&g.key(Key::Escape, now)).is_empty());
        assert_eq!(g.shown(now).view, "list");
        assert_eq!(
            reply(&mut g, R::Success, now),
            ["cancel"],
            "a success that came too late is cancelled"
        );
        assert!(reply(&mut g, R::Success, now).is_empty());
        assert!(!g.started());
    }

    #[test]
    fn another_user_by_name() {
        let now = Instant::now();
        let (mut g, _) = greeter(Memory::default());
        g.key(Key::End, now);
        assert!(g.shown(now).rows[g.shown(now).row_sel].other);
        g.key(Key::Enter, now);
        let s = g.shown(now);
        assert_eq!((s.view, s.prompt.as_str()), ("other", "User name"));
        assert!(g.key(Key::Enter, now).is_empty(), "nothing typed");
        typed(&mut g, "dave", now);
        assert_eq!(g.shown(now).typed, "dave");
        g.key(Key::Escape, now);
        assert_eq!(g.shown(now).view, "list");
        g.key(Key::Enter, now);
        assert_eq!(g.shown(now).typed, "", "the name went with Escape");
        typed(&mut g, " dave ", now);
        assert_eq!(orders(&g.key(Key::Enter, now)), ["create dave"]);
        let s = g.shown(now);
        assert_eq!((s.who.name.as_str(), s.who.initials.as_str()), ("dave", "D"));
        // A listed name typed in is that user.
        g.key(Key::Escape, now);
        reply(&mut g, R::Success, now);
        g.key(Key::End, now);
        g.key(Key::Enter, now);
        typed(&mut g, "bob", now);
        g.key(Key::Enter, now);
        assert_eq!(g.shown(now).who.name, "Bob");
    }

    #[test]
    fn the_list_scrolls_and_jumps_by_letter() {
        let now = Instant::now();
        let many: Vec<User> = (0..8)
            .map(|i| user(&format!("u{i}"), &format!("{} user", (b'a' + i) as char)))
            .collect();
        let (mut g, _) = Greeter::new(many, places(), Wrappers::default(), Memory::default());
        let s = g.shown(now);
        assert_eq!(s.rows.len(), ROWS);
        assert!(!s.more_above && s.more_below);
        for _ in 0..6 {
            g.key(Key::Down, now);
        }
        let s = g.shown(now);
        assert_eq!(s.rows[s.row_sel].name, "g user");
        assert!(s.more_above && s.more_below);
        g.key(Key::End, now);
        let s = g.shown(now);
        assert!(s.rows[s.row_sel].other && !s.more_below);
        g.key(Key::Text("c".into()), now);
        let s = g.shown(now);
        assert_eq!(s.rows[s.row_sel].name, "c user");
        g.key(Key::Home, now);
        assert_eq!(g.shown(now).row_sel, 0);
    }

    #[test]
    fn choosing_a_session() {
        let now = Instant::now();
        let (mut g, _) = greeter(Memory::default());
        g.key(Key::Enter, now);
        reply(&mut g, secret("Password: "), now);
        typed(&mut g, "pw", now);
        g.key(Key::Tab, now);
        assert_eq!(g.shown(now).focus, Focus::Session);
        // Typing on the bar does not reach the field.
        g.key(Key::Text("q".into()), now);
        g.key(Key::Enter, now);
        let s = g.shown(now);
        assert_eq!((s.menu, s.menu_sel), ("sessions", 0));
        g.key(Key::Down, now);
        g.key(Key::Down, now);
        g.key(Key::Down, now);
        assert_eq!(g.shown(now).menu_sel, 2);
        g.key(Key::Enter, now);
        let s = g.shown(now);
        assert_eq!((s.menu, s.session_name.as_str()), ("none", "Sway"));
        g.key(Key::Escape, now);
        assert_eq!(g.shown(now).focus, Focus::Main);
        assert_eq!(g.shown(now).dots, 2);
        g.key(Key::Enter, now);
        let start = reply(&mut g, R::Success, now);
        assert!(start[0].starts_with("start start-sway"), "{start:?}");
        g.heard(Heard::Reply(R::Success), now);
        assert_eq!(g.memory.session_of("alice"), Some("sway"));
        // By pointer: the button opens the menu, a row chooses.
        let (mut g, _) = greeter(Memory::default());
        g.ui(Ui::Bar(Focus::Session), now);
        assert_eq!(g.shown(now).menu, "sessions");
        g.ui(Ui::MenuRow(1), now);
        assert_eq!(g.shown(now).session_name, "Plasma");
        g.ui(Ui::Bar(Focus::Session), now);
        g.ui(Ui::Dismiss, now);
        assert_eq!(g.shown(now).menu, "none");
    }

    #[test]
    fn the_focus_goes_round_what_there_is() {
        let now = Instant::now();
        let (mut g, _) = greeter(Memory::default());
        let mut seen = vec![g.shown(now).focus];
        for _ in 0..3 {
            g.key(Key::Tab, now);
            seen.push(g.shown(now).focus);
        }
        assert_eq!(seen, [Focus::Main, Focus::Session, Focus::Access, Focus::Main]);
        g.set_power([true, false, true]);
        g.set_layouts(true);
        let mut seen = Vec::new();
        for _ in 0..6 {
            g.key(Key::Tab, now);
            seen.push(g.shown(now).focus);
        }
        assert_eq!(
            seen,
            [
                Focus::Session,
                Focus::Layout,
                Focus::Access,
                Focus::Suspend,
                Focus::PowerOff,
                Focus::Main
            ]
        );
        g.key(Key::BackTab, now);
        assert_eq!(g.shown(now).focus, Focus::PowerOff);
        g.key(Key::Left, now);
        assert_eq!(g.shown(now).focus, Focus::Suspend);
        g.key(Key::Right, now);
        g.key(Key::Right, now);
        assert_eq!(g.shown(now).focus, Focus::PowerOff, "stops at the end");
        g.key(Key::Up, now);
        assert_eq!(g.shown(now).focus, Focus::Main);
        g.key(Key::BackTab, now);
        g.key(Key::BackTab, now);
        g.key(Key::BackTab, now);
        assert_eq!(g.shown(now).focus, Focus::Access);
        g.key(Key::Left, now);
        assert!(matches!(g.key(Key::Enter, now)[..], [Action::NextLayout]));
        // A power button that goes away takes the focus with it.
        g.key(Key::Tab, now);
        g.key(Key::Tab, now);
        assert_eq!(g.shown(now).focus, Focus::Suspend);
        g.set_power([false, false, false]);
        assert_eq!(g.shown(now).focus, Focus::Main);
    }

    #[test]
    fn power_asks_first() {
        let now = Instant::now();
        let (mut g, _) = greeter(Memory::default());
        g.set_power([true, true, true]);
        g.key(Key::BackTab, now);
        assert_eq!(g.shown(now).focus, Focus::PowerOff);
        assert!(g.key(Key::Enter, now).is_empty());
        let s = g.shown(now);
        assert_eq!((s.menu, s.confirm, s.menu_sel), ("confirm", Power::Off, 1));
        assert!(g.key(Key::Escape, now).is_empty());
        assert_eq!(g.shown(now).menu, "none");
        g.key(Key::Enter, now);
        g.key(Key::Left, now);
        assert_eq!(g.shown(now).menu_sel, 0);
        assert!(g.key(Key::Enter, now).is_empty(), "Cancel does nothing");
        g.key(Key::Enter, now);
        assert!(matches!(g.key(Key::Enter, now)[..], [Action::Power(Power::Off)]));
        g.key(Key::Left, now);
        g.key(Key::Text(" ".into()), now);
        assert_eq!(g.shown(now).confirm, Power::Reboot);
        assert!(matches!(
            g.ui(Ui::Confirm(true), now)[..],
            [Action::Power(Power::Reboot)]
        ));
        g.ui(Ui::Bar(Focus::Suspend), now);
        assert!(g.ui(Ui::Confirm(false), now).is_empty());
        // A button logind does not allow cannot be pressed.
        g.set_power([false, true, true]);
        g.ui(Ui::Bar(Focus::Suspend), now);
        assert_eq!(g.shown(now).menu, "none");
    }

    #[test]
    fn accessibility_from_the_keyboard() {
        let now = Instant::now();
        let (mut g, _) = greeter(Memory::default());
        g.key(Key::Tab, now);
        g.key(Key::Tab, now);
        assert_eq!(g.shown(now).focus, Focus::Access);
        g.key(Key::Enter, now);
        assert_eq!(g.shown(now).menu, "access");
        let actions = g.key(Key::Enter, now);
        assert!(matches!(actions[..], [Action::Access(0), Action::Save]));
        g.toggle_access(0, g.access());
        assert_eq!(g.access().high_contrast, Some(true));
        g.key(Key::Down, now);
        assert!(matches!(g.key(Key::Enter, now)[..], [Action::Access(1), Action::Save]));
        g.key(Key::Down, now);
        g.key(Key::Down, now);
        g.key(Key::Down, now);
        assert_eq!(g.shown(now).menu_sel, ACCESS_ROWS - 1);
        assert!(matches!(
            g.key(Key::Text(" ".into()), now)[..],
            [Action::Access(3), Action::Save]
        ));
        g.toggle_access(3, g.access());
        assert_eq!(g.access().light, Some(true));
        g.toggle_access(0, g.access());
        assert_eq!(g.access().high_contrast, Some(false));
        // A press on a row is the same.
        assert!(matches!(
            g.ui(Ui::MenuRow(2), now)[..],
            [Action::Access(2), Action::Save]
        ));
        g.key(Key::Escape, now);
        assert_eq!(g.shown(now).menu, "none");
    }

    #[test]
    fn presses_do_what_keys_do() {
        let now = Instant::now();
        let (mut g, _) = greeter(Memory::default());
        assert_eq!(orders(&g.ui(Ui::Row(2), now)), ["create carol"]);
        reply(&mut g, secret("Password: "), now);
        g.key(Key::Tab, now);
        g.ui(Ui::Field, now);
        assert_eq!(g.shown(now).focus, Focus::Main);
        assert_eq!(orders(&g.ui(Ui::Back, now)), ["cancel"]);
        assert_eq!(g.shown(now).view, "list");
        reply(&mut g, R::Success, now);
        g.ui(Ui::Row(3), now);
        assert_eq!(g.shown(now).view, "other");
        g.ui(Ui::Back, now);
        assert_eq!(g.shown(now).view, "list");
        // A press elsewhere while a menu is open closes it and does nothing else.
        g.ui(Ui::Bar(Focus::Access), now);
        assert!(g.ui(Ui::Row(0), now).is_empty());
        assert_eq!(g.shown(now).menu, "none");
    }

    #[test]
    fn a_start_that_fails_is_said() {
        let now = Instant::now();
        let (mut g, _) = greeter(Memory::default());
        g.key(Key::Enter, now);
        reply(&mut g, secret("Password: "), now);
        typed(&mut g, "pw", now);
        g.key(Key::Enter, now);
        reply(&mut g, R::Success, now);
        let err = R::Error {
            error_type: E::Error,
            description: "session is not ready".into(),
        };
        assert_eq!(reply(&mut g, err, now), ["cancel"]);
        assert_eq!(g.shown(now).message, "Cannot start the session: session is not ready");
        reply(&mut g, R::Success, now);
        assert_eq!(orders(&g.key(Key::Enter, now)), ["create alice"]);
    }

    #[test]
    fn losing_greetd_is_said() {
        let now = Instant::now();
        let (mut g, _) = greeter(Memory::default());
        g.key(Key::Enter, now);
        g.heard(Heard::Broken("connection reset".into()), now);
        assert!(g.lost().is_some());
        assert!(g.shown(now).message.contains("connection reset"));
        assert!(g.key(Key::Escape, now).is_empty() || g.shown(now).view == "auth");
        assert!(orders(&g.ui(Ui::Row(1), now)).is_empty());
    }

    #[test]
    fn nothing_typed_is_in_debug_output() {
        let now = Instant::now();
        let (mut g, _) = greeter(Memory::default());
        g.key(Key::Enter, now);
        reply(&mut g, secret("Password: "), now);
        typed(&mut g, "hunter2", now);
        assert!(!format!("{:?}", g.shown(now)).contains("hunter2"));
        let actions = g.key(Key::Enter, now);
        assert!(!format!("{actions:?}").contains("hunter2"));
        assert_eq!(format!("{:?}", Key::Text("hunter2".into())), "Text(..)");
    }

    #[test]
    fn prompts_become_labels() {
        assert_eq!(prompt_text("Password: "), "Password");
        assert_eq!(prompt_text("(current) UNIX password:"), "(current) UNIX password");
        assert_eq!(prompt_text("  "), "Answer");
        assert_eq!(prompt_text("PIN"), "PIN");
    }
}
