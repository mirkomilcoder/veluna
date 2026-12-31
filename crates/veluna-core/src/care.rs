//! Looks after whoever sits at the PC: when a pause is due, how often to say
//! so, and, where they asked for it, when to stop asking and begin one.
//!
//! One step is one minute. Only counts are kept here: what is said, drawn and
//! locked is for others to do.

/// Nobody at the PC for this long is a pause.
pub const PAUSE: u32 = 5;
/// Minutes until it speaks again when nothing was answered, or "later" was.
const AGAIN: u32 = 10;
/// The same at night, where the answer is to go to bed: longer each time.
const AGAIN_AT_NIGHT: u32 = 15;
/// How often it asks before it acts, under full care.
const ASKS: u32 = 2;
/// Urgent work: this long nothing is said or stopped.
pub const URGENT: u32 = 30;
/// The night ends at five.
const MORNING: u32 = 5 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// Begins the pause itself when it is not heard.
    pub full: bool,
    /// Minutes at the PC before a pause is due.
    pub every: u32,
    /// When it is time to sleep, in minutes since midnight.
    pub night: Option<u32>,
}

/// What a minute was like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Minute {
    /// Somebody was there: touched something, or watched or played.
    pub present: bool,
    /// Minutes since midnight.
    pub clock: u32,
    /// In a call or presenting: not a word now.
    pub busy: bool,
    /// The app in front has had its time for today.
    pub over: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Long without a pause.
    Long,
    /// It is late.
    Night,
    /// An app had its time for today.
    Limit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Say {
    Nothing,
    /// A kind word, the `n`th for the same thing.
    Advise(Reason, u32),
    /// It begins in a minute.
    Warn(Reason),
}

#[derive(Clone, Debug, Default)]
pub struct Care {
    /// Minutes since the last pause.
    worked: u32,
    /// Minutes nobody has been there.
    still: u32,
    /// Asked this often for the reason below, and quiet for so long.
    asked: u32,
    about: Option<Reason>,
    quiet: u32,
}

#[must_use]
pub fn is_night(clock: u32, from: Option<u32>) -> bool {
    from.is_some_and(|from| {
        if from < MORNING { (from..MORNING).contains(&clock) } else { clock >= from || clock < MORNING }
    })
}

impl Care {
    /// Minutes at the PC since the last pause.
    #[must_use]
    pub fn worked(&self) -> u32 {
        self.worked
    }

    pub fn minute(&mut self, rules: &Rules, minute: Minute) -> Say {
        if !minute.present {
            self.still += 1;
            if self.still >= PAUSE {
                self.rested();
            }
            return Say::Nothing;
        }
        self.still = 0;
        self.worked += 1;
        self.quiet = self.quiet.saturating_sub(1);
        let reason = if is_night(minute.clock, rules.night) {
            Reason::Night
        } else if minute.over {
            Reason::Limit
        } else if self.worked >= rules.every.max(1) {
            Reason::Long
        } else {
            return Say::Nothing;
        };
        if self.quiet > 0 || minute.busy {
            return Say::Nothing;
        }
        if self.about != Some(reason) {
            self.about = Some(reason);
            self.asked = 0;
        }
        self.asked += 1;
        self.quiet = match reason {
            Reason::Night if !rules.full => AGAIN_AT_NIGHT * self.asked.min(3),
            Reason::Night => AGAIN_AT_NIGHT,
            Reason::Long | Reason::Limit => AGAIN,
        };
        if rules.full && self.asked > ASKS {
            Say::Warn(reason)
        } else {
            Say::Advise(reason, self.asked)
        }
    }

    /// The user asked for a little more time.
    pub fn later(&mut self) {
        self.quiet = self.quiet.max(AGAIN);
    }

    /// Something that cannot wait.
    pub fn urgent(&mut self) {
        self.quiet = URGENT;
    }

    /// A pause was taken.
    pub fn rested(&mut self) {
        // At night a pause does not make it earlier.
        let night = self.about == Some(Reason::Night);
        let (asked, about) = if night { (self.asked, self.about) } else { (0, None) };
        *self = Self { asked, about, still: self.still, quiet: if night { self.quiet } else { 0 }, worked: 0 };
        if self.still >= PAUSE * 12 {
            // Slept, or at least tried to.
            self.asked = 0;
            self.about = None;
        }
    }
}

