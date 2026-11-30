//! When the clipboard's last entry is put back, apart from Wayland (so the
//! order of events is tested on its own).
//!
//! The program that owns the clipboard goes away: the compositor says the
//! selection is now nothing (a `selection` event with no offer), and the
//! shell puts back what that program had copied (the history's entry for
//! it), so a paste still gives the copied text. Another program may copy
//! something meanwhile; the restore must then not happen: the newer copy
//! is the clipboard (found in a soak run: a restore came after a new copy in the
//! same batch of events and replaced it).
//!
//! So each `selection` event gets a number (its generation). The shell asks
//! for a restore *since* the generation of the empty selection, and the
//! watch makes it only while that is still the last event and nobody owns
//! the selection; any later selection cancels it. It waits a moment first
//! (`watch::RESTORE_AFTER`, 60 ms: a program that copies as another quits
//! has done so by then), then makes a round trip to the compositor (a copy
//! it took before that is in the events before the answer, not in a buffer
//! of the compositor's), reads what came, and sets the selection only if
//! nothing did. What no client can see is a copy that reaches the
//! compositor between that answer and the shell's own request:
//! ext-data-control has no "set only if still empty". If that happens, the
//! events come in the order "their selection, then ours": the watch says so
//! in the log ([`After::Replaced`]). (Without the moment and the round
//! trip, 2 of 30 races of tests/e2e's `clipboard races` were lost so.)

/// Who a `selection` event says owns the clipboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    Nothing,
    /// This shell (its offers carry `watch::OWN_TYPE`).
    Ours,
    Theirs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    Nobody,
    Ours,
    Theirs,
}

/// What an event means for the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    Nothing,
    /// The clipboard is empty since `since`, after `of`, the selection of
    /// another program's that went (its generation): what to put back.
    Emptied {
        since: u64,
        of: u64,
    },
    /// The restore set reached the compositor after the copy of generation
    /// `theirs`, and replaced it.
    Replaced {
        theirs: u64,
    },
}

/// The selection as the watch has seen it, and a restore waiting.
#[derive(Debug)]
pub struct Selection<C> {
    generation: u64,
    owner: Owner,
    /// The last selection of another program's.
    theirs: Option<u64>,
    /// A restore asked for while the clipboard was empty since this event.
    pending: Option<(u64, C)>,
    /// A restore that was set and is not seen back yet; and a selection of
    /// another program's seen before it came back.
    restoring: bool,
    crossed: Option<u64>,
}

impl<C> Default for Selection<C> {
    fn default() -> Self {
        Selection {
            generation: 0,
            owner: Owner::Nobody,
            theirs: None,
            pending: None,
            restoring: false,
            crossed: None,
        }
    }
}

impl<C> Selection<C> {
    /// The number of the last event.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// A `selection` event; its generation is [`Selection::generation`] after it.
    pub fn seen(&mut self, s: Seen) -> After {
        self.generation += 1;
        // Whatever comes cancels a restore asked for before it.
        self.pending = None;
        let was = self.owner;
        match s {
            Seen::Nothing => {
                self.owner = Owner::Nobody;
                self.restoring = false;
                self.crossed = None;
                match (was, self.theirs) {
                    // Another program's selection went (it quit, or let go).
                    (Owner::Theirs, Some(of)) => After::Emptied {
                        since: self.generation,
                        of,
                    },
                    // Ours replaced by nothing (a program cleared the
                    // clipboard on purpose), or nothing before: nothing to do.
                    _ => After::Nothing,
                }
            }
            Seen::Theirs => {
                self.owner = Owner::Theirs;
                self.theirs = Some(self.generation);
                if self.restoring {
                    self.crossed = Some(self.generation);
                }
                After::Nothing
            }
            Seen::Ours => {
                self.owner = Owner::Ours;
                let crossed = self.crossed.take();
                let restoring = std::mem::replace(&mut self.restoring, false);
                match crossed {
                    Some(theirs) if restoring => After::Replaced { theirs },
                    _ => After::Nothing,
                }
            }
        }
    }

