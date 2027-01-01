//! The fuzzer (HRD-001): generated programs through the product's front end,
//! each in a worker process, so that a program that ends its compiler ends no
//! run. It is submilli-tsc2's design (its D-080): an in-tree fuzzer on the
//! stable toolchain, whose inputs are made of a seed and a number alone.
//!
//! ```text
//! fuzz run [--seconds N] [--inputs N] [--from N] [--seed N] [--jobs N]
//!          [--corpus DIR]... [--keep DIR]
//! fuzz replay FILE...            # exercise replay files here, with backtraces
//! fuzz minimize FILE             # write FILE's shortest text that fails alike
//! fuzz show INPUT [--seed N] [--corpus DIR]...
//! fuzz selftest                  # the supervisor over workers that fail each way
//! ```
//!
//! The gate's run is `fuzz run --seconds 30` (`scripts/check.sh`, the stage
//! `fuzz`): the seed programs of `fuzz-seeds/` and the seed [`SEED`]. A longer
//! run takes more time, other seeds (`--seed`) and more seed programs
//! (`--corpus`); `docs/architecture.md`, "Fuzzing", has the commands. A run
//! that saw a defect says each kind once with its first inputs' replay files
//! (in `target/fuzz`, or `--keep`), and fails; so does one that exercised
//! nothing, or little of it past the parser.

mod child;
mod exercise;
mod input;
mod limits;
mod minimize;
mod mutate;
mod random;
mod stand_in;
mod supervise;
mod tokens;
mod vocabulary;
mod work;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use child::{Directory, UNDER};
use exercise::{Depth, Exerciser, Reach, keep_panics};
use input::{Input, Seeds};
use limits::Limits;
use supervise::{Plan, Report, supervise};
use work::{Share, work};

/// The gate's seed.
const SEED: u64 = 0x2027;
/// What an input may take, as submilli-tsc2's.
const LIMITS: Limits = Limits {
    time: Duration::from_secs(60),
    memory_kib: 2 * 1024 * 1024,
};

/// The seed programs that every run has.
fn seeds_directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fuzz-seeds")
}

/// The options of the command line, and what is no option.
struct Options {
    seconds: Option<u64>,
    inputs: Option<u64>,
    from: u64,
    seed: u64,
    jobs: usize,
    corpora: Vec<PathBuf>,
    keep: PathBuf,
    /// The directory of the process that started this one (`child`).
    under: Option<PathBuf>,
    rest: Vec<String>,
}

impl Options {
    fn read(args: impl Iterator<Item = String>) -> Result<Self, String> {
        let cores = std::thread::available_parallelism().map_or(4, usize::from);
        let mut options = Self {
            seconds: None,
            inputs: None,
            from: 0,
            seed: SEED,
            jobs: cores,
            corpora: Vec::new(),
            keep: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/fuzz"),
            under: None,
            rest: Vec::new(),
        };
        let mut args = args;
        while let Some(name) = args.next() {
            if !name.starts_with("--") {
                options.rest.push(name);
                continue;
            }
            let value = args.next().ok_or_else(|| format!("{name} needs a value"))?;
            match name.as_str() {
                "--seconds" => options.seconds = Some(number(&value)?),
                "--inputs" => options.inputs = Some(number(&value)?),
                "--from" => options.from = number(&value)?,
                "--seed" => options.seed = number(&value)?,
                "--jobs" => {
                    options.jobs = usize::try_from(number(&value)?.max(1)).unwrap_or(1);
                }
                "--corpus" => options.corpora.push(PathBuf::from(value)),
                "--keep" => options.keep = PathBuf::from(value),
                UNDER => options.under = Some(PathBuf::from(value)),
                _ => return Err(format!("unknown option {name}")),
            }
        }
        Ok(options)
    }

    fn seeds(&self) -> Result<Seeds, String> {
        let mut directories = vec![seeds_directory()];
        directories.extend(self.corpora.iter().cloned());
        Seeds::read(&directories)
    }
}

