//! A sound server for tests: PulseAudio's native protocol on a socket, with
//! one output ("victi_test", "Speakers"), its monitor and one microphone
//! ("victi_mic"), their levels and mutes, and the events a client subscribes
//! to. Nothing else: no sound is played or recorded, no device of the
//! machine is looked at, no module is loaded. The end-to-end tests run it
//! instead of a real sound server, so they never start anything that looks
//! for the machine's sound cards, cameras or Bluetooth.
//!
//!     fake-pulse SOCKET CONTROL
//!
//! SOCKET is where clients connect (`$PULSE_RUNTIME_PATH/native`); CONTROL a
//! second socket for the test, which takes one line and answers one line,
//! in `pactl`'s words for what the tests ask:
//!
//!     get-default-sink | get-default-source
//!     get-sink-volume @DEFAULT_SINK@ | get-source-volume @DEFAULT_SOURCE@
//!     set-sink-volume @DEFAULT_SINK@ 62% | set-source-volume @DEFAULT_SOURCE@ 40%
//!     get-sink-mute @DEFAULT_SINK@ | get-source-mute @DEFAULT_SOURCE@
//!     set-sink-mute @DEFAULT_SINK@ 1|0|toggle | set-source-mute …
//!     set-default-sink NAME | set-default-source NAME
//!     load-module … (says OK and does nothing: both devices are always there)
//!     clients (how many are connected) | auth-refused (how many were refused)
//!
//! As PipeWire does, a client's cookie must be 256 bytes long (any bytes):
//! one that sends another length is refused, which is how a client that
//! sends an empty cookie is caught.

use std::ffi::CString;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Arc, Mutex};

use pulseaudio::protocol::{
    self, ChannelVolume, Command, PulseError, SinkInfo, SourceInfo, SubscriptionEvent, SubscriptionEventFacility,
    SubscriptionEventType, SubscriptionMask, Volume,
};

const SINK: u32 = 1;
const MONITOR: u32 = 2;
const MIC: u32 = 3;

struct Device {
    volume: f64,
    muted: bool,
}

struct State {
    sink: Device,
    mic: Device,
    default_sink: String,
    default_source: String,
    clients: usize,
    refused: usize,
    /// Every subscribed connection: its mask and a writer.
    subscribers: Vec<(SubscriptionMask, Arc<Mutex<UnixStream>>)>,
}

type Shared = Arc<Mutex<State>>;

fn spec() -> protocol::SampleSpec {
    protocol::SampleSpec {
        format: protocol::SampleFormat::S16Le,
        channels: 2,
        sample_rate: 48000,
    }
}

fn cvolume(v: f64) -> ChannelVolume {
    let mut c = ChannelVolume::empty();
    let raw = Volume::from_u32_clamped((v * Volume::NORM.as_u32() as f64).round() as u32);
    c.push(raw);
    c.push(raw);
    c
}

fn level(c: &ChannelVolume) -> f64 {
    let chans = c.channels();
    if chans.is_empty() {
        return 0.0;
    }
    let sum: f64 = chans.iter().map(|v| v.as_u32() as f64).sum();
    sum / chans.len() as f64 / Volume::NORM.as_u32() as f64
}

fn sink_info(s: &State) -> SinkInfo {
    let mut sink = SinkInfo::new_dummy(SINK);
    sink.name = CString::new("victi_test").unwrap();
    sink.description = Some(CString::new("Speakers").unwrap());
    sink.sample_spec = spec();
    sink.channel_map = protocol::ChannelMap::stereo();
    sink.cvolume = cvolume(s.sink.volume);
    sink.muted = s.sink.muted;
    sink.monitor_source_index = Some(MONITOR);
    sink.monitor_source_name = Some(CString::new("victi_test.monitor").unwrap());
    sink
}

