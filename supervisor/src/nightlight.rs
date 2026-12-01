//! The night light's arithmetic: what colour temperature the screen has at a
//! given moment, when to look again, and the gamma ramps for a temperature.
//! Nothing here talks to the compositor (that is `wl::gamma`), so all of it
//! is tested with clocks made up for the purpose.
//!
//! # The schedule
//!
//! `[night_light]` of shell.toml: `schedule = "times"` warms the screen from
//! `from` to `to` every day on the local clock; `"manual"` keeps it warm
//! while `enabled`. Each of the two times is where a fade *begins*: the
//! evening fade from 6500 K down to `temperature`, the morning fade back,
//! each over `transition` minutes (linear in kelvin). A fade never lasts
//! longer than the part of the day it begins (a night from 23:00 to 23:10
//! with a 20-minute transition fades over 10 minutes), so each fade ends
//! where the next one starts and the temperature never jumps.
//!
//! # Local time
//!
//! The times are wall-clock times of the local time zone. The edges are
//! found as instants (seconds since the epoch) through the zone's own rules
//! for each date (`mktime`), never by adding 24 hours to yesterday's edge,
//! so 21:00 is 21:00 on the day the clocks change too, and a fade measures
//! real time. A time that a spring-forward skips (02:30 where 02:00 becomes
//! 03:00) is taken as the zone's rules place it (glibc: an hour later); one
//! that a fall-back repeats is taken once. The whole state is worked out
//! again from the clock at each look, so a changed clock or a resume from
//! suspend lands where it should.
//!
//! # By hand
//!
//! `victi-shell msg night-light on|off|toggle` and the bar's switch set it
//! for the moment. On a schedule, "on" lasts until the next `to` and "off"
//! until the next `from`: the schedule then takes over with its fade, from
//! exactly the state it was left in. With `schedule = "manual"`, or
//! `enabled = false`, it lasts until the session ends or `[night_light]` is
//! edited (an edit always hands back to the file).
//!
//! # The ramps
//!
//! Each channel's encoded value is scaled by the white point of a black
//! body at that temperature (Tanner Helland's fit, divided by its value at
//! 6500 K so that 6500 K is the identity), as `wlsunset` and `gammastep` do
//! with their gamma of 1: the display applies the ramp after the frame
//! (limen docs/color.md, "Night light").

use victi_config::{NIGHT_LIGHT_KELVIN, NightLightConfig, NightLightSchedule};

/// The screen's own white: no tint.
pub const NEUTRAL: u32 = 6500;

/// A fade moves in steps of about this many kelvin.
const STEP_KELVIN: f64 = 25.0;

/// No step comes sooner than this after the last one.
const MIN_STEP: f64 = 1.0;

/// The local time zone, as the schedule needs it.
pub trait LocalClock {
    /// Seconds east of UTC at the instant `utc` (seconds since the epoch).
    fn offset(&self, utc: i64) -> i64;
    /// The instant of `minute` minutes after local midnight on the local date
    /// `day` (days since 1970-01-01).
    fn instant(&self, day: i64, minute: u32) -> i64;

    /// The local date of an instant, as days since 1970-01-01.
    fn day_of(&self, utc: i64) -> i64 {
        (utc + self.offset(utc)).div_euclid(86_400)
    }

    /// `HH:MM` on the local clock.
    fn hh_mm(&self, utc: i64) -> String {
        let m = (utc + self.offset(utc)).rem_euclid(86_400) / 60;
        format!("{:02}:{:02}", m / 60, m % 60)
    }
}

/// The system's time zone (`TZ`, `/etc/localtime`), through libc.
pub struct SystemClock;

