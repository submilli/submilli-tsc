//! The checks tried of a program that compiles, at the types of row
//! `missing-read-storage` (O-137; INT-148, D-1278; INT-262, D-1760).
//!
//! Where a local or an array holds a stored read that may miss, and TypeScript
//! infers a type from it (`const v = G; id(v) ?? 2`), the program as it stands
//! throws at a missing value, or reads it at `T` in silence. Typed `T |
//! undefined` the read gives what JavaScript gives, unless a use of it then has
//! an error. So another check of the program is tried with such reads
//! ([`TriedReads`]), and the program is that check's where it has no error, and
//! a package declares what it did: what it declares is TypeScript's.
//!
//! Where a trial gives an error, only the reads that give it are to stay as
//! they were, and the checker does not say which those are. So they are searched
//! for ([`Trials`]): the reads whose types reach the error (`inferred_flow`) are
//! set aside and tried by halves, down to one that fails alone. Errors whose
//! reads have none in common are searched for in the same trials
//! ([`Cluster`]), so how many trials it takes follows from how many reads one
//! error may come of, and not from how many errors there are.
//!
//! Every program taken is one that a whole check found no error in, whatever the
//! errors were blamed on. The blame is the order of the search, which ends after
//! [`MAX_TRIALS`]: a read that it does not come to stays as it was. So that no
//! blame, and no order of the source, costs the reads of the functions that hold
//! no error, these are tried together before it ([`Stage::Apart`]), and it only
//! adds to what was taken.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::{PackageDeclaration, Span};

use super::inferred_flow::{Blamed, InferredFlow};
use super::retyped::{OperandsBefore, UndefinedRead, UndefinedReads};
use crate::ast::Ast;
use crate::checker::Checker;
use crate::diagnostic::{Code, Diagnostic, Stc};
use crate::prelude::Node;
use crate::sources::Files;

/// The trials of one program, at most, each of which may be followed by checks
/// of its own, as the first check is (`retyped`'s `MAX_CHECKS`). Within them, a
/// read that gives an error is found among eight that may give it.
const MAX_TRIALS: usize = 12;

/// Those of them that are kept for the end, for the reads found to give no error,
/// each group of which was tried beside others that do: one more than one, for an
/// error that these give together.
const LAST_TRIALS: usize = 2;

/// The reads of a program that compiles by which TypeScript infers a type
/// through what holds them, where a missing value throws, or is read at `T`
/// in silence, as the program stands.
#[derive(Clone, Debug, Default)]
pub(crate) struct TriedReads {
    /// Those a function's own local holds (`const v = G; id(v)`, I-1555).
    pub(super) held: UndefinedReads,
    /// Those stored where TypeScript types the place by its stores: in an
    /// array declared empty, or a member of an array in a variable of no type
    /// (`a.push(G); a[0] + 1`, I-1558).
    pub(super) stored: UndefinedReads,
}

impl TriedReads {
    pub(crate) fn is_empty(&self) -> bool {
        self.held.is_empty() && self.stored.is_empty()
    }

    /// Where TypeScript's inferred types take them, by the check `checker`.
    ///
    /// # Errors
    ///
    /// An internal failure for a node whose range does not fit its file.
    pub(crate) fn followed(
        self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        files: &Files<'_>,
    ) -> Result<FollowedReads, CompilerFailure> {
        let Self { held, stored } = self;
        let arrays: FxHashSet<Node> = stored.typing.iter().map(|read| read.node).collect();
        let mut all = stored;
        all.extend(held);
        // (A read that a local and an array hold is the array's.)
        all.typing.sort_by_key(|read| read.error.span);
        all.typing.dedup_by_key(|read| read.node);
        let flow = if all.is_empty() {
            InferredFlow::default()
        } else {
            let places: Vec<Span> = all.typing.iter().map(|read| read.error.span).collect();
            InferredFlow::of(ast, checker, files, &places)?
        };
        Ok(FollowedReads { all, arrays, flow })
    }
}

/// The reads of [`TriedReads`], with where their types go.
#[derive(Default)]
pub(crate) struct FollowedReads {
    /// In the order of the source.
    all: UndefinedReads,
    /// Those of [`TriedReads::stored`].
    arrays: FxHashSet<Node>,
    flow: InferredFlow,
}