fn source_infos(s: &State) -> Vec<SourceInfo> {
    let source = |index: u32, name: &str, description: &str, of: Option<u32>, d: Option<&Device>| SourceInfo {
        index,
        name: CString::new(name).unwrap(),
        description: Some(CString::new(description).unwrap()),
        sample_spec: spec(),
        channel_map: protocol::ChannelMap::stereo(),
        cvolume: cvolume(d.map(|d| d.volume).unwrap_or(1.0)),
        muted: d.map(|d| d.muted).unwrap_or(false),
        monitor_of_sink_index: of,
        ..Default::default()
    };
    vec![
        source(MONITOR, "victi_test.monitor", "Monitor of Speakers", Some(SINK), None),
        source(MIC, "victi_mic", "Microphone", None, Some(&s.mic)),
    ]
}

fn server_info(s: &State) -> protocol::ServerInfo {
    protocol::ServerInfo {
        server_name: Some(CString::new("fake-pulse").unwrap()),
        server_version: Some(CString::new("15.0.0").unwrap()),
        default_sink_name: Some(CString::new(s.default_sink.as_str()).unwrap()),
        default_source_name: Some(CString::new(s.default_source.as_str()).unwrap()),
        sample_spec: spec(),
        channel_map: protocol::ChannelMap::stereo(),
        ..Default::default()
    }
}

/// Tells every subscriber whose mask covers it that something changed.
fn announce(state: &Shared, facility: SubscriptionEventFacility, index: u32) {
    let mask = match facility {
        SubscriptionEventFacility::Sink => SubscriptionMask::SINK,
        SubscriptionEventFacility::Source => SubscriptionMask::SOURCE,
        _ => SubscriptionMask::SERVER,
    };
    let event = Command::SubscribeEvent(SubscriptionEvent {
        event_facility: facility,
        event_type: SubscriptionEventType::Changed,
        index: Some(index),
    });
    let mut s = state.lock().unwrap();
    s.subscribers.retain(|(m, w)| {
        if !m.contains(mask) {
            return true;
        }
        let mut w = w.lock().unwrap();
        protocol::write_command_message(&mut *w, u32::MAX, &event, protocol::MAX_VERSION).is_ok()
    });
}

fn is_sink(index: Option<u32>, name: &Option<CString>, s: &State) -> bool {
    index == Some(SINK)
        || name
            .as_ref()
            .and_then(|n| n.to_str().ok())
            .is_some_and(|n| n == "victi_test" || (n == "@DEFAULT_SINK@" && s.default_sink == "victi_test"))
}

fn is_mic(index: Option<u32>, name: &Option<CString>, s: &State) -> bool {
    index == Some(MIC)
        || name
            .as_ref()
            .and_then(|n| n.to_str().ok())
            .is_some_and(|n| n == "victi_mic" || (n == "@DEFAULT_SOURCE@" && s.default_source == "victi_mic"))
}

