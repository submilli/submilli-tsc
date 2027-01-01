//! The supervisor of the fuzzer: it runs the workers (`work`), ends one whose
//! input runs too long or takes too much memory, starts another in the place
//! of one that died, and keeps a replay file of each input that failed.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use crate::child::{self, Directory};
use crate::exercise::Reach;
use crate::limits::{Limits, Watch};
use crate::work::{Event, Share};

/// What a run is to do.
pub struct Plan {
    pub seed: u64,
    pub jobs: usize,
    /// The input that it starts with, and the one it ends before.
    pub first: u64,
    pub end: u64,
    /// How long it runs, where the inputs do not end before.
    pub time: Duration,
    pub limits: Limits,
    /// Where the replay files go.
    pub kept_in: PathBuf,
    /// The arguments of a worker that say what it exercises.
    pub worker: Vec<String>,
}

/// The inputs that failed alike.
#[derive(Debug)]
pub struct Failure {
    pub message: String,
    pub inputs: BTreeSet<u64>,
}

/// What a run saw.
#[derive(Debug, Default)]
pub struct Report {
    pub exercised: u64,
    pub reached: BTreeMap<&'static str, u64>,
    /// The failures, by what they have in common (`signature`).
    pub failures: BTreeMap<String, Failure>,
}

/// How many inputs of one failure have a replay file.
const KEPT: usize = 3;
/// How often the workers' time and memory are looked at.
const LOOK_EVERY: Duration = Duration::from_millis(500);
/// The part of an input's time after which the end of the run waits for it: an
/// input that hangs is seen in a run that is shorter than that time.
const LATE: u32 = 12;

/// A worker as its supervisor has it. It is killed when this is dropped.
struct Worker {
    process: Child,
    errors: Option<std::thread::JoinHandle<String>>,
    at: Option<(u64, Watch)>,
    /// The first input after those that it was given and has begun.
    next: u64,
    /// The input that the supervisor killed it at, and why. What it still
    /// said then is not heard.
    killed: Option<(u64, String)>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// What a worker's output says: an event, or its end.
type Said = (usize, Option<Event>);

/// Runs `plan`; `replay` is the replay file's text of an input.
///
/// # Errors
///
/// A worker that cannot start or dies before its first input, or a replay
/// file that cannot be written.
pub fn supervise(plan: &Plan, replay: impl Fn(u64) -> String) -> Result<Report, String> {
    let directory = Directory::new()?;
    let (sender, receiver) = channel();
    let started = Instant::now();
    let mut run = Run {
        plan,
        replay,
        directory: &directory,
        sender,
        workers: BTreeMap::new(),
        report: Report::default(),
    };
    for slot in 0..plan.jobs {
        let first = plan.first + u64::try_from(slot).unwrap_or(0);
        run.start(slot, first)?;
    }
    run.listen(&receiver, started)?;
    Ok(run.report)
}

struct Run<'p, R> {
    plan: &'p Plan,
    replay: R,
    /// Where the workers' files go.
    directory: &'p Directory,
    sender: Sender<Said>,
    workers: BTreeMap<usize, Worker>,
    report: Report,
}