impl FollowedReads {
    pub(crate) fn is_empty(&self) -> bool {
        self.all.is_empty()
    }
}

/// What the check of a trial found.
pub(crate) struct Tried {
    errors: Vec<Diagnostic>,
    /// Where the errors are, and what a package declares otherwise.
    places: Vec<Span>,
    /// Whether a package declares what it did.
    is_as_declared: bool,
}

impl Tried {
    /// A check that reported `reported` of a program that declares `declared`,
    /// where the program as it was declares `kept`.
    pub(crate) fn of(
        reported: &[Diagnostic],
        declared: Option<&PackageDeclaration>,
        kept: Option<&PackageDeclaration>,
    ) -> Self {
        let errors = reported.iter().filter(|error| error.is_error());
        let errors: Vec<Diagnostic> = errors.cloned().collect();
        let mut places: Vec<Span> = errors.iter().map(|error| error.span).collect();
        let is_as_declared = declared == kept;
        if let (false, Some(declared), Some(kept)) = (is_as_declared, declared, kept) {
            let values = declared.values.iter();
            let values = values.filter(|(name, value)| kept.values.get(*name) != Some(value));
            places.extend(values.map(|(_, value)| value.declaration_span));
            let types = declared.types.iter();
            let types = types.filter(|(name, ty)| kept.types.get(*name) != Some(ty));
            places.extend(types.map(|(_, ty)| ty.declaration_span));
        }
        Self {
            errors,
            places,
            is_as_declared,
        }
    }

    fn error_places(&self) -> Vec<Span> {
        self.errors.iter().map(|error| error.span).collect()
    }

    fn is_taken(&self) -> bool {
        self.is_as_declared && self.errors.is_empty()
    }
}

/// What a trial says of the program.
#[derive(Debug)]
pub(crate) enum Verdict {
    /// The program is as the trial's check has it, until another is taken.
    Taken,
    /// The program is refused, with these errors of the check.
    Refused(Vec<Diagnostic>),
    /// The program stays as it was.
    AsItWas,
}

/// The search for the reads that a program can be typed with. See the module's
/// documentation. A read is its number in `reads` everywhere.
pub(crate) struct Trials {
    reads: Vec<UndefinedRead>,
    operators: FxHashMap<Node, OperandsBefore>,
    /// Those an array holds.
    arrays: FxHashSet<usize>,
    flow: InferredFlow,
    stage: Stage,
    trials: usize,
    /// The reads the program is typed with so far, by a check that found no
    /// error.
    kept: Vec<usize>,
    /// Those that no error is blamed on.
    free: Vec<usize>,
    /// Those of the functions that hold no error of the first trials, in each way
    /// that they are tried, the next one last.
    apart: Vec<Vec<usize>>,
    /// Where the first trials gave errors, and changed what a package declares.
    places: Vec<Span>,
    clusters: Vec<Cluster>,
}

/// What the trial that runs is of.
enum Stage {
    /// Every read.
    All,
    /// Those of arrays, before any other is given up: a use of one at `T` is
    /// the program's error. What a trial of all gave is kept, if there was one.
    Arrays(Option<Tried>),
    /// Those of the functions that hold no error.
    Apart,
    /// The free ones, and those of each cluster that are found to give no error or
    /// are tried.
    Clusters,
}

/// Reads that one error may come of, or several that have such a read in common.
#[derive(Default)]
struct Cluster {
    /// Those found to give no error.
    sound: Vec<usize>,
    /// The groups to be tried, the next one last.
    groups: Vec<Group>,
    /// The one that the trial that runs is of.
    running: Option<Group>,
}

/// Reads tried together, with the sound ones of their cluster.
struct Group {
    reads: Vec<usize>,
    knowledge: Knowledge,
}

/// What is known of a group before it is tried.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Knowledge {
    None,
    /// With the group under it, it gives an error: where it gives none, the
    /// other does.
    FailsWithNext,
    /// It gives an error.
    Fails,
}

impl Cluster {
    /// The cluster of `reads`, of which this is known.
    fn of(reads: Vec<usize>, knowledge: Knowledge) -> Self {
        Self {
            groups: vec![Group { reads, knowledge }],
            ..Self::default()
        }
    }

