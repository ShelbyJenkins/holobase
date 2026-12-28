//! Holobase Bench
//! ===============
//!
//! Compares holobase with SQLite and with redb alone, or two versions of holobase with each other.

mod cases;
mod data;
mod holobase;
mod players;
mod redb;
mod report;
mod sqlite;
mod store;
mod system;
mod tatp;
mod ycsb;

use crate::{
    cases::*, data::*, holobase::Holobase, redb::*, report::*, sqlite::Sqlite, store::*, system::*,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
};

// `.cargo/config.toml` sets it, and cargo only reads that when it is started in this
// package. Without it SQLite flushes more than holobase does.
#[cfg(target_os = "linux")]
const _: () = assert!(
    option_env!("LIBSQLITE3_FLAGS").is_some(),
    "run cargo in the folder of holobase-bench"
);

fn main() -> ExitCode {
    if cfg!(debug_assertions) {
        eprintln!("Without `--release` the times mean nothing.");
        return ExitCode::from(2);
    }
    let mut args = std::env::args().skip(1).peekable();
    if args.next_if_eq("--crash").is_some() {
        Contestants::write_and_crash(args);
    }
    let Some(args) = Args::parse(args) else {
        eprintln!("{}", Args::USAGE);
        return ExitCode::from(2);
    };
    let Some(old) = &args.against else {
        args.run();
        return ExitCode::SUCCESS;
    };

    match args.compare(old) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::from(2)
        }
    }
}

struct Args {
    word: String,
    rows: u64,
    dir: PathBuf,
    is_quick: bool,
    save: Option<PathBuf>,
    against: Option<PathBuf>,
}

impl Args {
    const USAGE: &'static str = "\
Compares holobase with SQLite and with redb alone. All store the same records, do the same
work and promise the same: a commit has reached the disk when it returns.

cargo run --release -- [WORD] [OPTIONS]

  WORD               run only the cases that have this in their name
  --quick            for a look while working on holobase: only 3 rounds, --rows 20000 and
                     one set-up of SQLite. With a WORD like `get` it takes a few seconds.
  --against PROGRAM  run an older build of this program and this one in turns, 7 times
                     each, and fail if a case got over 5% slower (or 2% larger) every
                     time. Copy the old one out of `target` first. Goes with --quick.
  --rows N           workload scale, at least 20000 (100000). Player cases start with
                     one player per ten rows.
  --dir FOLDER       where to put the databases (the system's temporary folder). Ctrl+C
                     leaves them there.
  --save FILE        write every round to a file. Cannot be used with --against.

With `cargo run --release --features published -- [WORD] [OPTIONS]` it runs the cases of
published benchmarks instead of our own: TATP, YCSB, and the player of the Rust serialization
benchmark.

Not measured: memory use (each may keep 1 GiB), several threads that write at once,
databases larger than the memory, files that the system has not cached, several programs
with one file, large values.";

    fn parse(mut args: impl Iterator<Item = String>) -> Option<Self> {
        let mut rows = None;
        let mut parsed = Self {
            word: String::new(),
            rows: 100_000,
            dir: std::env::temp_dir(),
            is_quick: false,
            save: None,
            against: None,
        };
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--rows" => rows = Some(args.next()?.parse().ok()?),
                "--dir" => parsed.dir = args.next()?.into(),
                "--quick" => parsed.is_quick = true,
                "--save" => parsed.save = Some(args.next()?.into()),
                // Windows would look for a bare name next to this program first.
                "--against" => parsed.against = Some(std::path::absolute(args.next()?).ok()?),
                option if option.starts_with('-') || !parsed.word.is_empty() => return None,
                _ => parsed.word = arg,
            }
        }
        if parsed.against.is_some() && parsed.save.is_some() {
            eprintln!("--save cannot be used with --against.");
            return None;
        }
        if parsed.is_quick {
            parsed.rows = Data::MIN_ROWS;
        }
        parsed.rows = rows.unwrap_or(parsed.rows);
        if parsed.rows < Data::MIN_ROWS {
            return None;
        }
        // Without a case there is nothing to run, and nothing that could get worse.
        parsed.cases().next()?;