impl LocalClock for SystemClock {
    fn offset(&self, utc: i64) -> i64 {
        let t = utc as libc::time_t;
        // SAFETY: localtime_r fills the struct we give it.
        let tm = unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&t, &mut tm);
            tm
        };
        tm.tm_gmtoff
    }

    fn instant(&self, day: i64, minute: u32) -> i64 {
        let (y, m, d) = civil_from_days(day);
        // SAFETY: mktime reads and normalises the struct we give it.
        unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            tm.tm_year = (y - 1900) as i32;
            tm.tm_mon = (m - 1) as i32;
            tm.tm_mday = d as i32;
            tm.tm_hour = (minute / 60) as i32;
            tm.tm_min = (minute % 60) as i32;
            // The zone's rules say whether daylight saving is in force.
            tm.tm_isdst = -1;
            libc::mktime(&mut tm) as i64
        }
    }
}

/// The civil date (year, month 1–12, day 1–31) of a day number (days since
/// 1970-01-01). Howard Hinnant's algorithm.
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// What the night light was set to by hand, and until when (an instant;
/// `None`: until the file is edited or the session ends).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ByHand {
    pub on: bool,
    pub until: Option<i64>,
}

/// The state at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Now {
    /// The colour temperature now, in kelvin; [`NEUTRAL`] is no tint.
    pub kelvin: u32,
    /// Whether it is on (warm or getting warm): what the bar shows lit.
    pub on: bool,
    /// The temperature it is on its way to (or stays at).
    pub target: u32,
    /// A fade is going on.
    pub fading: bool,
    /// When to look again (an instant, in seconds; `None`: nothing will
    /// change by itself).
    pub next: Option<f64>,
    /// When it next turns on or off by itself (an instant).
    pub change_at: Option<i64>,
    /// It was set by hand and that still holds.
    pub by_hand: bool,
}

/// The night temperature of the file, kept in the range.
pub fn night_kelvin(c: &NightLightConfig) -> u32 {
    c.temperature
        .clamp(NIGHT_LIGHT_KELVIN.0, NEUTRAL.min(NIGHT_LIGHT_KELVIN.1))
}

/// The most recent instant at or before `now` that the local clock shows
/// `minute`, and the next one after `now`.
fn edges(clock: &dyn LocalClock, now: i64, minute: u32) -> (i64, i64) {
    let day = clock.day_of(now);
    let mut last = clock.instant(day, minute);
    let mut d = day;
    while last > now {
        d -= 1;
        last = clock.instant(d, minute);
    }
    let mut next = clock.instant(d + 1, minute);
    while next <= now {
        d += 1;
        next = clock.instant(d + 1, minute);
    }
    (last, next)
}

/// Where the schedule `"times"` is at `now`: whether it is night (the last
/// edge was `from`), when that edge was, the next `from` and `to`, and the
/// length of a fade in seconds.
struct Times {
    night: bool,
    since: i64,
    next_from: i64,
    next_to: i64,
    fade: f64,
}

fn times(c: &NightLightConfig, clock: &dyn LocalClock, now: i64) -> Times {
    let (from_m, to_m) = (c.from.minutes(), c.to.minutes());
    let (last_from, next_from) = edges(clock, now, from_m);
    let (last_to, next_to) = edges(clock, now, to_m);
    let night_len = (to_m + 1440 - from_m) % 1440;
    let day_len = 1440 - night_len;
    let fade = (c.transition.min(night_len).min(day_len) * 60) as f64;
    Times {
        night: last_from > last_to,
        since: last_from.max(last_to),
        next_from,
        next_to,
        fade,
    }
}

/// When the next fade would begin that turns it `on` (the next `to` turns a
/// light that is on off): how long something set by hand lasts.
pub fn by_hand_until(c: &NightLightConfig, clock: &dyn LocalClock, now: i64, on: bool) -> Option<i64> {
    if c.schedule != NightLightSchedule::Times {
        return None;
    }
    let t = times(c, clock, now);
    Some(if on { t.next_to } else { t.next_from })
}