    /// Takes the next group to be tried, if there is one. One that is known to
    /// give an error is halved, down to a read that gives it alone, which is left
    /// out.
    fn run_next(&mut self) {
        while let Some(group) = self.groups.pop() {
            if group.knowledge != Knowledge::Fails {
                self.running = Some(group);
                return;
            }
            let half = group.reads.len() / 2;
            if half > 0
                && let Some((first, then)) = group.reads.split_at_checked(half)
            {
                self.push_parts(first.to_vec(), then.to_vec());
            }
        }
    }

    /// Adds the parts of a group that gives an error, `first` to be tried
    /// before `then`.
    fn push_parts(&mut self, first: Vec<usize>, then: Vec<usize>) {
        self.groups.push(Group {
            reads: then,
            knowledge: Knowledge::None,
        });
        self.groups.push(Group {
            reads: first,
            knowledge: Knowledge::FailsWithNext,
        });
    }

    /// The group that ran gave no error.
    fn pass(&mut self) {
        let Some(group) = self.running.take() else {
            return;
        };
        self.sound.extend(group.reads);
        if group.knowledge == Knowledge::FailsWithNext
            && let Some(next) = self.groups.last_mut()
        {
            next.knowledge = Knowledge::Fails;
        }
    }

    /// The group that ran gave an error, which comes of one of `blamed`: those of
    /// its reads are tried after the others.
    fn fail(&mut self, blamed: &FxHashSet<usize>) {
        let Some(group) = self.running.take() else {
            return;
        };
        let (aside, others): (Vec<usize>, Vec<usize>) = group
            .reads
            .into_iter()
            .partition(|read| blamed.contains(read));
        if aside.is_empty() || others.is_empty() {
            self.groups.push(Group {
                reads: if aside.is_empty() { others } else { aside },
                knowledge: Knowledge::Fails,
            });
        } else {
            self.push_parts(others, aside);
        }
    }
}

impl Trials {
    /// The search over the reads `tried`, which are some.
    pub(crate) fn new(tried: FollowedReads) -> Self {
        let FollowedReads { all, arrays, flow } = tried;
        let UndefinedReads { typing, operators } = all;
        let arrays: FxHashSet<usize> = typing
            .iter()
            .enumerate()
            .filter(|(_, read)| arrays.contains(&read.node))
            .map(|(number, _)| number)
            .collect();
        let stage = if arrays.len() == typing.len() {
            Stage::Arrays(None)
        } else {
            Stage::All
        };
        Self {
            reads: typing,
            operators,
            arrays,
            flow,
            stage,
            trials: 0,
            kept: Vec::new(),
            free: Vec::new(),
            apart: Vec::new(),
            places: Vec::new(),
            clusters: Vec::new(),
        }
    }

    /// The reads of the next trial; none where the search is over.
    pub(crate) fn next_reads(&mut self) -> Option<UndefinedReads> {
        if self.trials >= MAX_TRIALS {
            return None;
        }
        if matches!(self.stage, Stage::Apart) && self.apart.is_empty() {
            self.stage = Stage::Clusters;
            self.set_apart();
        }
        let numbers = match &self.stage {
            Stage::All => (0..self.reads.len()).collect(),
            Stage::Arrays(_) => self.sorted(self.arrays.iter().copied()),
            Stage::Apart => self.apart.last().cloned().unwrap_or_default(),
            Stage::Clusters => {
                if self.trials.saturating_add(LAST_TRIALS) < MAX_TRIALS {
                    self.clusters.iter_mut().for_each(Cluster::run_next);
                }
                self.running()
            }
        };
        if numbers == self.kept {
            return None;
        }
        self.trials = self.trials.saturating_add(1);
        let typing = numbers
            .iter()
            .filter_map(|&number| self.reads.get(number).cloned())
            .collect();
        Some(UndefinedReads {
            typing,
            operators: self.operators.clone(),
        })
    }

    fn sorted(&self, numbers: impl Iterator<Item = usize>) -> Vec<usize> {
        let mut numbers: Vec<usize> = numbers.collect();
        numbers.sort_unstable();
        numbers
    }

