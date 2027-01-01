//! Makes the text of a replay file shorter while it fails alike: lines
//! first, then tokens, in ever smaller runs. Each try is a process of its
//! own, as a failure may end it.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use crate::LIMITS;
use crate::child::{self, Directory};
use crate::input::Input;
use crate::limits::{Limits, Watch};
use crate::supervise::signature;
use crate::tokens;

/// What a try may take: less time than an input of a run, for a hang is
/// tried many times.
const TRY: Limits = Limits {
    time: Duration::from_secs(20),
    ..LIMITS
};

/// # Errors
///
/// A file that cannot be read or written, or that does not fail.
pub fn minimize(files: &[String]) -> Result<bool, String> {
    let directory = Directory::new()?;
    for file in files {
        let text = std::fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?;
        let input = Input::of_replay(&text);
        let wanted = failure(&input, &directory)?.ok_or_else(|| format!("{file} does not fail"))?;
        let is_alike = |text: String| {
            let input = Input {
                form: input.form,
                text,
            };
            Ok(failure(&input, &directory)?.as_ref() == Some(&wanted))
        };
        let lines = input.text.split_inclusive('\n').map(str::to_string);
        let mut text = shortest(lines.collect(), &is_alike)?;
        loop {
            let tokens = tokens::scan(&text).into_iter().map(|token| token.text);
            let shorter = shortest(tokens.collect(), &is_alike)?;
            if shorter.len() == text.len() {
                break;
            }
            text = shorter;
        }
        let shortest = Input {
            form: input.form,
            text,
        };
        let written = format!("{}.min.ts", file.trim_end_matches(".ts"));
        std::fs::write(&written, shortest.to_replay())
            .map_err(|error| format!("{written}: {error}"))?;
        println!("{written}: {wanted}\n{}\n", shortest.to_replay());
    }
    Ok(true)
}

/// The text of `parts` with each run of them left out that `is_alike` does
/// not need.
fn shortest(
    mut parts: Vec<String>,
    is_alike: &impl Fn(String) -> Result<bool, String>,
) -> Result<String, String> {
    let mut length = parts.len().div_ceil(2);
    while length > 0 {
        let mut start = 0;
        while start < parts.len() {
            let end = (start + length).min(parts.len());
            let without = [&parts[..start], &parts[end..]].concat();
            if is_alike(without.concat())? {
                parts = without;
            } else {
                start = end;
            }
        }
        length /= 2;
    }
    Ok(parts.concat())
}

/// How `input` fails, in a process of its own that reads it from a file in
/// `directory`.
fn failure(input: &Input, directory: &Directory) -> Result<Option<String>, String> {
    let file = directory.path().join("try.ts").display().to_string();
    std::fs::write(Path::new(&file), input.to_replay())
        .map_err(|error| format!("{file}: {error}"))?;
    let args = ["replay".to_string(), file.clone()];
    let mut process = child::start(directory.path(), &args, Stdio::null())?;
    let mut watch = Watch::new();
    let status = loop {
        if let Some(status) = process.try_wait().map_err(|error| error.to_string())? {
            break status;
        }
        if let Some(passed) = watch.passed(process.id(), TRY) {
            let _ = process.kill();
            let _ = process.wait();
            return Ok(Some(signature(&passed)));
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    let output = process
        .wait_with_output()
        .map_err(|error| error.to_string())?;
    let said = String::from_utf8_lossy(&output.stdout);
    let defect = said.trim_end().strip_prefix(&format!("{file}: "));
    Ok(match (status.code(), defect) {
        (Some(0), _) => None,
        (Some(1), Some(defect)) => Some(signature(defect)),
        _ => Some(format!("death: {status}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shortest_text_keeps_what_fails() {
        let parts = "a b c d e f g".split_inclusive(' ').map(str::to_string);
        let is_alike = |text: String| Ok(text.contains('b') && text.contains('f'));
        assert_eq!(shortest(parts.collect(), &is_alike), Ok("b f ".to_string()));
    }
}