/// The state at `now` (an instant in seconds, with its fraction).
pub fn at(c: &NightLightConfig, by_hand: Option<ByHand>, clock: &dyn LocalClock, now: f64) -> Now {
    let target = night_kelvin(c);
    let whole = now.floor() as i64;
    let by_hand = by_hand.filter(|h| h.until.is_none_or(|u| now < u as f64));
    let scheduled = c.enabled && c.schedule == NightLightSchedule::Times;
    let t = scheduled.then(|| times(c, clock, whole));
    // When the schedule next changes, for the status and the next look.
    let change_at = t.as_ref().map(|t| t.next_from.min(t.next_to));
    if let Some(h) = by_hand {
        let kelvin = if h.on { target } else { NEUTRAL };
        let next = h.until.map(|u| u as f64);
        return Now {
            kelvin,
            on: h.on,
            target: kelvin,
            fading: false,
            next,
            change_at: h.until,
            by_hand: true,
        };
    }
    if !c.enabled {
        return Now {
            kelvin: NEUTRAL,
            on: false,
            target: NEUTRAL,
            fading: false,
            next: None,
            change_at: None,
            by_hand: false,
        };
    }
    let Some(t) = t else {
        // "manual": on while enabled.
        return Now {
            kelvin: target,
            on: true,
            target,
            fading: false,
            next: None,
            change_at: None,
            by_hand: false,
        };
    };
    let span = f64::from(NEUTRAL - target);
    let elapsed = (now - t.since as f64).max(0.0);
    let done = if t.fade <= 0.0 {
        1.0
    } else {
        (elapsed / t.fade).min(1.0)
    };
    // How warm, from 0 (6500 K) to 1 (the night's temperature).
    let warmth = if t.night { done } else { 1.0 - done };
    let kelvin = (f64::from(NEUTRAL) - warmth * span).round() as u32;
    let fading = done < 1.0 && span > 0.0;
    let next = if fading {
        let end = t.since as f64 + t.fade;
        let step = (t.fade * STEP_KELVIN / span).max(MIN_STEP);
        Some((now + step).min(end))
    } else {
        change_at.map(|c| c as f64)
    };
    Now {
        kelvin,
        on: t.night,
        target: if t.night { target } else { NEUTRAL },
        fading,
        next,
        change_at,
        by_hand: false,
    }
}

/// The red, green and blue factors of a black body at `kelvin`, relative to
/// 6500 K (which is 1, 1, 1). Tanner Helland's fit of the CIE 1964 data.
pub fn factors(kelvin: u32) -> [f64; 3] {
    fn raw(kelvin: f64) -> [f64; 3] {
        let t = kelvin / 100.0;
        let (r, g, b) = if t <= 66.0 {
            let g = 99.470_802_586_1 * t.ln() - 161.119_568_166_1;
            let b = if t <= 19.0 {
                0.0
            } else {
                138.517_731_223_1 * (t - 10.0).ln() - 305.044_792_730_7
            };
            (255.0, g, b)
        } else {
            let r = 329.698_727_446 * (t - 60.0).powf(-0.133_204_759_2);
            let g = 288.122_169_528_3 * (t - 60.0).powf(-0.075_514_849_2);
            (r, g, 255.0)
        };
        [r.clamp(0.0, 255.0), g.clamp(0.0, 255.0), b.clamp(0.0, 255.0)]
    }
    let kelvin = kelvin.clamp(1000, NEUTRAL);
    let white = raw(f64::from(NEUTRAL));
    let k = raw(f64::from(kelvin));
    [0, 1, 2].map(|i| (k[i] / white[i]).clamp(0.0, 1.0))
}