    /// The reads that the clusters are tried with.
    fn running(&self) -> Vec<usize> {
        let of_clusters = self.clusters.iter().flat_map(|cluster| {
            let running = cluster.running.iter().flat_map(|group| &group.reads);
            cluster.sound.iter().chain(running)
        });
        self.sorted(self.free.iter().chain(of_clusters).copied())
    }

    /// What the check `tried` of the trial that ran says of the program.
    pub(crate) fn judge(&mut self, tried: Tried) -> Verdict {
        let is_taken = tried.is_taken();
        let verdict = if is_taken {
            Verdict::Taken
        } else {
            Verdict::AsItWas
        };
        match std::mem::replace(&mut self.stage, Stage::Apart) {
            Stage::All if is_taken => {
                self.kept = (0..self.reads.len()).collect();
            }
            Stage::All if !self.arrays.is_empty() => self.stage = Stage::Arrays(Some(tried)),
            Stage::All => {
                let of_errors = self.flow.reads_apart_from(&tried.error_places());
                let of_places = self.flow.reads_apart_from(&tried.places);
                self.note_apart([of_errors, of_places], &[(0..self.reads.len()).collect()]);
                self.places = tried.places;
            }
            Stage::Arrays(of_all) => {
                // (An element that is tested and read again is an error of the
                // profile only: TypeScript narrows it. The program stays as it
                // was.)
                if tried.errors.iter().any(is_use_at_type) {
                    let mut errors = tried.errors;
                    errors.retain(is_use_at_type);
                    return Verdict::Refused(errors);
                }
                if is_taken {
                    self.kept = self.sorted(self.arrays.iter().copied());
                }
                self.note_apart_from_arrays(of_all, tried);
            }
            Stage::Apart => {
                let tried = self.apart.pop();
                if let (true, Some(reads)) = (is_taken, tried) {
                    self.kept = reads;
                    self.apart.clear();
                }
            }
            Stage::Clusters => {
                self.stage = Stage::Clusters;
                if is_taken {
                    self.kept = self.running();
                    self.clusters.iter_mut().for_each(Cluster::pass);
                } else {
                    self.judge_clusters(&tried);
                }
            }
        }
        verdict
    }

    /// Notes the reads of the functions that hold no error, where a trial of the
    /// arrays' reads found `tried`, after one of all that found `of_all`, if there
    /// was one. An error of the arrays' own is none of the others'.
    fn note_apart_from_arrays(&mut self, of_all: Option<Tried>, tried: Tried) {
        let mut failed: Vec<FxHashSet<usize>> = Vec::new();
        if of_all.is_some() {
            failed.push((0..self.reads.len()).collect());
        }
        let is_taken = tried.is_taken();
        if !is_taken {
            failed.push(self.arrays.clone());
        }
        let (of_all, mut places) =
            of_all.map_or_else(Default::default, |of_all| (of_all.errors, of_all.places));
        let own = tried.errors.iter().map(|error| (error.span, error.code));
        let own: FxHashSet<(Span, Code)> = own.collect();
        let of_others = of_all.iter().map(|error| (error.span, error.code));
        let of_others = of_others.filter(|error| !own.contains(error));
        let of_others: Vec<Span> = of_others.map(|(place, _)| place).collect();
        let own: FxHashSet<Span> = tried.places.iter().copied().collect();
        let places_of_others = places.iter().filter(|place| !own.contains(place));
        let places_of_others: Vec<Span> = places_of_others.copied().collect();
        let apart = |of_arrays: Option<&[Span]>, of_others: &[Span]| {
            // (Where the others give no error, no function is left out for one, nor
            // are those of no function, a static block's.)
            let mut apart = if of_others.is_empty() {
                (0..self.reads.len()).collect()
            } else {
                self.flow.reads_apart_from(of_others)
            };
            apart.retain(|read| !self.arrays.contains(read));
            if is_taken {
                apart.extend(&self.arrays);
            } else if let Some(places) = of_arrays {
                let arrays = self.flow.reads_apart_from(places);
                apart.extend(arrays.intersection(&self.arrays));
            }
            apart
        };
        // (Where the arrays' only change what a package declares, which of them
        // does is not known.)
        let errors = tried.error_places();
        let errors = (!errors.is_empty()).then_some(errors.as_slice());
        let ways = [
            apart(errors, &of_others),
            apart(Some(&tried.places), &places_of_others),
        ];
        self.note_apart(ways, &failed);
        places.extend(tried.places);
        self.places = places;
    }