/// A number, in decimal or as `0x…`.
fn number(text: &str) -> Result<u64, String> {
    match text.strip_prefix("0x") {
        Some(digits) => u64::from_str_radix(digits, 16),
        None => text.parse(),
    }
    .map_err(|error| format!("{text}: {error}"))
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let ended = Options::read(args).and_then(|options| {
        if options.under.is_some() {
            child::end_with_the_starter();
        }
        obey(&command, &options)
    });
    match ended {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("fuzz: {message}");
            ExitCode::from(2)
        }
    }
}

/// Whether what `command` ran is as it should be.
fn obey(command: &str, options: &Options) -> Result<bool, String> {
    match command {
        "run" => run(options),
        "replay" => replay(options),
        "minimize" => minimize::minimize(&options.rest),
        "show" => show(options),
        "work" => {
            let directory = options.under.as_deref().ok_or("a worker needs its place")?;
            work(&options.seeds()?, share(&options.rest)?, directory).map(|()| true)
        }
        "selftest" => stand_in::selftest(),
        "stand-in" => {
            stand_in::work(share(&options.rest)?);
            Ok(true)
        }
        _ => Err(
            "usage: fuzz run | replay FILE... | minimize FILE | show INPUT | selftest".to_string(),
        ),
    }
}

fn run(options: &Options) -> Result<bool, String> {
    if options.seconds.is_none() && options.inputs.is_none() {
        return Err("run needs --seconds or --inputs".to_string());
    }
    let seeds = options.seeds()?;
    let mut worker = vec!["work".to_string()];
    for corpus in &options.corpora {
        worker.extend(["--corpus".to_string(), corpus.display().to_string()]);
    }
    let plan = Plan {
        seed: options.seed,
        jobs: options.jobs,
        first: options.from,
        end: options
            .inputs
            .map_or(u64::MAX, |inputs| options.from.saturating_add(inputs)),
        time: Duration::from_secs(options.seconds.unwrap_or(u64::MAX)),
        limits: LIMITS,
        kept_in: options.keep.clone(),
        worker,
    };
    let report = supervise(&plan, |input| seeds.input(options.seed, input).to_replay())?;
    Ok(is_clean(&report, options.seed))
}

/// Says what a run saw; whether it is one with no defect that exercised
/// what it is for.
fn is_clean(report: &Report, seed: u64) -> bool {
    println!(
        "fuzz: {} inputs of seed {seed:#x}: {:?}",
        report.exercised, report.reached
    );
    for failure in report.failures.values() {
        let inputs = failure.inputs.len();
        println!("fuzz: {inputs} x {}", failure.message);
    }
    let of = |reach: Reach| report.reached.get(reach.name()).copied().unwrap_or(0);
    // An input with a syntax error is not checked: a quarter at least must be,
    // or a change of the mutations made the run say nothing of the checker.
    let is_checked = (of(Reach::Errors) + of(Reach::Compiled)) * 4 >= report.exercised.max(1);
    if !is_checked {
        println!("fuzz: less than a quarter of the inputs was checked");
    }
    report.failures.is_empty() && is_checked
}

fn replay(options: &Options) -> Result<bool, String> {
    let own = options.under.is_none().then(Directory::new).transpose()?;
    let under = options
        .under
        .as_deref()
        .or(own.as_ref().map(Directory::path));
    let exerciser = Exerciser::new(under.ok_or("no directory for the files")?)?;
    keep_panics(false);
    let mut is_clean = true;
    for file in &options.rest {
        let text = std::fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
        match exerciser.exercise(&Input::of_replay(&text), Depth::Whole) {
            Ok(reach) => println!("{file}: {}", reach.name()),
            Err(defect) => {
                is_clean = false;
                println!("{file}: {defect}");
            }
        }
    }
    Ok(is_clean)
}

fn show(options: &Options) -> Result<bool, String> {
    let seeds = options.seeds()?;
    for input in &options.rest {
        println!("{}", seeds.input(options.seed, number(input)?).to_replay());
    }
    Ok(true)
}

/// The share of a worker, from its last arguments.
fn share(rest: &[String]) -> Result<Share, String> {
    let numbers = rest
        .iter()
        .map(|text| number(text))
        .collect::<Result<Vec<_>, _>>()?;
    match numbers[..] {
        [seed, first, stride, end] => Ok(Share {
            seed,
            first,
            stride,
            end,
        }),
        _ => Err("a worker needs its share".to_string()),
    }
}