        Some(parsed)
    }

    /// The numbers of the chosen cases.
    fn cases(&self) -> impl Iterator<Item = (usize, &'static Case<Holobase>)> {
        let cases = Case::<Holobase>::ALL.iter().enumerate();

        cases.filter(|(_, case)| case.name.contains(&self.word))
    }

    fn run(&self) {
        let folder = Folder::new(&self.dir);
        let mut file = Run::workload(self.rows);
        if self.is_quick {
            print!("{file}");
        }
        file += &format!("{}\n{}\n", System::describe(), Holobase::describe());
        file += &format!("{}\n", Sqlite::describe(&folder.0));
        let flush = System::flush_time(&folder.0);
        file += &format!("a flush of 4 KiB takes {}\n", Unit::Nanoseconds.show(flush));
        if !self.is_quick {
            println!("{file}");
        }
        if flush < 20_000.0 {
            println!("That is too fast for a disk, so commits cost less here than elsewhere.\n");
        }

        let data = Data::new(self.rows);
        let mut setups = Setup::ALL.to_vec();
        if self.is_quick {
            setups.truncate(Setup::QUICK);
        }
        if cfg!(feature = "published") {
            setups.retain(|setup| !setup.is_redb());
        }
        let contestants = Contestants::new(&folder.0, &setups, &data);
        Measured::print_head();
        for (at, case) in self.cases() {
            let rounds = if self.is_quick {
                case.rounds.min(3)
            } else {
                case.rounds
            };
            let measured = contestants.measure(at, case, rounds);
            measured.print();
            measured.save(&mut file);
            if let Some(save) = &self.save {
                fs::write(save, &file).unwrap();
            }
        }
        let notes = if self.is_quick {
            Measured::QUICK_NOTES
        } else if cfg!(feature = "published") {
            Measured::PUBLISHED_NOTES
        } else {
            Measured::OWN_NOTES
        };
        println!("\n{notes}");
        if !self.is_quick {
            println!("\n{}", Measured::NOTES);
        }
    }

    /// Returns how many cases got worse since the old program.
    fn compare(&self, old: &Path) -> Result<usize, String> {
        const PAIRS: usize = 7;

        let folder = Folder::new(&self.dir);
        let new = std::env::current_exe().unwrap();
        if fs::read(old).ok() == fs::read(&new).ok() {
            eprintln!("Both programs are the same, so this only shows how much the times vary.");
        }
        let mut run_number = 0;
        let mut run = |program: &Path| {
            run_number += 1;
            let file = folder.0.join(format!("run-{run_number}"));
            let mut child = Command::new(program);
            child
                .arg(&self.word)
                .args(["--quick", "--rows", &self.rows.to_string()]);
            child.arg("--dir").arg(&folder.0).arg("--save").arg(&file);
            let status = child
                .stdout(Stdio::null())
                .status()
                .map_err(|err| format!("{}: {err}", program.display()))?;
            if !status.success() {
                return Err(format!(
                    "{} failed, or has none of these cases",
                    program.display()
                ));
            }
            Run::load(&file, self.rows).map_err(|err| format!("{}: {err}", program.display()))
        };
        let pair = |at| {
            eprintln!("pair {} of {PAIRS}", at + 1);
            let pair = if at % 2 == 0 {
                Pair {
                    old: run(old)?,
                    new: run(&new)?,
                }
            } else {
                let new = run(&new)?;
                Pair {
                    old: run(old)?,
                    new,
                }
            };
            Ok(pair)
        };
        let pairs = (0..PAIRS).map(pair).collect::<Result<Vec<_>, String>>()?;
        print!("{}", Run::workload(self.rows));
        Pair::print_head();

        let (mut compared, mut skipped, mut worse) = (0, 0, 0);
        for (_, case) in self.cases() {
            if let Some(is_worse) = Pair::print(&pairs, case.name, case.unit) {
                compared += 1;
                worse += usize::from(is_worse);
            } else {
                skipped += 1;
            }
        }
        println!("{compared} compared, {skipped} skipped, {worse} worse");
        if compared == 0 {
            return Err("The programs have no comparable cases.".into());
        }
        Ok(worse)
    }
}