    /// Notes the reads of the functions that hold no error, in the order of `ways`,
    /// but for those that a trial `failed` of. The first way is D-1278's, which
    /// leaves out no function for a change of what a package declares; the other
    /// does.
    fn note_apart(&mut self, ways: [FxHashSet<usize>; 2], failed: &[FxHashSet<usize>]) {
        let ways = ways.into_iter().rev();
        let ways = ways.filter(|reads| !reads.is_empty() && !failed.contains(reads));
        let mut apart: Vec<Vec<usize>> = ways
            .map(|reads| self.sorted(reads.into_iter()))
            .filter(|reads| *reads != self.kept)
            .collect();
        apart.dedup();
        self.apart = apart;
    }

    /// Sets the reads that the errors of the first trials may come of apart, each
    /// group's in a cluster of its own; where no read explains one, all others
    /// too. Those the program is typed with give none of them.
    fn set_apart(&mut self) {
        let blamed = self.flow.blamed(&self.places);
        // (What a package declares otherwise may have no place.)
        let is_explained = blamed.is_explained && !self.places.is_empty();
        let mut known: FxHashSet<usize> = self.kept.iter().copied().collect();
        for mut group in blamed.groups {
            group.retain(|read| known.insert(*read));
            if !group.is_empty() {
                self.clusters.push(Cluster::of(group, Knowledge::Fails));
            }
        }
        let others = (0..self.reads.len()).filter(|read| !known.contains(read));
        let others: Vec<usize> = others.collect();
        self.free.clone_from(&self.kept);
        if is_explained {
            self.free.extend(others);
        } else if !others.is_empty() {
            // (With those that are taken alone they are all, which failed.)
            let knowledge = if self.clusters.is_empty() {
                Knowledge::Fails
            } else {
                Knowledge::None
            };
            self.clusters.push(Cluster::of(others, knowledge));
        }
    }

    /// Tells which clusters the errors of a trial are of. Those that come of none
    /// of the reads that ran are of others that no check took yet, which are set
    /// apart; and where no read explains one, every group that ran is taken to give
    /// it, or, where none ran, every read that no check took yet.
    fn judge_clusters(&mut self, tried: &Tried) {
        let Blamed {
            groups,
            mut is_explained,
        } = self.flow.blamed(&tried.places);
        is_explained &= !tried.places.is_empty();
        let ran: FxHashSet<usize> = self
            .clusters
            .iter()
            .filter_map(|cluster| cluster.running.as_ref())
            .flat_map(|group| &group.reads)
            .copied()
            .collect();
        let kept: FxHashSet<usize> = self.kept.iter().copied().collect();
        let mut open = self.running();
        open.retain(|read| !kept.contains(read));
        let open: FxHashSet<usize> = open.into_iter().collect();
        let mut blamed: FxHashSet<usize> = FxHashSet::default();
        let mut unsound: Vec<Vec<usize>> = Vec::new();
        for mut group in groups {
            group.retain(|read| open.contains(read));
            if group.iter().any(|read| ran.contains(read)) {
                blamed.extend(group);
            } else if group.is_empty() {
                is_explained = false;
            } else {
                unsound.push(group);
            }
        }
        if !is_explained && ran.is_empty() {
            unsound = vec![self.sorted(open.into_iter())];
        }
        let aside: FxHashSet<usize> = unsound.iter().flatten().copied().collect();
        self.free.retain(|read| !aside.contains(read));
        for cluster in &mut self.clusters {
            cluster.sound.retain(|read| !aside.contains(read));
        }
        for cluster in &mut self.clusters {
            let has_failed = !is_explained
                || cluster
                    .running
                    .iter()
                    .flat_map(|group| &group.reads)
                    .any(|read| blamed.contains(read));
            if has_failed {
                cluster.fail(&blamed);
            } else {
                cluster.pass();
            }
        }
        let unsound = unsound.into_iter();
        self.clusters
            .extend(unsound.map(|group| Cluster::of(group, Knowledge::Fails)));
    }
}

