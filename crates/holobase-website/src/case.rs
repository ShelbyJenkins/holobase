use dioxus::prelude::*;

/// A case of `holobase-bench`, as it was measured on 2026-12-27 at `649f942`. The numbers are the
/// middle of three runs.
#[derive(PartialEq)]
pub struct Case {
    pub name: &'static str,
    pub unit: Unit,
    pub holobase: u32,
    /// In the order of `Other`. If its three runs were too far apart, it is left out.
    others: [Option<Taken>; 3],
}

impl Case {
    /// Get, list, scan and threads.
    #[rustfmt::skip]
    pub const READS: [Self; 10] = [
        Self { name: "get: whole record by id", unit: Unit::Nanoseconds, holobase: 436, others: [Taken::new(627, 1.42, 1.42, 1.44), Taken::new(449, 1.0, 0.99, 1.01), Taken::new(404, 0.93, 0.89, 0.95)] },
        Self { name: "get: one field by id", unit: Unit::Nanoseconds, holobase: 271, others: [Taken::new(366, 1.33, 1.28, 1.35), Taken::new(348, 1.27, 1.27, 1.28), Taken::new(399, 1.48, 1.35, 1.5)] },
        Self { name: "get: whole record, a transaction each", unit: Unit::Nanoseconds, holobase: 1070, others: [Taken::new(3200, 2.98, 2.97, 3.0), Taken::new(922, 0.86, 0.85, 0.87), Taken::new(893, 0.83, 0.83, 0.85)] },
        Self { name: "get: whole record by unique index", unit: Unit::Nanoseconds, holobase: 833, others: [Taken::new(1130, 1.34, 1.32, 1.36), Taken::new(847, 1.02, 1.01, 1.02), Taken::new(771, 0.92, 0.91, 0.94)] },
        Self { name: "list: scores of a team of 100", unit: Unit::Nanoseconds, holobase: 26_110, others: [Taken::new(27_650, 1.06, 1.06, 1.1), Taken::new(30_830, 1.17, 1.17, 1.18), Taken::new(37_810, 1.38, 1.27, 1.45)] },
        Self { name: "list: newest 20 by index", unit: Unit::Nanoseconds, holobase: 6490, others: [Taken::new(6600, 1.03, 1.01, 1.04), Taken::new(6340, 0.98, 0.97, 0.99), Taken::new(6270, 0.97, 0.97, 0.99)] },
        Self { name: "list: newest 50 of a channel", unit: Unit::Nanoseconds, holobase: 5290, others: [Taken::new(6300, 1.18, 1.18, 1.2), Taken::new(5070, 0.95, 0.94, 0.96), Taken::new(4450, 0.85, 0.85, 0.85)] },
        Self { name: "scan: every field, per user", unit: Unit::Nanoseconds, holobase: 81, others: [Taken::new(157, 1.94, 1.92, 1.97), Taken::new(79, 0.95, 0.95, 0.98), Taken::new(158, 1.94, 1.92, 2.0)] },
        Self { name: "scan: sum of one field, per user", unit: Unit::Nanoseconds, holobase: 53, others: [Taken::new(33, 0.61, 0.6, 0.63), Taken::new(80, 1.48, 1.47, 1.51), Taken::new(155, 2.89, 2.87, 2.93)] },
        Self { name: "threads: get by id, 4 threads beside a writer", unit: Unit::Nanoseconds, holobase: 123, others: [Taken::new(2600, 20.99, 20.35, 21.21), Taken::new(124, 1.01, 1.01, 1.01), Taken::new(119, 0.96, 0.95, 0.98)] },
    ];

    /// Insert, load, change, remove and file.
    #[rustfmt::skip]
    pub const WRITES: [Self; 9] = [
        Self { name: "insert: commit of 1 record with 3 indexes", unit: Unit::Nanoseconds, holobase: 831_380, others: [Taken::new(332_300, 0.4, 0.4, 0.4), Taken::new(812_430, 0.98, 0.98, 0.98), Taken::new(813_660, 0.99, 0.98, 0.99)] },
        Self { name: "insert: bytes written by such a commit", unit: Unit::Bytes, holobase: 66_580, others: [Taken::new(24_700, 0.37, 0.37, 0.37), Taken::new(66_580, 1.0, 1.0, 1.0), Taken::new(66_580, 1.0, 1.0, 1.0)] },
        Self { name: "load: record with 3 indexes", unit: Unit::Nanoseconds, holobase: 3800, others: [Taken::new(2580, 0.68, 0.67, 0.7), Taken::new(3750, 0.99, 0.98, 0.99), Taken::new(3620, 0.95, 0.95, 0.96)] },
        Self { name: "load: small record with a random 32-byte key", unit: Unit::Nanoseconds, holobase: 748, others: [Taken::new(821, 1.1, 1.09, 1.11), Taken::new(738, 0.99, 0.99, 1.0), Taken::new(728, 0.98, 0.98, 0.98)] },
        Self { name: "change: one indexed field, 1000 per commit", unit: Unit::Nanoseconds, holobase: 24_760, others: [Taken::new(41_550, 1.69, 1.66, 1.69), Taken::new(24_970, 1.02, 0.99, 1.02), Taken::new(24_660, 1.0, 0.98, 1.02)] },
        Self { name: "remove: record with 3 indexes, 1000 per commit", unit: Unit::Nanoseconds, holobase: 32_800, others: [Taken::new(66_300, 2.03, 2.01, 2.04), Taken::new(32_710, 1.0, 1.0, 1.01), Taken::new(32_750, 1.0, 1.0, 1.01)] },
        Self { name: "file: open, get one record, close", unit: Unit::Nanoseconds, holobase: 1_670_000, others: [Taken::new(1_580_000, 0.93, 0.86, 0.93), Taken::new(1_520_000, 0.92, 0.88, 0.93), None] },
        Self { name: "file: open and add an index, per record", unit: Unit::Nanoseconds, holobase: 1510, others: [Taken::new(439, 0.29, 0.29, 0.29), Taken::new(1590, 1.05, 1.05, 1.05), Taken::new(1690, 1.13, 1.11, 1.13)] },
        Self { name: "file: size per record after replacing half of them", unit: Unit::Bytes, holobase: 713, others: [Taken::new(324, 0.45, 0.45, 0.45), Taken::new(713, 1.0, 1.0, 1.0), Taken::new(713, 1.0, 1.0, 1.0)] },
    ];