/// The three ramps of `size` entries each (red, then green, then blue) that
/// `zwlr_gamma_control_v1.set_gamma` takes: straight lines from 0 to each
/// channel's factor.
pub fn ramps(size: usize, kelvin: u32) -> Vec<u16> {
    let f = factors(kelvin);
    let mut out = Vec::with_capacity(size * 3);
    let last = size.saturating_sub(1).max(1) as f64;
    for factor in f {
        for i in 0..size {
            let v = i as f64 / last * factor * 65535.0;
            out.push(v.round().clamp(0.0, 65535.0) as u16);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use victi_config::TimeOfDay;

    /// A made-up zone: `base` seconds east of UTC, plus an hour while
    /// `summer` (a range of instants) holds, with the transitions at those
    /// instants as real zones have them.
    struct Zone {
        base: i64,
        summer: Option<(i64, i64)>,
    }

    impl Zone {
        const UTC: Zone = Zone { base: 0, summer: None };
    }

    impl LocalClock for Zone {
        fn offset(&self, utc: i64) -> i64 {
            match self.summer {
                Some((a, b)) if (a..b).contains(&utc) => self.base + 3600,
                _ => self.base,
            }
        }

        fn instant(&self, day: i64, minute: u32) -> i64 {
            let local = day * 86_400 + i64::from(minute) * 60;
            // As mktime with tm_isdst = -1: try the standard offset; if that
            // instant is in summer, the summer one; a skipped time lands an
            // hour later, a repeated one is taken once (the first).
            let winter = local - self.base;
            let summer = local - self.base - 3600;
            if self.offset(summer) == self.base + 3600 {
                summer
            } else {
                winter
            }
        }
    }

    fn hm(h: u8, m: u8) -> TimeOfDay {
        TimeOfDay::new(h, m).unwrap()
    }

    fn config(from: (u8, u8), to: (u8, u8), transition: u32) -> NightLightConfig {
        NightLightConfig {
            enabled: true,
            temperature: 4000,
            schedule: NightLightSchedule::Times,
            from: hm(from.0, from.1),
            to: hm(to.0, to.1),
            transition,
        }
    }

    /// 2026-03-28, a Saturday, 00:00 UTC (a day number times 86400).
    const DAY: i64 = 20_540 * 86_400;

    fn at_utc(c: &NightLightConfig, clock: &dyn LocalClock, t: i64) -> Now {
        at(c, None, clock, t as f64)
    }

    #[test]
    fn day_numbers_are_civil_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_540), (2026, 3, 28));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    }

    #[test]
    fn neutral_is_the_identity_and_warmer_is_less_blue() {
        assert_eq!(factors(NEUTRAL), [1.0, 1.0, 1.0]);
        let f = factors(4000);
        assert_eq!(f[0], 1.0);
        assert!((f[1] - 0.81).abs() < 0.01, "{f:?}");
        assert!((f[2] - 0.664).abs() < 0.01, "{f:?}");
        let mut last = factors(NEUTRAL);
        for k in (25..65).rev().map(|h| h * 100) {
            let f = factors(k);
            assert!(f[1] <= last[1] && f[2] <= last[2], "{k}");
            assert!(f[2] < f[1] && f[1] <= f[0], "{k}");
            last = f;
        }
        assert!(factors(2500)[2] > 0.25);
    }

    #[test]
    fn a_ramp_is_three_straight_lines() {
        let r = ramps(256, NEUTRAL);
        assert_eq!(r.len(), 768);
        assert_eq!((r[0], r[255], r[256], r[511], r[767]), (0, 65535, 0, 65535, 65535));
        assert_eq!(r[128], (128.0 / 255.0 * 65535.0_f64).round() as u16);
        let r = ramps(1024, 4000);
        let f = factors(4000);
        assert_eq!(r[1023], 65535);
        assert_eq!(r[2047], (f[1] * 65535.0).round() as u16);
        assert_eq!(r[3071], (f[2] * 65535.0).round() as u16);
        assert_eq!(r[1024 + 512], (512.0 / 1023.0 * f[1] * 65535.0).round() as u16);
    }

    #[test]
    fn the_evening_fades_in_and_the_morning_out() {
        let c = config((21, 0), (7, 0), 20);
        let z = Zone::UTC;
        // Midday: off, nothing to do until 21:00.
        let n = at_utc(&c, &z, DAY + 12 * 3600);
        assert_eq!((n.kelvin, n.on, n.fading), (NEUTRAL, false, false));
        assert_eq!(n.next, Some((DAY + 21 * 3600) as f64));
        assert_eq!(n.change_at, Some(DAY + 21 * 3600));
        // 21:00 exactly: on, the fade starts.
        let n = at_utc(&c, &z, DAY + 21 * 3600);
        assert_eq!((n.kelvin, n.on, n.fading, n.target), (NEUTRAL, true, true, 4000));
        // Halfway through it.
        let n = at_utc(&c, &z, DAY + 21 * 3600 + 600);
        assert_eq!(n.kelvin, 5250);
        let step = n.next.unwrap() - (DAY + 21 * 3600 + 600) as f64;
        assert!((step - 1200.0 * 25.0 / 2500.0).abs() < 1e-6, "{step}");
        // The last step lands on the fade's end.
        let n = at_utc(&c, &z, DAY + 21 * 3600 + 1195);
        assert_eq!(n.next, Some((DAY + 21 * 3600 + 1200) as f64));
        // Done: warm, nothing until 07:00 the next day.
        let n = at_utc(&c, &z, DAY + 21 * 3600 + 1200);
        assert_eq!((n.kelvin, n.fading), (4000, false));
        assert_eq!(n.next, Some((DAY + 86_400 + 7 * 3600) as f64));
        // Past midnight: still warm.
        let n = at_utc(&c, &z, DAY + 86_400 + 3 * 3600);
        assert_eq!((n.kelvin, n.on), (4000, true));
        // 07:10: on the way back, off.
        let n = at_utc(&c, &z, DAY + 86_400 + 7 * 3600 + 600);
        assert_eq!((n.kelvin, n.on, n.fading), (5250, false, true));
        let n = at_utc(&c, &z, DAY + 86_400 + 8 * 3600);
        assert_eq!((n.kelvin, n.fading), (NEUTRAL, false));
        assert_eq!(n.next, Some((DAY + 86_400 + 21 * 3600) as f64));
    }

    #[test]
    fn a_schedule_inside_one_day_and_one_across_midnight() {
        // 01:00 to 05:00: night does not cross midnight.
        let c = config((1, 0), (5, 0), 0);
        let z = Zone::UTC;
        assert_eq!(at_utc(&c, &z, DAY + 30 * 60).kelvin, NEUTRAL);
        assert_eq!(at_utc(&c, &z, DAY + 3600).kelvin, 4000);
        assert_eq!(at_utc(&c, &z, DAY + 5 * 3600 - 1).kelvin, 4000);
        assert_eq!(at_utc(&c, &z, DAY + 5 * 3600).kelvin, NEUTRAL);
        assert_eq!(at_utc(&c, &z, DAY + 23 * 3600).kelvin, NEUTRAL);
        // 23:30 to 00:30, transition 0: on just before midnight and just after.
        let c = config((23, 30), (0, 30), 0);
        assert_eq!(at_utc(&c, &z, DAY - 1).kelvin, 4000);
        assert_eq!(at_utc(&c, &z, DAY + 29 * 60).kelvin, 4000);
        assert_eq!(at_utc(&c, &z, DAY + 30 * 60).kelvin, NEUTRAL);
        let n = at_utc(&c, &z, DAY + 30 * 60);
        assert_eq!(n.next, Some((DAY + 23 * 3600 + 30 * 60) as f64));
    }

    #[test]
    fn a_fade_is_never_longer_than_its_part_of_the_day() {
        // A ten-minute night with a 20-minute transition: each fade lasts ten.
        let c = config((23, 0), (23, 10), 20);
        let z = Zone::UTC;
        assert_eq!(at_utc(&c, &z, DAY + 23 * 3600 + 300).kelvin, 5250);
        assert_eq!(at_utc(&c, &z, DAY + 23 * 3600 + 599).kelvin, 4004);
        // 23:10: the morning fade begins where the evening one ended.
        let n = at_utc(&c, &z, DAY + 23 * 3600 + 600);
        assert_eq!((n.kelvin, n.on, n.fading), (4000, false, true));
        assert_eq!(at_utc(&c, &z, DAY + 23 * 3600 + 900).kelvin, 5250);
        assert_eq!(at_utc(&c, &z, DAY + 23 * 3600 + 1200).kelvin, NEUTRAL);
    }

    #[test]
    fn the_times_are_the_local_clocks() {
        // Three hours east: 21:00 local is 18:00 UTC.
        let c = config((21, 0), (7, 0), 0);
        let z = Zone {
            base: 3 * 3600,
            summer: None,
        };
        assert_eq!(at_utc(&c, &z, DAY + 18 * 3600 - 1).kelvin, NEUTRAL);
        assert_eq!(at_utc(&c, &z, DAY + 18 * 3600).kelvin, 4000);
        // 07:00 local is 04:00 UTC.
        assert_eq!(at_utc(&c, &z, DAY + 86_400 + 4 * 3600 - 1).kelvin, 4000);
        assert_eq!(at_utc(&c, &z, DAY + 86_400 + 4 * 3600).kelvin, NEUTRAL);
        assert_eq!(z.hh_mm(DAY + 18 * 3600), "21:00");
        // West of UTC, the local date lags: 21:00 local on the 27th.
        let z = Zone {
            base: -5 * 3600,
            summer: None,
        };
        assert_eq!(at_utc(&c, &z, DAY + 2 * 3600 - 1).kelvin, NEUTRAL);
        assert_eq!(at_utc(&c, &z, DAY + 2 * 3600).kelvin, 4000);
    }

    #[test]
    fn the_clocks_going_forward_or_back_moves_no_edge() {
        // Central Europe: +1, +2 from 2026-03-29 01:00 UTC to 2026-10-25 01:00 UTC.
        let spring = DAY + 86_400 + 3600;
        let autumn = (20_751) * 86_400 + 3600;
        let z = Zone {
            base: 3600,
            summer: Some((spring, autumn)),
        };
        assert_eq!(civil_from_days(20_751), (2026, 10, 25));
        let c = config((21, 0), (7, 0), 20);
        // Saturday 21:00 local (+1) is 20:00 UTC.
        let n = at_utc(&c, &z, DAY + 20 * 3600);
        assert!(n.on && n.fading);
        // The morning after the change: 07:00 local (+2) is 05:00 UTC, so the
        // night was an hour shorter in real time, and still ends at 07:00.
        let n = at_utc(&c, &z, DAY + 86_400 + 5 * 3600 - 1);
        assert_eq!((n.kelvin, n.on), (4000, true));
        assert_eq!(n.next, Some((DAY + 86_400 + 5 * 3600) as f64));
        let n = at_utc(&c, &z, DAY + 86_400 + 5 * 3600 + 600);
        assert_eq!((n.kelvin, n.on), (5250, false));
        assert_eq!(z.hh_mm(DAY + 86_400 + 5 * 3600), "07:00");
        // Sunday evening: 21:00 local (+2) is 19:00 UTC.
        let n = at_utc(&c, &z, DAY + 86_400 + 19 * 3600 - 1);
        assert!(!n.on);
        assert_eq!(n.next, Some((DAY + 86_400 + 19 * 3600) as f64));
        // In autumn the night is an hour longer: 07:00 local (+1) on the 25th
        // is 06:00 UTC.
        let sat = 20_750 * 86_400;
        let n = at_utc(&c, &z, sat + 19 * 3600 + 1200);
        assert_eq!((n.kelvin, n.on), (4000, true));
        assert_eq!(n.next, Some((sat + 86_400 + 6 * 3600) as f64));
        assert_eq!(at_utc(&c, &z, sat + 86_400 + 6 * 3600 - 1).kelvin, 4000);
        assert!(!at_utc(&c, &z, sat + 86_400 + 6 * 3600).on);
        // An edge inside the hour that is skipped (02:30 on the spring day)
        // still comes, once, an hour later by the zone's rules.
        let c = config((2, 30), (6, 0), 0);
        let n = at_utc(&c, &z, DAY + 86_400);
        assert_eq!(n.next, Some((DAY + 86_400 + 3600 + 30 * 60) as f64));
        assert!(at_utc(&c, &z, DAY + 86_400 + 3600 + 30 * 60).on);
    }

    #[test]
    fn by_hand_it_holds_until_the_schedule_would_change_it_anyway() {
        let c = config((21, 0), (7, 0), 20);
        let z = Zone::UTC;
        let noon = DAY + 12 * 3600;
        // On at noon: until 07:00 tomorrow, where the morning fade starts from it.
        let until = by_hand_until(&c, &z, noon, true);
        assert_eq!(until, Some(DAY + 86_400 + 7 * 3600));
        let h = Some(ByHand { on: true, until });
        let n = at(&c, h, &z, noon as f64);
        assert_eq!((n.kelvin, n.on, n.by_hand), (4000, true, true));
        assert_eq!(n.next, Some((DAY + 86_400 + 7 * 3600) as f64));
        // Through the evening fade: still the night's temperature.
        assert_eq!(at(&c, h, &z, (DAY + 21 * 3600 + 600) as f64).kelvin, 4000);
        // At 07:00 the schedule's fade takes over from 4000 K.
        let n = at(&c, h, &z, (DAY + 86_400 + 7 * 3600) as f64);
        assert_eq!((n.kelvin, n.by_hand, n.fading), (4000, false, true));
        // Off at 23:00: until 21:00 tomorrow.
        let late = DAY + 23 * 3600;
        let until = by_hand_until(&c, &z, late, false);
        assert_eq!(until, Some(DAY + 86_400 + 21 * 3600));
        let h = Some(ByHand { on: false, until });
        assert_eq!(at(&c, h, &z, late as f64).kelvin, NEUTRAL);
        let n = at(&c, h, &z, (DAY + 86_400 + 21 * 3600) as f64);
        assert_eq!((n.kelvin, n.on, n.fading), (NEUTRAL, true, true));
        // Manual or off in the file: it holds with no end.
        let mut m = c.clone();
        m.schedule = NightLightSchedule::Manual;
        assert_eq!(by_hand_until(&m, &z, noon, false), None);
        let n = at(&m, Some(ByHand { on: false, until: None }), &z, noon as f64);
        assert_eq!((n.kelvin, n.next), (NEUTRAL, None));
        let mut off = c.clone();
        off.enabled = false;
        let n = at(&off, Some(ByHand { on: true, until: None }), &z, noon as f64);
        assert_eq!((n.kelvin, n.on), (4000, true));
    }

    #[test]
    fn manual_and_off_need_no_timer() {
        let mut c = config((21, 0), (7, 0), 20);
        c.schedule = NightLightSchedule::Manual;
        c.temperature = 3000;
        let n = at_utc(&c, &Zone::UTC, DAY + 12 * 3600);
        assert_eq!((n.kelvin, n.on, n.next, n.fading), (3000, true, None, false));
        c.enabled = false;
        let n = at_utc(&c, &Zone::UTC, DAY + 22 * 3600);
        assert_eq!((n.kelvin, n.on, n.next), (NEUTRAL, false, None));
        // A night temperature of 6500 K: on, never tinted, no fade steps.
        let mut c = config((21, 0), (7, 0), 20);
        c.temperature = NEUTRAL;
        let n = at_utc(&c, &Zone::UTC, DAY + 21 * 3600 + 60);
        assert_eq!((n.kelvin, n.on, n.fading), (NEUTRAL, true, false));
        assert_eq!(n.next, Some((DAY + 86_400 + 7 * 3600) as f64));
    }

    #[test]
    fn the_system_clock_round_trips_its_own_dates() {
        let c = SystemClock;
        let now = 1_790_000_000;
        let day = c.day_of(now);
        let noon = c.instant(day, 12 * 60);
        assert_eq!(c.day_of(noon), day);
        assert_eq!(c.hh_mm(noon), "12:00");
    }
}