/// Whether `error` is the rule's, of a use at `T`.
fn is_use_at_type(error: &Diagnostic) -> bool {
    error.code == Code::Stc(Stc::StoredMissingRead)
}

#[cfg(test)]
mod tests {
    use super::{FollowedReads, InferredFlow, MAX_TRIALS, Trials, Tried, Verdict};
    use crate::diagnostic::{Diagnostic, Stc};
    use crate::lowering::retyped::{UndefinedRead, UndefinedReads};
    use crate::prelude::Node;
    use rustc_hash::FxHashSet;
    use submilli_front_end::{FileId, Span};

    /// The read numbered `at`, one place long.
    fn span(at: u32) -> Span {
        Span {
            file: FileId(1),
            start: at,
            end: at.saturating_add(1),
        }
    }

    /// Where the program of a search gives its errors.
    #[derive(Clone, Copy, PartialEq)]
    enum Errors {
        /// At the read that gives it.
        AtTheRead,
        /// Where no read is.
        Elsewhere,
    }

    /// The trials of `held` reads, each of a part of its own, of which those at
    /// `bad` give an error, and the places of those the program is typed with
    /// after them.
    fn searched(held: u32, bad: &[u32], errors: Errors) -> (usize, Vec<u32>) {
        let error = |places: &[u32]| {
            let bad = places.iter().filter(|place| bad.contains(place));
            let place = |place: &u32| match errors {
                Errors::AtTheRead => span(*place),
                Errors::Elsewhere => span(100_000),
            };
            bad.map(place).collect()
        };
        let (trials, taken, _) = searched_with_arrays(held, &[], Some(Stc::Delete), error);
        (trials, taken)
    }

    /// The trials of `held` reads, those at `arrays` an array's, of which a trial of
    /// some gives the errors of the code `code` at the places that `errors` says, or, of
    /// none, changes what a package declares there; the
    /// reads the program is typed with after them; and whether it is refused.
    fn searched_with_arrays(
        held: u32,
        arrays: &[u32],
        code: Option<Stc>,
        errors: impl Fn(&[u32]) -> Vec<Span>,
    ) -> (usize, Vec<u32>, bool) {
        let places: Vec<Span> = (0..held).map(span).collect();
        let typing = places
            .iter()
            .zip(1_u64..)
            .map(|(place, node)| UndefinedRead {
                node: Node(node),
                quoted: String::new(),
                error: Diagnostic::stc(Stc::StoredMissingRead, *place, ""),
                operator: None,
            });
        let mut trials = Trials::new(FollowedReads {
            all: UndefinedReads {
                typing: typing.collect(),
                ..UndefinedReads::default()
            },
            arrays: arrays
                .iter()
                .map(|at| Node(u64::from(*at).saturating_add(1)))
                .collect(),
            flow: InferredFlow::of_separate_reads(&places),
        });
        let mut taken = Vec::new();
        while let Some(reads) = trials.next_reads() {
            let places: Vec<u32> = reads
                .typing
                .iter()
                .map(|read| read.error.span.start)
                .collect();
            let reported = errors(&places);
            let is_wrong = !reported.is_empty();
            let errors = code.map(|code| {
                let errors = reported
                    .iter()
                    .map(|place| Diagnostic::stc(code, *place, ""));
                errors.collect::<Vec<_>>()
            });
            let tried = Tried {
                is_as_declared: errors.is_some() || !is_wrong,
                errors: errors.unwrap_or_default(),
                places: reported,
            };
            match trials.judge(tried) {
                Verdict::Taken => assert!(!is_wrong),
                Verdict::AsItWas => assert!(is_wrong),
                Verdict::Refused(_) => return (trials.trials, taken, true),
            }
            if !is_wrong {
                taken = places;
            }
        }
        (trials.trials, taken, false)
    }

    #[test]
    fn reads_that_no_error_comes_of_are_found_in_two_trials() {
        assert_eq!(
            searched(5, &[], Errors::AtTheRead),
            (1, vec![0, 1, 2, 3, 4])
        );
        // One that fails alone is not tried again.
        assert_eq!(searched(1, &[0], Errors::AtTheRead), (1, vec![]));
        let odd: Vec<u32> = (1..1000).step_by(2).collect();
        let even: Vec<u32> = (0..1000).step_by(2).collect();
        assert_eq!(searched(1000, &even, Errors::AtTheRead), (2, odd));
    }

