//! Holobase Bench - Report
//! ========================
//!
//! Turns the times of all rounds into something to read.

use crate::{data::Data, players::Player, store::Setup};
use std::{fmt::Write, fs, path::Path};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Nanoseconds,
    Bytes,
}

impl Unit {
    pub fn show(self, value: f64) -> String {
        let units = match self {
            Self::Nanoseconds => ["ns", "us", "ms", "s"],
            Self::Bytes => ["B", "kB", "MB", "GB"],
        };
        let step = (value.max(1.0).log10() / 3.0).min(3.0) as usize;
        let digits = if step == 0 { 0 } else { 2 };

        format!(
            "{:.digits$} {}",
            value / 1000_f64.powi(step as i32),
            units[step]
        )
    }
}

/// What one case gave.
pub struct Measured {
    pub case: &'static str,
    pub unit: Unit,
    pub setups: Vec<(Setup, Rounds)>,
}

impl Measured {
    pub const QUICK_NOTES: &'static str = "\
One quick run can be off by a third, and by much more while other programs are busy. Run it
again if a number surprises you, and use --against to compare two versions of holobase.";
    pub const OWN_NOTES: &'static str = "\
redb + bincode: redb without holobase. Every read decodes the whole record.
redb + rkyv: redb without holobase. Every read checks the whole record and decodes nothing
that is not needed.
SQLite adds up by itself. With holobase and redb the program does that.
After a crash holobase and redb read all records and SQLite only its log, so that difference
grows with --rows.
The file of holobase doubles when it is full, so it can be 2 to 3 times as large as that of
SQLite, depending on the number of records.";
    pub const PUBLISHED_NOTES: &'static str = "\
We wrote these cases anew after the published rules, so these are no official results.
TATP has ten clients, here it is one. An insert or delete that finds nothing to do counts as
a transaction here, and those are about 7 of 10.
A player is one record in holobase, and about 50 rows in four tables in SQLite. With its
lists packed into one column SQLite would insert and get whole players much faster, but
could not have an index on what is in them.";
    pub const NOTES: &'static str = "\
The time of one operation is the middle of all rounds, and with several threads it is their
time divided by the operations of all of them. The ratio is the middle of the ratios of all
rounds, so it can differ from that of the two times. In brackets is the range that the true
ratio of this run is in with a probability of 95%. Another start of the program can differ
by more.

holobase and redb: only one program can use the file, with any number of threads.
SQLite relaxed: a power cut can undo the last commits (synchronous=NORMAL).
SQLite mapped: a disk error while reading ends the program (mmap_size=1 GiB).
SQLite exclusive: only one connection can use the file (locking_mode=EXCLUSIVE).
SQLite journal: reading and writing hold each other up (journal_mode=TRUNCATE).";

    fn rounds(&self, setup: Setup) -> &Rounds {
        let mut setups = self.setups.iter();

        &setups.find(|(other, _)| *other == setup).unwrap().1
    }

    pub fn rounds_mut(&mut self, setup: Setup) -> &mut Rounds {
        let mut setups = self.setups.iter_mut();

        &mut setups.find(|(other, _)| *other == setup).unwrap().1
    }

    pub fn print_head() {
        println!("{:<54}{:>10}{:>10}   holobase is", "", "holobase", "SQLite");
    }

    pub fn print(&self) {
        let [holobase, sqlite] = [Setup::Holobase, Setup::Sqlite].map(|setup| self.rounds(setup));
        let show = |rounds: &Rounds| self.unit.show(rounds.middle().median);
        println!(
            "{:<54}{:>10}{:>10}   {}",
            self.case,
            show(holobase),
            show(sqlite),
            self.verdict(sqlite)
        );
        for (setup, rounds) in &self.setups {
            let (name, time) = (setup.name(), show(rounds));
            if setup.is_redb() {
                println!("{name:>54}{:>10}{time:>10}   {}", "", self.verdict(rounds));
            } else if !matches!(setup, Setup::Holobase | Setup::Sqlite) {
                println!("{:<64}{time:>10}   {name}", "");
            }
        }
    }

    /// How holobase compares with another set-up.
    fn verdict(&self, other: &Rounds) -> String {
        let [better, worse] = match self.unit {
            Unit::Nanoseconds => ["faster", "slower"],
            Unit::Bytes => ["smaller", "larger"],
        };
        let Middle { low, median, high } = self.rounds(Setup::Holobase).ratio(other);
        if low > 1.0 {
            format!("{median:.2} times {better} ({low:.2} to {high:.2})")
        } else if high < 1.0 {
            let [low, median, high] = [high, median, low].map(f64::recip);
            format!("{median:.2} times {worse} ({low:.2} to {high:.2})")
        } else {
            format!("about the same ({low:.2} to {high:.2} times {better})")
        }
    }