fn serve(conn: UnixStream, state: Shared) {
    let v = protocol::MAX_VERSION;
    let writer = Arc::new(Mutex::new(conn.try_clone().unwrap()));
    let mut r = BufReader::new(conn);
    let mut version = v;
    let mut next_channel = 0u32;
    loop {
        // A memblock (a playback stream's sound) is read and dropped; a
        // command is answered.
        let Ok(desc) = protocol::read_descriptor(&mut r) else {
            break;
        };
        let mut body = vec![0; desc.length as usize];
        if r.read_exact(&mut body).is_err() {
            break;
        }
        if desc.channel != u32::MAX {
            continue;
        }
        let Ok((seq, cmd)) = Command::read_tag_prefixed(&mut std::io::Cursor::new(&body), version) else {
            break;
        };
        let mut w = writer.lock().unwrap();
        let w = &mut *w;
        let error = |w: &mut UnixStream, e: PulseError| protocol::write_error(w, seq, &e);
        let sent = match cmd {
            Command::Auth(a) => {
                if a.cookie.len() != 256 {
                    state.lock().unwrap().refused += 1;
                    let _ = error(w, PulseError::AccessDenied);
                    break;
                }
                version = v.min(a.version);
                protocol::write_reply_message(
                    w,
                    seq,
                    &protocol::AuthReply {
                        version,
                        ..Default::default()
                    },
                    version,
                )
            }
            Command::SetClientName(_) => {
                protocol::write_reply_message(w, seq, &protocol::SetClientNameReply { client_id: 1 }, version)
            }
            Command::GetServerInfo => {
                let info = server_info(&state.lock().unwrap());
                protocol::write_reply_message(w, seq, &info, version)
            }
            Command::GetSinkInfoList => {
                let list = vec![sink_info(&state.lock().unwrap())];
                protocol::write_reply_message(w, seq, &list, version)
            }
            Command::GetSinkInfo(q) => {
                let s = state.lock().unwrap();
                if is_sink(q.index, &q.name, &s) {
                    let info = sink_info(&s);
                    drop(s);
                    protocol::write_reply_message(w, seq, &info, version)
                } else {
                    drop(s);
                    error(w, PulseError::NoEntity)
                }
            }
            Command::GetSourceInfoList => {
                let list = source_infos(&state.lock().unwrap());
                protocol::write_reply_message(w, seq, &list, version)
            }
            Command::GetSourceInfo(q) => {
                let s = state.lock().unwrap();
                let found = source_infos(&s).into_iter().find(|i| {
                    Some(i.index) == q.index
                        || q.name.as_ref().is_some_and(|n| *n == i.name)
                        || is_mic(q.index, &q.name, &s) && i.index == MIC
                });
                drop(s);
                match found {
                    Some(info) => protocol::write_reply_message(w, seq, &info, version),
                    None => error(w, PulseError::NoEntity),
                }
            }
            Command::GetSinkInputInfoList => {
                protocol::write_reply_message(w, seq, &Vec::<protocol::SinkInputInfo>::new(), version)
            }
            Command::GetSourceOutputInfoList => {
                protocol::write_reply_message(w, seq, &Vec::<protocol::SourceOutputInfo>::new(), version)
            }
            Command::GetClientInfoList => {
                protocol::write_reply_message(w, seq, &Vec::<protocol::ClientInfo>::new(), version)
            }
            Command::GetCardInfoList => {
                protocol::write_reply_message(w, seq, &Vec::<protocol::CardInfo>::new(), version)
            }
            Command::GetModuleInfoList => {
                protocol::write_reply_message(w, seq, &Vec::<protocol::ModuleInfo>::new(), version)
            }
            Command::LookupSink(name) => {
                let s = state.lock().unwrap();
                if is_sink(None, &Some(name), &s) {
                    drop(s);
                    protocol::write_reply_message(w, seq, &protocol::LookupReply(SINK), version)
                } else {
                    drop(s);
                    error(w, PulseError::NoEntity)
                }
            }
            Command::LookupSource(name) => {
                let s = state.lock().unwrap();
                let index = match name.to_str().unwrap_or("") {
                    "victi_test.monitor" => Some(MONITOR),
                    n if n == "victi_mic" || (n == "@DEFAULT_SOURCE@" && s.default_source == "victi_mic") => Some(MIC),
                    _ => None,
                };
                drop(s);
                match index {
                    Some(i) => protocol::write_reply_message(w, seq, &protocol::LookupReply(i), version),
                    None => error(w, PulseError::NoEntity),
                }
            }
            Command::Subscribe(mask) => {
                let sent = protocol::write_ack_message(w, seq);
                state.lock().unwrap().subscribers.push((mask, writer.clone()));
                sent
            }
            Command::SetSinkVolume(p) | Command::SetSourceVolume(p) => {
                let mut s = state.lock().unwrap();
                let (facility, index) = if is_sink(p.device_index, &p.device_name, &s) {
                    s.sink.volume = level(&p.volume);
                    (SubscriptionEventFacility::Sink, SINK)
                } else if is_mic(p.device_index, &p.device_name, &s) {
                    s.mic.volume = level(&p.volume);
                    (SubscriptionEventFacility::Source, MIC)
                } else {
                    drop(s);
                    let _ = error(w, PulseError::NoEntity);
                    continue;
                };
                drop(s);
                let sent = protocol::write_ack_message(w, seq);
                announce(&state, facility, index);
                sent
            }
            Command::SetSinkMute(p) | Command::SetSourceMute(p) => {
                let mut s = state.lock().unwrap();
                let (facility, index) = if is_sink(p.device_index, &p.device_name, &s) {
                    s.sink.muted = p.mute;
                    (SubscriptionEventFacility::Sink, SINK)
                } else if is_mic(p.device_index, &p.device_name, &s) {
                    s.mic.muted = p.mute;
                    (SubscriptionEventFacility::Source, MIC)
                } else {
                    drop(s);
                    let _ = error(w, PulseError::NoEntity);
                    continue;
                };
                drop(s);
                let sent = protocol::write_ack_message(w, seq);
                announce(&state, facility, index);
                sent
            }
            Command::SetDefaultSink(name) | Command::SetDefaultSource(name) => {
                let sent = protocol::write_ack_message(w, seq);
                let _ = name;
                sent
            }
            Command::CreateRecordStream(p) => {
                // A stream that never says anything: a silent source.
                next_channel += 1;
                protocol::write_reply_message(
                    w,
                    seq,
                    &protocol::CreateRecordStreamReply {
                        channel: next_channel,
                        stream_index: 100 + next_channel,
                        sample_spec: p.sample_spec,
                        channel_map: p.channel_map,
                        sink_index: SINK,
                        ..Default::default()
                    },
                    version,
                )
            }
            Command::CreatePlaybackStream(p) => {
                next_channel += 1;
                protocol::write_reply_message(
                    w,
                    seq,
                    &protocol::CreatePlaybackStreamReply {
                        channel: next_channel,
                        stream_index: 200 + next_channel,
                        sample_spec: p.sample_spec,
                        channel_map: p.channel_map,
                        sink_index: SINK,
                        ..Default::default()
                    },
                    version,
                )
            }
            _ => protocol::write_ack_message(w, seq),
        };
        if sent.is_err() {
            break;
        }
    }
    let mut s = state.lock().unwrap();
    s.clients -= 1;
    s.subscribers.retain(|(_, w)| !Arc::ptr_eq(w, &writer));
}