    pub fn all() -> impl Iterator<Item = &'static Self> {
        Self::READS.iter().chain(&Self::WRITES)
    }

    pub fn taken_by(&self, other: Other) -> Option<&Taken> {
        self.others[other as usize].as_ref()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Unit {
    Nanoseconds,
    Bytes,
}

impl Unit {
    pub fn show(self, amount: u32) -> String {
        let thousands = f64::from(amount) / 1000.0;
        match (self, amount) {
            (Self::Nanoseconds, ..1000) => format!("{amount} ns"),
            (Self::Nanoseconds, ..1_000_000) => format!("{thousands:.2} µs"),
            (Self::Nanoseconds, _) => format!("{:.2} ms", thousands / 1000.0),
            (Self::Bytes, ..1000) => format!("{amount} B"),
            (Self::Bytes, _) => format!("{thousands:.2} kB"),
        }
    }
}

/// What holobase is compared with.
#[derive(Clone, Copy, PartialEq)]
pub enum Other {
    Sqlite,
    Rkyv,
    Bincode,
}

impl Other {
    pub const ALL: [Self; 3] = [Self::Sqlite, Self::Rkyv, Self::Bincode];

    pub fn name(self) -> &'static str {
        match self {
            Self::Sqlite => "SQLite",
            Self::Rkyv => "redb + rkyv",
            Self::Bincode => "redb + bincode",
        }
    }
}

/// What the other one took for a case, and how many times holobase's that is. Above 1,
/// holobase is better.
#[derive(PartialEq)]
pub struct Taken {
    pub amount: u32,
    pub times: f64,
    /// The lowest and the highest of the three runs.
    runs: [f64; 2],
}

#[derive(PartialEq)]
pub enum Verdict {
    Worse,
    Same,
    Better,
}

impl Taken {
    const fn new(amount: u32, times: f64, lowest: f64, highest: f64) -> Option<Self> {
        Some(Self {
            amount,
            times,
            runs: [lowest, highest],
        })
    }

    pub fn verdict(&self) -> Verdict {
        match self.times {
            0.905..=1.105 => Verdict::Same,
            ..1.0 => Verdict::Worse,
            _ => Verdict::Better,
        }
    }

    /// "1.4 times faster"
    pub fn result(&self, unit: Unit) -> String {
        if self.verdict() == Verdict::Same {
            return "about the same".into();
        }
        let times = if self.times > 1.0 {
            self.times
        } else {
            1.0 / self.times
        };
        format!("{} times {}", Self::rounded(times), self.word(unit))
    }

    /// "1.4 to 1.5", where the runs differ.
    pub fn spread(&self) -> Option<String> {
        let [lowest, highest] = self.runs;
        let [least, most] = if self.times > 1.0 {
            [lowest, highest]
        } else {
            [1.0 / highest, 1.0 / lowest]
        }
        .map(Self::rounded);
        (self.verdict() != Verdict::Same && least != most).then(|| format!("{least} to {most}"))
    }

    pub fn word(&self, unit: Unit) -> &'static str {
        match (unit, self.times > 1.0) {
            (Unit::Nanoseconds, true) => "faster",
            (Unit::Nanoseconds, false) => "slower",
            (Unit::Bytes, true) => "smaller",
            (Unit::Bytes, false) => "larger",
        }
    }

    fn rounded(times: f64) -> String {
        if times >= 9.95 {
            format!("{times:.0}")
        } else {
            // 1.45 is stored as a little less, and still becomes 1.5.
            format!("{:.1}", (times * 10.0 + 1e-6).round() / 10.0)
        }
    }
}

/// The ends and the marks above the bars.
#[component]
pub fn Scale(worse: &'static str, better: &'static str) -> Element {
    rsx! {
        div { class: "ends",
            span { "← {worse}" }
            span { "{better} →" }
        }
        // Where the lines of a track are, in `main.css`.
        div { class: "marks",
            for (at, times) in [(18.8, "10×"), (40.6, "2×"), (50.0, "1×"), (59.4, "2×"), (81.2, "10×")] {
                span { style: "left: {at}%", "{times}" }
            }
        }
    }
}

/// A bar from the middle to the right where holobase is better, and to the left where it is worse.
#[component]
pub fn Track(times: f64) -> Element {
    // Half of the track is 40 times, and each doubling is as long as the last.
    let end = 50.0 * times.ln() / 40_f64.ln();

    rsx! {
        span { class: "track", aria_hidden: "true",
            span { style: "left: {50.0 + end.min(0.0):.1}%; width: {end.abs():.1}%" }
        }
    }
}
