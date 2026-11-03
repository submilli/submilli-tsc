//! A dropped `Program` frees its nodes (ARC-003) and its names (ARC-011): loading
//! and dropping a program again leaves the live heap of the process where it
//! was, even when each program brings new names. This is a test binary
//! of its own, because it counts every allocation of the process. `tests/soak.rs`
//! does the same for whole compilations of the corpus.

use std::rc::Rc;

use submilli_tsc::frontend::compiler::ProgramInput;

#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

#[test]
fn a_dropped_program_frees_its_nodes() {
    let _heap = dhat::Profiler::builder().testing().build();
    let dir = std::env::temp_dir().join(format!("program_drop-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a test directory");
    let lines = (0..500).map(|i| {
        let name = i % 50;
        format!("/** A doc. */ export const v{name} = {{ a: [{i}, 2], b: \"x\" }};\n")
    });
    std::fs::write(dir.join("a.ts"), lines.collect::<String>()).expect("the file");
    let root = dir.join("a.ts").to_string_lossy().into_owned();
    let load = || {
        let input = ProgramInput::new(
            Rc::default(),
            vec![root.clone()],
            None,
            dir.to_string_lossy().into_owned(),
        );
        submilli_tsc::program::load_input(input).expect("the program")
    };
    let live = || dhat::HeapStats::get().curr_bytes;
    // The first loads fill what the process keeps: its immutable tables.
    drop(load());
    drop(load());
    let settled = live();

    let program = load();
    let loaded = live();
    assert!(
        loaded > settled + 64 * 1024,
        "a program holds its nodes: {settled} then {loaded} bytes"
    );
    drop(program);
    assert_eq!(live(), settled, "the drop frees what the load made");

    drop(load());
    drop(load());
    assert_eq!(live(), settled, "a load leaves nothing");

    // Every program has texts of its own: identifiers, a file name, and token
    // values that are no slice of the source (`Scanner::names`).
    let load_new_names = |seed: usize| {
        let text = format!(
            "export const only{seed} = \"\\x41{seed}\";\n\
             export const hex{seed} = 0X{seed}FFn;\n\
             export const number{seed} = {seed}1e3;\n\
             export const template{seed} = `\\x41{seed}`;\n"
        );
        let path = dir.join(format!("file{seed}.ts"));
        std::fs::write(&path, text).expect("the file");
        let input = ProgramInput::new(
            Rc::default(),
            vec![path.to_string_lossy().into_owned()],
            None,
            dir.to_string_lossy().into_owned(),
        );
        submilli_tsc::program::load_input(input).expect("the program")
    };
    drop(load_new_names(0));
    let settled = live();
    for seed in 1..4 {
        let program = load_new_names(seed);
        assert!(live() > settled, "a program holds its names");
        drop(program);
        assert_eq!(
            live(),
            settled,
            "the drop frees the names of program {seed}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