/// A folder that is removed at the end, also after a panic.
struct Folder(PathBuf);

impl Folder {
    fn new(dir: &Path) -> Self {
        let folder = dir.join(format!("holobase-bench-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();

        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if let Err(err) = fs::remove_dir_all(&self.0) {
            eprintln!("{} is still there: {err}", self.0.display());
        }
    }
}

/// The databases in all of their set-ups.
struct Contestants<'data>(Vec<(Setup, Box<dyn Contestant + 'data>)>);

impl<'data> Contestants<'data> {
    fn new(dir: &Path, setups: &[Setup], data: &'data Data) -> Self {
        let contestant = |setup: &Setup| -> (Setup, Box<dyn Contestant + 'data>) {
            match setup {
                Setup::RedbBincode => (
                    *setup,
                    Box::new(Bench::<Redb<Bincode>>::new(dir, *setup, data)),
                ),
                Setup::RedbRkyv => (
                    *setup,
                    Box::new(Bench::<Redb<Rkyv>>::new(dir, *setup, data)),
                ),
                Setup::Holobase => (*setup, Box::new(Bench::<Holobase>::new(dir, *setup, data))),
                _ => (*setup, Box::new(Bench::<Sqlite>::new(dir, *setup, data))),
            }
        };

        Self(setups.iter().map(contestant).collect())
    }

    fn measure(&self, at: usize, case: &Case<Holobase>, rounds: usize) -> Measured {
        let contestants = self
            .0
            .iter()
            .filter(|(setup, _)| case.setups.contains(setup));
        let mut contestants = Vec::from_iter(contestants);
        let mut measured = Measured {
            case: case.name,
            unit: case.unit,
            setups: contestants
                .iter()
                .map(|(setup, _)| (*setup, Rounds(vec![])))
                .collect(),
        };
        // Round 0 warms up and does not count. Numbers of bytes need none.
        let first = usize::from(case.unit == Unit::Bytes);
        for round in first..=rounds {
            let mut answer = None;
            for (setup, contestant) in &contestants {
                let sample = contestant.run(at, round);
                let expected = *answer.get_or_insert(sample.answer);
                assert_eq!(
                    sample.answer,
                    expected,
                    "{} differs in `{}`",
                    setup.name(),
                    case.name
                );
                if round > 0 {
                    measured.rounds_mut(*setup).0.push(sample.value);
                }
            }
            // Nobody always comes first.
            contestants.reverse();
        }

        measured
    }

    /// What this program does when a case starts it to let it crash.
    fn write_and_crash(mut args: impl Iterator<Item = String>) -> ! {
        let mut next = || args.next().unwrap();
        let (setup, dir, rows) = (next(), PathBuf::from(next()), next());
        let data = Data::new(rows.parse().unwrap());
        if setup == Setup::Holobase.name() {
            Bench::<Holobase>::write_and_crash(&dir, Setup::Holobase, &data)
        } else if setup == Setup::RedbBincode.name() {
            Bench::<Redb<Bincode>>::write_and_crash(&dir, Setup::RedbBincode, &data)
        } else if setup == Setup::RedbRkyv.name() {
            Bench::<Redb<Rkyv>>::write_and_crash(&dir, Setup::RedbRkyv, &data)
        } else {
            Bench::<Sqlite>::write_and_crash(&dir, Setup::Sqlite, &data)
        }
    }
}