    pub fn save(&self, file: &mut String) {
        for (setup, rounds) in &self.setups {
            write!(file, "{}\t{}", self.case, setup.name()).unwrap();
            for value in &rounds.0 {
                write!(file, "\t{value}").unwrap();
            }
            file.push('\n');
        }
    }
}

/// What a run of this program saved.
pub struct Run(String);

impl Run {
    /// The first line of the file. Only runs that did the same can be compared.
    pub fn workload(rows: u64) -> String {
        let (version, sqlite) = (Data::VERSION, rusqlite::version());
        let workload = if cfg!(feature = "published") {
            let players = Player::count(rows);
            format!("(published) at scale {rows} ({players} initial players)")
        } else {
            format!("(own) with {rows} records")
        };

        format!("workload {version} {workload} and SQLite {sqlite}\n")
    }

    pub fn load(path: &Path, rows: u64) -> Result<Self, &'static str> {
        let run = fs::read_to_string(path).map_err(|_| "no readable benchmark results")?;
        if !run.starts_with(&Self::workload(rows)) {
            return Err("different suite, workload version, row count or SQLite version");
        }

        Ok(Self(run))
    }

    /// Returns nothing if the program does not have the case.
    fn rounds(&self, case: &str, setup: Setup) -> Option<Rounds> {
        let start = format!("{case}\t{}\t", setup.name());
        let values = self.0.lines().find_map(|line| line.strip_prefix(&start))?;

        Some(Rounds(
            values
                .split('\t')
                .map(|value| value.parse().unwrap())
                .collect(),
        ))
    }

    /// How many times as long SQLite takes.
    fn ratio(&self, case: &str) -> Option<f64> {
        let holobase = self.rounds(case, Setup::Holobase)?;

        Some(holobase.ratio(&self.rounds(case, Setup::Sqlite)?).median)
    }
}

/// Runs of two programs right after each other.
pub struct Pair {
    pub old: Run,
    pub new: Run,
}

impl Pair {
    pub fn print_head() {
        println!("{:<54}{:>8}   in the {:<12}", "", "new/old", "single pairs");
    }

    /// Prints what changed in a case, and returns if it got worse. SQLite is the same in
    /// both programs, so it shows how fast the computer was.
    pub fn print(pairs: &[Self], case: &str, unit: Unit) -> Option<bool> {
        // By chance alone all of 7 pairs are on the same side of 1 once in 64 cases, and
        // much more rarely this far from it.
        let limit = match unit {
            Unit::Nanoseconds => 1.05,
            Unit::Bytes => 1.02,
        };
        let change = |pair: &Self| Some(pair.old.ratio(case)? / pair.new.ratio(case)?);
        let Some(mut changes) = pairs.iter().map(change).collect::<Option<Vec<_>>>() else {
            println!("{case:<54}{:>8}   missing from one or more runs", "");
            return None;
        };
        changes.sort_unstable_by(f64::total_cmp);
        let middle = changes[changes.len() / 2];
        let [least, .., most] = changes[..] else {
            unreachable!("there are several pairs");
        };
        let is_worse = least > limit;
        let verdict = match is_worse {
            true => "WORSE",
            _ if most < 1.0 / limit => "better",
            _ if middle > limit => "maybe worse",
            _ => "",
        };
        println!("{case:<54}{middle:>8.2}   {least:.2} to {most:.2}   {verdict}");

        Some(is_worse)
    }
}

/// The value of every round, in the order they ran.
pub struct Rounds(pub Vec<f64>);

/// The middle of some values, and between which two their true middle is with a
/// probability of over 95%. With less than 6 values these are the smallest and the largest.
struct Middle {
    low: f64,
    median: f64,
    high: f64,
}

impl Rounds {
    fn middle(&self) -> Middle {
        let mut sorted = self.0.clone();
        sorted.sort_unstable_by(f64::total_cmp);
        let outside = Self::outside(sorted.len());

        Middle {
            low: sorted[outside],
            median: sorted[sorted.len() / 2],
            high: sorted[sorted.len() - 1 - outside],
        }
    }

    /// How many of the sorted values on each side the true middle may be beyond with a
    /// probability of under 5%. It lies on either side of each value with the same
    /// probability, so the number of values below it follows a binomial distribution.
    fn outside(count: usize) -> usize {
        let mut probability = 2.0 * 0.5_f64.powi(count as i32);
        let mut total = 0.0;

        (0..count)
            .take_while(|below| {
                total += probability;
                probability *= (count - below) as f64 / (below + 1) as f64;
                total < 0.05
            })
            .count()
            .saturating_sub(1)
    }

    /// How many times as long the others took. Both ran right after each other in every
    /// round, so what slows the computer down for a while slows both down.
    fn ratio(&self, others: &Self) -> Middle {
        Self(
            others
                .0
                .iter()
                .zip(&self.0)
                .map(|(other, own)| other / own)
                .collect(),
        )
        .middle()
    }
}