    #[test]
    fn an_error_nothing_explains_is_searched_for_by_halves() {
        for bad in 0..8 {
            let (trials, taken) = searched(8, &[bad], Errors::Elsewhere);
            let others: Vec<u32> = (0..8).filter(|place| *place != bad).collect();
            assert_eq!(taken, others, "{bad}");
            assert!(trials <= MAX_TRIALS, "{bad}: {trials}");
        }
        assert_eq!(searched(4, &[1, 2], Errors::Elsewhere).1, [0, 3]);
        assert!(searched(1, &[0], Errors::Elsewhere).1.is_empty());
    }

    #[test]
    fn the_trials_of_a_program_are_bounded() {
        for held in [64, 1000] {
            let even: Vec<u32> = (0..held).step_by(2).collect();
            let (trials, taken) = searched(held, &even, Errors::Elsewhere);
            assert!(trials <= MAX_TRIALS, "{trials}");
            assert!(taken.iter().all(|place| place % 2 == 1));
        }
    }

    #[test]
    fn an_arrays_reads_are_tried_alone_and_kept() {
        let at = |of: &'static [u32]| {
            move |places: &[u32]| -> Vec<Span> {
                let bad = places.iter().filter(|place| of.contains(place));
                bad.map(|place| span(*place)).collect()
            }
        };
        // A use at `T` of what an array holds is the program's error.
        let refused = searched_with_arrays(4, &[1], Some(Stc::StoredMissingRead), at(&[1]));
        assert_eq!(refused, (2, vec![], true));
        // One of a local's is not, and the array's stay.
        let (_, taken, is_refused) =
            searched_with_arrays(4, &[1], Some(Stc::StoredMissingRead), at(&[2]));
        assert_eq!((taken, is_refused), (vec![0, 1, 3], false));
        // Another error of an array's leaves that one as it was.
        let (_, taken, _) = searched_with_arrays(4, &[1, 3], Some(Stc::Delete), at(&[1]));
        assert_eq!(taken, [0, 2, 3]);
        // Arrays alone.
        let (trials, taken, _) = searched_with_arrays(2, &[0, 1], Some(Stc::Delete), at(&[]));
        assert_eq!((trials, taken), (1, vec![0, 1]));
        // An error that an array's read gives only beside a local's costs the local's.
        let both = |places: &[u32]| {
            if places.contains(&0) && places.contains(&1) {
                vec![span(1)]
            } else {
                vec![]
            }
        };
        let (_, taken, _) = searched_with_arrays(3, &[1], Some(Stc::Delete), both);
        assert_eq!(taken, [1, 2]);
    }

    #[test]
    fn the_reads_of_functions_with_no_error_are_tried_before_the_search() {
        // Every read below 40 gives an error of a place that is another's: that one
        // is blamed, and never the read that gives it.
        let wrong = |places: &[u32]| {
            if places.iter().any(|place| *place < 40) {
                vec![span(40)]
            } else {
                vec![]
            }
        };
        let (trials, _, _) = searched_with_arrays(42, &[], Some(Stc::Delete), wrong);
        assert!(trials <= MAX_TRIALS, "{trials}");
        // Two that give an error together alone: the blamed one is left out, and the
        // other taken.
        let pair = |places: &[u32]| {
            if places.contains(&0) && places.contains(&1) {
                vec![span(0)]
            } else {
                vec![]
            }
        };
        let (_, taken, _) = searched_with_arrays(3, &[], Some(Stc::Delete), pair);
        assert_eq!(taken, [1, 2]);
        // More of the arrays' than the search tells apart, which change what a package
        // declares, cost none of the others'.
        let arrays: Vec<u32> = (0..40).collect();
        let many = |places: &[u32]| {
            if places.iter().any(|place| *place < 40) {
                vec![span(100_000)]
            } else {
                vec![]
            }
        };
        let (_, taken, _) = searched_with_arrays(44, &arrays, None, many);
        assert_eq!(taken, [40, 41, 42, 43]);
    }
}