fn percent(v: f64) -> String {
    let raw = (v * Volume::NORM.as_u32() as f64).round() as u32;
    let p = (v * 100.0).round() as i64;
    format!("Volume: front-left: {raw} / {p:>3}% / 0.00 dB,   front-right: {raw} / {p:>3}% / 0.00 dB")
}

fn control(line: &str, state: &Shared) -> String {
    let words: Vec<&str> = line.split_whitespace().collect();
    let target = |s: &State, sink: bool| -> bool {
        let name = words.get(1).copied().unwrap_or("");
        if sink {
            name == "@DEFAULT_SINK@" && s.default_sink == "victi_test" || name == "victi_test" || name == "1"
        } else {
            name == "@DEFAULT_SOURCE@" && s.default_source == "victi_mic" || name == "victi_mic" || name == "3"
        }
    };
    let mut s = state.lock().unwrap();
    match words.first().copied().unwrap_or("") {
        "get-default-sink" => s.default_sink.clone(),
        "get-default-source" => s.default_source.clone(),
        "clients" => s.clients.to_string(),
        "auth-refused" => s.refused.to_string(),
        "load-module" => "OK".into(),
        "set-default-sink" => {
            s.default_sink = words.get(1).unwrap_or(&"victi_test").to_string();
            drop(s);
            announce(state, SubscriptionEventFacility::Server, 0);
            "OK".into()
        }
        "set-default-source" => {
            s.default_source = words.get(1).unwrap_or(&"victi_mic").to_string();
            drop(s);
            announce(state, SubscriptionEventFacility::Server, 0);
            "OK".into()
        }
        w @ ("get-sink-volume" | "get-source-volume") => {
            let sink = w == "get-sink-volume";
            if !target(&s, sink) {
                return "Failed: No such entity".into();
            }
            percent(if sink { s.sink.volume } else { s.mic.volume })
        }
        w @ ("get-sink-mute" | "get-source-mute") => {
            let sink = w == "get-sink-mute";
            if !target(&s, sink) {
                return "Failed: No such entity".into();
            }
            let m = if sink { s.sink.muted } else { s.mic.muted };
            format!("Mute: {}", if m { "yes" } else { "no" })
        }
        w @ ("set-sink-volume" | "set-source-volume") => {
            let sink = w == "set-sink-volume";
            if !target(&s, sink) {
                return "Failed: No such entity".into();
            }
            let arg = words.get(2).copied().unwrap_or("");
            let d = if sink { &mut s.sink } else { &mut s.mic };
            let (rel, num) = match arg.chars().next() {
                Some('+') => (1.0, &arg[1..]),
                Some('-') => (-1.0, &arg[1..]),
                _ => (0.0, arg),
            };
            let Ok(n) = num.trim_end_matches('%').parse::<f64>() else {
                return "Failed: Invalid argument".into();
            };
            let n = if num.ends_with('%') {
                n / 100.0
            } else {
                n / Volume::NORM.as_u32() as f64
            };
            d.volume = if rel == 0.0 { n } else { (d.volume + rel * n).max(0.0) };
            drop(s);
            let (f, i) = if sink {
                (SubscriptionEventFacility::Sink, SINK)
            } else {
                (SubscriptionEventFacility::Source, MIC)
            };
            announce(state, f, i);
            "OK".into()
        }
        w @ ("set-sink-mute" | "set-source-mute") => {
            let sink = w == "set-sink-mute";
            if !target(&s, sink) {
                return "Failed: No such entity".into();
            }
            let d = if sink { &mut s.sink } else { &mut s.mic };
            d.muted = match words.get(2).copied().unwrap_or("") {
                "1" | "yes" | "true" => true,
                "0" | "no" | "false" => false,
                "toggle" => !d.muted,
                _ => return "Failed: Invalid argument".into(),
            };
            drop(s);
            let (f, i) = if sink {
                (SubscriptionEventFacility::Sink, SINK)
            } else {
                (SubscriptionEventFacility::Source, MIC)
            };
            announce(state, f, i);
            "OK".into()
        }
        other => format!("Failed: unknown order {other:?}"),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("usage: fake-pulse SOCKET CONTROL");
        std::process::exit(2);
    }
    let _ = std::fs::remove_file(&args[1]);
    let _ = std::fs::remove_file(&args[2]);
    if let Some(dir) = std::path::Path::new(&args[1]).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let clients = UnixListener::bind(&args[1]).expect("the sound socket");
    let orders = UnixListener::bind(&args[2]).expect("the control socket");
    let state: Shared = Arc::new(Mutex::new(State {
        sink: Device {
            volume: 0.62,
            muted: false,
        },
        mic: Device {
            volume: 1.0,
            muted: false,
        },
        default_sink: "victi_test".into(),
        default_source: "victi_mic".into(),
        clients: 0,
        refused: 0,
        subscribers: Vec::new(),
    }));
    let st = state.clone();
    std::thread::spawn(move || {
        for conn in orders.incoming() {
            let Ok(conn) = conn else { continue };
            let st = st.clone();
            std::thread::spawn(move || {
                let mut w = conn.try_clone().unwrap();
                for line in BufReader::new(conn).lines() {
                    let Ok(line) = line else { break };
                    let answer = control(&line, &st);
                    if writeln!(w, "{answer}").is_err() {
                        break;
                    }
                }
            });
        }
    });
    println!("ready");
    for conn in clients.incoming() {
        let Ok(conn) = conn else { continue };
        state.lock().unwrap().clients += 1;
        let st = state.clone();
        std::thread::spawn(move || serve(conn, st));
    }
}