/// The `turn`th of `count` words, none twice before all were said, and in
/// another order than they are written.
#[must_use]
pub fn turn(turn: u32, count: usize) -> usize {
    let count = count.max(1);
    let step = (count / 2 + 1..=count + 1)
        .find(|step| gcd(*step, count) == 1)
        .unwrap_or(1);
    (turn as usize % count) * step % count
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: Minute = Minute { present: true, clock: 14 * 60, busy: false, over: false };
    const RULES: Rules = Rules { full: false, every: 60, night: Some(23 * 60) };

    fn run(care: &mut Care, rules: &Rules, minute: Minute, minutes: u32) -> Vec<(u32, Say)> {
        (1..=minutes)
            .map(|at| (at, care.minute(rules, minute)))
            .filter(|(_, say)| *say != Say::Nothing)
            .collect()
    }

    #[test]
    fn an_hour_earns_a_word_and_it_is_said_again_only_after_a_while() {
        let mut care = Care::default();
        assert_eq!(
            run(&mut care, &RULES, DAY, 85),
            [(60, Say::Advise(Reason::Long, 1)), (70, Say::Advise(Reason::Long, 2)), (80, Say::Advise(Reason::Long, 3))]
        );
        care.rested();
        assert_eq!(run(&mut care, &RULES, DAY, 59), []);
    }

    #[test]
    fn five_minutes_away_are_a_pause_and_four_are_not() {
        let away = Minute { present: false, ..DAY };
        let mut care = Care::default();
        run(&mut care, &RULES, DAY, 50);
        run(&mut care, &RULES, away, 4);
        assert_eq!(care.worked(), 50);
        run(&mut care, &RULES, DAY, 1);
        run(&mut care, &RULES, away, 5);
        assert_eq!(care.worked(), 0);
    }

    #[test]
    fn full_care_asks_twice_before_it_acts_and_never_in_a_call() {
        let full = Rules { full: true, ..RULES };
        let mut care = Care::default();
        let said = run(&mut care, &full, DAY, 80);
        assert_eq!(said.last(), Some(&(80, Say::Warn(Reason::Long))));
        let mut care = Care::default();
        assert_eq!(run(&mut care, &full, Minute { busy: true, ..DAY }, 300), []);
        // The call is over: it begins with a word, not with a stop.
        assert_eq!(care.minute(&full, DAY), Say::Advise(Reason::Long, 1));
    }

    #[test]
    fn urgent_work_is_left_alone_for_half_an_hour() {
        let full = Rules { full: true, ..RULES };
        let mut care = Care::default();
        run(&mut care, &full, DAY, 80);
        care.urgent();
        assert_eq!(run(&mut care, &full, DAY, URGENT - 1), []);
        assert_eq!(care.minute(&full, DAY), Say::Warn(Reason::Long));
    }

    #[test]
    fn the_night_is_told_apart_and_ends_in_the_morning() {
        for (clock, from, night) in [
            (23 * 60, Some(23 * 60), true),
            (3 * 60, Some(23 * 60), true),
            (5 * 60, Some(23 * 60), false),
            (22 * 60, Some(23 * 60), false),
            (30, Some(60), false),
            (90, Some(60), true),
            (23 * 60, None, false),
        ] {
            assert_eq!(is_night(clock, from), night, "{clock}");
        }
        let late = Minute { clock: 60, ..DAY };
        let mut care = Care::default();
        let said: Vec<u32> = run(&mut care, &RULES, late, 120).into_iter().map(|(at, _)| at).collect();
        assert_eq!(said, [1, 16, 46, 91], "rarer each time");
        // A pause at one in the morning does not begin the night anew.
        care.rested();
        assert_eq!(run(&mut care, &RULES, late, 10), []);
    }

    #[test]
    fn an_app_over_its_time_is_named_first_in_the_day() {
        let mut care = Care::default();
        let over = Minute { over: true, ..DAY };
        assert_eq!(care.minute(&RULES, over), Say::Advise(Reason::Limit, 1));
    }

    #[test]
    fn every_word_is_said_before_one_is_said_again() {
        for count in 1..40 {
            let mut told: Vec<usize> = (0..count as u32).map(|at| turn(at, count)).collect();
            told.sort_unstable();
            assert_eq!(told, (0..count).collect::<Vec<_>>());
        }
    }
}