impl<R: Fn(u64) -> String> Run<'_, R> {
    /// Starts a worker at the input `first`, in the place `slot`.
    fn start(&mut self, slot: usize, first: u64) -> Result<(), String> {
        if first >= self.plan.end {
            return Ok(());
        }
        let share = Share {
            seed: self.plan.seed,
            first,
            stride: u64::try_from(self.plan.jobs).unwrap_or(1),
            end: self.plan.end,
        };
        let mut args = self.plan.worker.clone();
        args.extend(
            [share.seed, share.first, share.stride, share.end].map(|number| number.to_string()),
        );
        let mut process = child::start(self.directory.path(), &args, Stdio::piped())?;
        if let Some(output) = process.stdout.take() {
            let sender = self.sender.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(output).lines().map_while(Result::ok) {
                    if let Some(event) = Event::of_line(&line)
                        && sender.send((slot, Some(event))).is_err()
                    {
                        return;
                    }
                }
                let _ = sender.send((slot, None));
            });
        }
        let errors = process.stderr.take().map(|mut errors| {
            std::thread::spawn(move || {
                let mut bytes = Vec::new();
                let _ = errors.read_to_end(&mut bytes);
                String::from_utf8_lossy(&bytes).into_owned()
            })
        });
        let worker = Worker {
            process,
            errors,
            at: None,
            next: first,
            killed: None,
        };
        self.workers.insert(slot, worker);
        Ok(())
    }

    /// Hears the workers until all ended, or the time is over and no input
    /// is late.
    fn listen(&mut self, receiver: &Receiver<Said>, started: Instant) -> Result<(), String> {
        let mut looked = Instant::now();
        while !self.workers.is_empty() {
            if started.elapsed() >= self.plan.time {
                while let Ok((slot, Some(event))) = receiver.try_recv() {
                    self.hear(slot, event)?;
                }
                self.leave_out_all_but_the_late();
            }
            match receiver.recv_timeout(Duration::from_millis(50)) {
                Ok((slot, Some(event))) => self.hear(slot, event)?,
                Ok((slot, None)) => self.ended(slot)?,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if looked.elapsed() >= LOOK_EVERY {
                looked = Instant::now();
                self.look();
            }
        }
        Ok(())
    }

    /// Ends the workers that are at no input, or not long at one.
    fn leave_out_all_but_the_late(&mut self) {
        let late = self.plan.limits.time / LATE;
        self.workers.retain(|_, worker| {
            let id = worker.process.id();
            let is_late = |(_, watch): &mut (u64, Watch)| watch.taken(id) >= late;
            worker.killed.is_some() || worker.at.as_mut().is_some_and(is_late)
        });
    }

    fn hear(&mut self, slot: usize, event: Event) -> Result<(), String> {
        let Some(worker) = self
            .workers
            .get_mut(&slot)
            .filter(|worker| worker.killed.is_none())
        else {
            return Ok(());
        };
        match event {
            Event::Started(input) => {
                worker.at = Some((input, Watch::new()));
                worker.next = input.saturating_add(u64::try_from(self.plan.jobs).unwrap_or(1));
            }
            Event::Ended(reach) => {
                worker.at = None;
                self.reached(reach);
            }
            Event::Failed(message) => {
                if let Some((input, _)) = worker.at.take() {
                    self.failed(input, message)?;
                }
            }
        }
        Ok(())
    }

    fn reached(&mut self, reach: Reach) {
        self.report.exercised += 1;
        *self.report.reached.entry(reach.name()).or_default() += 1;
    }

    /// The end of a worker's output: of its inputs, or its death at one.
    fn ended(&mut self, slot: usize) -> Result<(), String> {
        let Some(mut worker) = self.workers.remove(&slot) else {
            return Ok(());
        };
        let status = worker.process.wait().map_err(|error| error.to_string())?;
        let errors = worker
            .errors
            .take()
            .and_then(|errors| errors.join().ok())
            .unwrap_or_default();
        let next = worker.next;
        if let Some((input, message)) = worker.killed.take() {
            self.failed(input, message)?;
            return self.start(slot, next);
        }
        let Some((input, _)) = worker.at else {
            return if status.success() {
                Ok(())
            } else {
                Err(format!("a worker failed at no input: {status}\n{errors}"))
            };
        };
        let last = errors.lines().rev().find(|line| !line.trim().is_empty());
        let message = format!("death: {status}: {}", last.unwrap_or("no message"));
        self.failed(input, message)?;
        self.start(slot, next)
    }

    /// Kills each worker whose input passes a limit.
    fn look(&mut self) {
        for worker in self.workers.values_mut() {
            let id = worker.process.id();
            if let Some((input, watch)) = &mut worker.at
                && worker.killed.is_none()
                && let Some(passed) = watch.passed(id, self.plan.limits)
            {
                worker.killed = Some((*input, passed));
                let _ = worker.process.kill();
            }
        }
    }

    /// Records that `input` failed, with its replay file where it is one of
    /// the first to fail so.
    fn failed(&mut self, input: u64, message: String) -> Result<(), String> {
        self.report.exercised += 1;
        let signature = signature(&message);
        let name = file_name(&signature, input);
        let failure = self
            .report
            .failures
            .entry(signature)
            .or_insert_with(|| Failure {
                message,
                inputs: BTreeSet::new(),
            });
        failure.inputs.insert(input);
        if failure.inputs.len() > KEPT {
            return Ok(());
        }
        let path = self.plan.kept_in.join(name);
        println!(
            "fuzz: input {input}: {}\n  {}",
            failure.message,
            path.display()
        );
        write(&path, &(self.replay)(input))
    }
}

/// What a panic's message has before its place.
const PANICKED_AT: &str = "panicked at ";

fn write(path: &Path, text: &str) -> Result<(), String> {
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(path, text))
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// What the failures of one cause have in common: the message without its
/// numbers and quoted texts, which are the program's, but for the place of a
/// panic, which is the compiler's.
pub fn signature(message: &str) -> String {
    let after_place = message.find(PANICKED_AT).map_or(0, |at| {
        let place = at + PANICKED_AT.len();
        let length = message[place..].find(char::is_whitespace);
        length.map_or(message.len(), |length| place + length)
    });
    let (place, said) = message.split_at(after_place);
    let mut signature = place.to_string();
    let mut quoted = None;
    for character in said.chars() {
        match quoted {
            Some(quote) if character == quote => quoted = None,
            Some(_) => continue,
            None if matches!(character, '"' | '`') => quoted = Some(character),
            None => {}
        }
        if character.is_ascii_digit() {
            if !signature.ends_with('#') {
                signature.push('#');
            }
        } else {
            signature.push(character);
        }
    }
    signature
}

/// The replay file's name of `input`: the letters of the failure, short, and
/// the input's number.
fn file_name(signature: &str, input: u64) -> String {
    let mut name = String::new();
    for word in signature
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        if name.len() + word.len() > 80 {
            break;
        }
        let _ = write!(name, "{word}-");
    }
    format!("{name}{input}.ts")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signature_leaves_out_what_is_the_program_s() {
        assert_eq!(
            signature("internal: node 12 of \"a b\" at `x1`, 3.5"),
            "internal: node # of \"\" at ``, #.#"
        );
        assert_eq!(
            signature("panic: panicked at a/b2.rs:10:7: index 4"),
            "panic: panicked at a/b2.rs:10:7: index #"
        );
        assert_eq!(file_name("panic: a/b.rs:#", 4), "panic-a-b-rs-4.ts");
    }
}