    /// The shell asks to put `content` back, for the empty selection of
    /// generation `since`: kept only if that is still the last event.
    pub fn restore(&mut self, since: u64, content: C) -> bool {
        let ok = since == self.generation && self.owner == Owner::Nobody;
        if ok {
            self.pending = Some((since, content));
        }
        ok
    }

    /// The empty selection a restore waits for, while it is still right.
    pub fn waiting_since(&self) -> Option<u64> {
        self.wants()
            .then(|| self.pending.as_ref().map(|(since, _)| *since))
            .flatten()
    }

    /// Whether a restore waits (the watch then reads what has come first).
    pub fn wants(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|(since, _)| *since == self.generation && self.owner == Owner::Nobody)
    }

    /// The restore to set now, if one is still right: nobody owns the
    /// selection and no event came since it was asked for.
    pub fn due(&mut self) -> Option<C> {
        if !self.wants() {
            self.pending = None;
            return None;
        }
        let (_, content) = self.pending.take()?;
        self.restoring = true;
        self.crossed = None;
        Some(content)
    }

    /// The shell set the selection itself (a pick, a screenshot): it is the
    /// newest; a restore waiting goes.
    pub fn offered(&mut self) {
        self.pending = None;
        self.restoring = false;
        self.crossed = None;
    }
}

/// The shell's side: what each selection of another program's was kept as
/// in the history (read on a thread of its own, so it may come after the
/// selection has gone), and an empty clipboard waiting for that read.
#[derive(Debug, Default)]
pub struct Keeper {
    /// The newest selection read: its generation, and its entry (none: not
    /// kept, a secret, unreadable).
    last: Option<(u64, Option<u64>)>,
    /// Empty since `.0`, waiting for the read of `.1`.
    waiting: Option<(u64, u64)>,
}

impl Keeper {
    /// The selection of generation `generation` was read (and kept as `entry`).
    /// Returns the restore to ask for, `(since, entry)`, if the clipboard
    /// went empty after it before its read was done.
    pub fn read(&mut self, generation: u64, entry: Option<u64>) -> Option<(u64, u64)> {
        if self.last.is_some_and(|(g, _)| g > generation) {
            // An older selection read late: the newer one is what counts.
            return None;
        }
        self.last = Some((generation, entry));
        match self.waiting {
            Some((since, of)) if of == generation => {
                self.waiting = None;
                entry.map(|e| (since, e))
            }
            _ => None,
        }
    }

