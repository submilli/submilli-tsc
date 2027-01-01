//! The fuzzer's inputs: the input of a run's seed and a number, and the text
//! it is kept as (a replay file).
//!
//! The first inputs are the seed programs as they are, each as a script and
//! as a package. After them most are seed programs mutated (`mutate`), some
//! of two put together; the rest are soups of tokens and deep nests.

use std::path::{Path, PathBuf};

use crate::mutate;
use crate::random::Random;
use crate::tokens::{self, Token};
use crate::vocabulary;

/// The size of an input at most, as submilli-tsc2's fuzzer's (D-080 there).
const MAX_BYTES: usize = 32 * 1024;

/// What begins a line that names how the input is checked, or a module.
const MARK: &str = "//// ";

/// How an input is checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Script,
    Package,
}

/// An input: one text, in which a line `//// module <path>` begins each
/// module of a package but the first (`index`, its root). A script is the
/// whole text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    pub form: Form,
    pub text: String,
}

impl Input {
    /// The text of the replay file of the input.
    pub fn to_replay(&self) -> String {
        let form = match self.form {
            Form::Script => "script",
            Form::Package => "package",
        };
        format!("{MARK}{form}\n{}", self.text)
    }

    /// The input of a replay file; a file that names no form is a script.
    pub fn of_replay(text: &str) -> Self {
        let body = |form: &str| text.strip_prefix(&format!("{MARK}{form}\n"));
        match (body("script"), body("package")) {
            (_, Some(body)) => Self {
                form: Form::Package,
                text: body.to_string(),
            },
            (body, None) => Self {
                form: Form::Script,
                text: body.unwrap_or(text).to_string(),
            },
        }
    }

    /// The modules of a package, the root first, each with its path. Two of
    /// one path are one.
    pub fn modules(&self) -> Vec<(String, String)> {
        let mut modules = vec![("index".to_string(), String::new())];
        for line in self.text.split_inclusive('\n') {
            let named = line
                .strip_prefix(MARK)
                .and_then(|rest| rest.strip_prefix("module "))
                .map(|path| path.trim_end_matches(['\n', '\r']))
                .filter(|path| !modules.iter().any(|(other, _)| other == path));
            match (named, modules.last_mut()) {
                (Some(path), _) => modules.push((path.to_string(), String::new())),
                (None, Some((_, text))) => text.push_str(line),
                (None, None) => {}
            }
        }
        modules
    }
}

/// A program that inputs are made of.
struct Seed {
    text: String,
    tokens: Vec<Token>,
}

/// The seed programs, in the order of their directories and names.
pub struct Seeds(Vec<Seed>);

impl Seeds {
    /// The `.ts` files of `directories` and of those below them.
    ///
    /// # Errors
    ///
    /// A directory that cannot be read, or that holds no program.
    pub fn read(directories: &[PathBuf]) -> Result<Self, String> {
        let mut seeds = Vec::new();
        for directory in directories {
            let mut files = Vec::new();
            collect(directory, &mut files)
                .map_err(|error| format!("{}: {error}", directory.display()))?;
            files.sort();
            // (A case of the pin's that is not UTF-8 is no input of the API.)
            let texts = files
                .iter()
                .filter_map(|file| std::fs::read_to_string(file).ok())
                .filter(|text| text.len() <= MAX_BYTES);
            let before = seeds.len();
            seeds.extend(texts.map(|text| Seed {
                tokens: tokens::scan(&text),
                text,
            }));
            if seeds.len() == before {
                return Err(format!("{}: no seed program", directory.display()));
            }
        }
        Ok(Self(seeds))
    }

    /// The input `iteration` of the run `seed`.
    pub fn input(&self, seed: u64, iteration: u64) -> Input {
        let whole = usize::try_from(iteration).ok();
        if let Some(written) = whole.and_then(|number| self.0.get(number / 2)) {
            return Input {
                form: if iteration.is_multiple_of(2) {
                    Form::Script
                } else {
                    Form::Package
                },
                text: written.text.clone(),
            };
        }
        let mut random = Random::of_input(seed, iteration);
        let form = if random.has_chance(70) {
            Form::Script
        } else {
            Form::Package
        };
        let mut text = match random.below(100) {
            0..=3 => vocabulary::nest(&mut random),
            4..=9 => vocabulary::soup(&mut random),
            _ => self.mutated(&mut random),
        };
        if random.has_chance(3) {
            mutate::characters(&mut text, &mut random);
        }
        text.truncate(text.floor_char_boundary(MAX_BYTES));
        Input { form, text }
    }

    /// A seed program, or two put together, with a few mutations.
    fn mutated(&self, random: &mut Random) -> String {
        let mut program = self.any(random).to_vec();
        if random.has_chance(15) {
            program.extend_from_slice(self.any(random));
        }
        // (Most inputs have few, or nearly none would parse.)
        let mut count = 1 + random.below(3);
        if random.has_chance(15) {
            count += random.below(12);
        }
        for _ in 0..count {
            let other = self.any(random);
            mutate::tokens(&mut program, other, random);
        }
        tokens::join(&program)
    }

    fn any(&self, random: &mut Random) -> &[Token] {
        random.pick(&self.0).map_or(&[], |seed| &seed.tokens)
    }
}

/// The `.ts` files of `directory` and of those below it.
fn collect(directory: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            collect(&path, files)?;
        } else if path.extension().is_some_and(|extension| extension == "ts") {
            files.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seeds() -> Seeds {
        Seeds::read(&[crate::seeds_directory()]).expect("the seed programs")
    }

    #[test]
    fn an_input_is_its_seed_and_number_s() {
        let (first, again) = (seeds(), seeds());
        let late = u64::try_from(first.0.len()).expect("a count") * 2;
        for iteration in (0..40).chain(late..late + 400) {
            let input = first.input(7, iteration);
            assert_eq!(input, again.input(7, iteration));
            assert!(input.text.len() <= MAX_BYTES);
            assert_eq!(Input::of_replay(&input.to_replay()), input);
        }
        let differ = (late..late + 50)
            .filter(|&iteration| first.input(7, iteration) != first.input(8, iteration))
            .count();
        assert!(differ > 40);
    }

    #[test]
    fn a_package_s_modules_are_its_marked_parts() {
        let input = Input::of_replay(
            "//// package\nimport \"./b\";\n//// module b\nlet x;\n//// module b\n//// module c",
        );
        assert_eq!(input.form, Form::Package);
        let module = |path: &str, text: &str| (path.to_string(), text.to_string());
        assert_eq!(
            input.modules(),
            [
                module("index", "import \"./b\";\n"),
                module("b", "let x;\n//// module b\n"),
                module("c", ""),
            ]
        );
    }
}