    /// The clipboard is empty since `since`, after selection `of`: the
    /// restore to ask for now, `(since, entry)`; or later, from
    /// [`Keeper::read`], when `of` is still being read. What the user had
    /// last is what goes back: `of`'s own entry, never an older one (if
    /// `of` was not kept, nothing).
    pub fn emptied(&mut self, since: u64, of: u64) -> Option<(u64, u64)> {
        match self.last {
            Some((g, entry)) if g == of => entry.map(|e| (since, e)),
            Some((g, _)) if g > of => None,
            _ => {
                self.waiting = Some((since, of));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A at 1, read and kept as entry 10; A quits: A's entry goes back.
    #[test]
    fn what_the_quitting_program_copied_goes_back() {
        let mut sel = Selection::<&str>::default();
        let mut keep = Keeper::default();
        assert_eq!(sel.seen(Seen::Theirs), After::Nothing);
        assert_eq!(keep.read(1, Some(10)), None);
        let After::Emptied { since, of } = sel.seen(Seen::Nothing) else {
            panic!()
        };
        assert_eq!((since, of), (2, 1));
        assert_eq!(keep.emptied(since, of), Some((2, 10)));
        assert!(sel.restore(since, "A"));
        assert_eq!(sel.due(), Some("A"));
        assert_eq!(sel.seen(Seen::Ours), After::Nothing);
    }

    /// A quits and B copies in the same batch of events: the restore the
    /// shell asks for after that batch is refused; B stays.
    #[test]
    fn a_copy_in_the_same_batch_cancels_the_restore() {
        let mut sel = Selection::<&str>::default();
        sel.seen(Seen::Theirs);
        let After::Emptied { since, .. } = sel.seen(Seen::Nothing) else {
            panic!()
        };
        sel.seen(Seen::Theirs);
        assert!(!sel.restore(since, "A"));
        assert_eq!(sel.due(), None);
    }

    /// The restore was asked for, then B's selection came before it was
    /// set: it goes.
    #[test]
    fn a_copy_before_the_restore_is_set_cancels_it() {
        let mut sel = Selection::<&str>::default();
        sel.seen(Seen::Theirs);
        let After::Emptied { since, .. } = sel.seen(Seen::Nothing) else {
            panic!()
        };
        assert!(sel.restore(since, "A"));
        assert!(sel.wants());
        sel.seen(Seen::Theirs);
        assert!(!sel.wants());
        assert_eq!(sel.due(), None);
    }

    /// A quits before its selection has been read: the restore waits for
    /// that read and puts back A's, not the entry before it.
    #[test]
    fn a_slow_read_gives_back_the_quitting_programs_copy_not_the_one_before() {
        let mut sel = Selection::<u64>::default();
        let mut keep = Keeper::default();
        // An older copy, kept as entry 5.
        sel.seen(Seen::Theirs);
        keep.read(1, Some(5));
        // A copies (2) and quits (3) before its read is done.
        sel.seen(Seen::Theirs);
        let After::Emptied { since, of } = sel.seen(Seen::Nothing) else {
            panic!()
        };
        assert_eq!(of, 2);
        assert_eq!(keep.emptied(since, of), None, "not the older entry");
        assert_eq!(keep.read(2, Some(6)), Some((3, 6)));
        assert!(sel.restore(3, 6));
        assert_eq!(sel.due(), Some(6));
        // Not readable (or a secret): nothing goes back, not the older one.
        let mut keep = Keeper::default();
        keep.read(1, Some(5));
        assert_eq!(keep.emptied(3, 2), None);
        assert_eq!(keep.read(2, None), None);
    }

    /// A slow read of A, B copies before it is done: A's read comes too
    /// late to be put back.
    #[test]
    fn a_late_read_is_not_put_back_over_a_newer_copy() {
        let mut sel = Selection::<u64>::default();
        let mut keep = Keeper::default();
        sel.seen(Seen::Theirs);
        let After::Emptied { since, of } = sel.seen(Seen::Nothing) else {
            panic!()
        };
        assert_eq!(keep.emptied(since, of), None);
        sel.seen(Seen::Theirs);
        let (since, e) = keep.read(1, Some(7)).unwrap();
        assert!(!sel.restore(since, e));
        assert_eq!(keep.read(3, Some(8)), None);
        assert_eq!(keep.read(1, Some(7)), None, "an older read does not count");
    }

    /// The compositor took B's selection between the watch's last read and
    /// its own request: the events say "B, then ours"; that is told.
    #[test]
    fn a_restore_that_replaced_a_copy_is_told() {
        let mut sel = Selection::<&str>::default();
        sel.seen(Seen::Theirs);
        let After::Emptied { since, .. } = sel.seen(Seen::Nothing) else {
            panic!()
        };
        sel.restore(since, "A");
        assert_eq!(sel.due(), Some("A"));
        assert_eq!(sel.seen(Seen::Theirs), After::Nothing);
        assert_eq!(sel.seen(Seen::Ours), After::Replaced { theirs: 3 });
        // Ours first, then theirs: the normal order, nothing to tell.
        let mut sel = Selection::<&str>::default();
        sel.seen(Seen::Theirs);
        sel.seen(Seen::Nothing);
        sel.restore(2, "A");
        sel.due();
        assert_eq!(sel.seen(Seen::Ours), After::Nothing);
        assert_eq!(sel.seen(Seen::Theirs), After::Nothing);
    }

    /// Ours replaced by nothing (a program cleared the clipboard): not
    /// put back; and an offer of the shell's own drops a restore waiting.
    #[test]
    fn a_cleared_clipboard_stays_clear_and_a_pick_wins() {
        let mut sel = Selection::<&str>::default();
        sel.seen(Seen::Ours);
        assert_eq!(sel.seen(Seen::Nothing), After::Nothing);
        sel.seen(Seen::Theirs);
        let After::Emptied { since, .. } = sel.seen(Seen::Nothing) else {
            panic!()
        };
        sel.restore(since, "A");
        sel.offered();
        assert_eq!(sel.due(), None);
    }

    /// Two programs copy and quit at random, the events come in batches of
    /// random length and the reads finish at random later; the shell asks
    /// for restores as it hears of them. The model compositor applies a
    /// restore at once when the watch sets it (after reading what had been
    /// sent: the watch's drain). Never may a restore replace a selection of
    /// another program's, and every restore is of the selection that went.
    #[test]
    fn two_programs_racing_never_lose_a_copy_to_a_restore() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut rnd = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        for _ in 0..300 {
            // The compositor: who owns the selection (None, Some(0): the
            // shell, Some(n): copy n of a program), and the events sent.
            let mut owner: Option<u64> = None;
            let mut sent: Vec<(Seen, u64)> = Vec::new();
            let mut copies = 0u64;
            let mut sel = Selection::<u64>::default();
            let mut keep = Keeper::default();
            // Generation → the copy it was; reads in flight (generation, copy, when).
            let mut gen_copy: Vec<(u64, u64)> = Vec::new();
            let mut reads: Vec<(u64, u64, u64)> = Vec::new();
            let mut asks: Vec<(u64, u64, u64)> = Vec::new();
            for t in 0..200u64 {
                match rnd(6) {
                    // A program copies (a new copy), or the owner quits.
                    0 | 1 => {
                        copies += 1;
                        owner = Some(copies);
                        sent.push((Seen::Theirs, copies));
                    }
                    2 if owner.is_some_and(|o| o != 0) => {
                        owner = None;
                        sent.push((Seen::Nothing, 0));
                    }
                    // The watch reads a batch of what was sent.
                    3 | 4 => {
                        let n = rnd(sent.len() as u64 + 1) as usize;
                        for (s, copy) in sent.drain(..n) {
                            match sel.seen(s) {
                                After::Emptied { since, of } => {
                                    if let Some(r) = keep.emptied(since, of) {
                                        asks.push((r.0, r.1, t + rnd(3)));
                                    }
                                }
                                After::Replaced { .. } => panic!("a restore replaced a copy"),
                                After::Nothing => {}
                            }
                            if s == Seen::Theirs {
                                let g = sel.generation();
                                gen_copy.push((g, copy));
                                // One in five is not kept (a secret, unreadable).
                                reads.push((g, if rnd(5) == 0 { 0 } else { copy }, t + rnd(8)));
                            }
                        }
                    }
                    _ => {}
                }
                // Reads that finish now; restores the shell asks for now.
                let (done, rest): (Vec<_>, Vec<_>) = reads.iter().partition(|r| r.2 <= t);
                reads = rest;
                for (g, copy, _) in done {
                    if let Some(r) = keep.read(g, (copy != 0).then_some(copy)) {
                        asks.push((r.0, r.1, t + rnd(3)));
                    }
                }
                let (now, later): (Vec<_>, Vec<_>) = asks.iter().partition(|a| a.2 <= t);
                asks = later;
                for (since, entry, _) in now {
                    // The entry is the copy that went: the selection of `of`.
                    let of = gen_copy.iter().rev().find(|(g, _)| *g < since).map(|(_, c)| *c);
                    assert_eq!(of, Some(entry), "a restore of another copy than the one that went");
                    sel.restore(since, entry);
                }
                if sel.wants() {
                    // The drain: everything sent is read first.
                    let mut cancelled = false;
                    for (s, copy) in sent.drain(..) {
                        sel.seen(s);
                        if s == Seen::Theirs {
                            let g = sel.generation();
                            gen_copy.push((g, copy));
                            reads.push((g, copy, t + rnd(8)));
                        }
                        cancelled |= s != Seen::Nothing;
                    }
                    if let Some(entry) = sel.due() {
                        assert!(!cancelled);
                        assert!(owner.is_none(), "the restore of {entry} replaced copy {owner:?}");
                        owner = Some(0);
                        sent.push((Seen::Ours, 0));
                    }
                }
            }
        }
    }
}
