//! A dropped `Program` frees its nodes (ARC-003): loading and dropping a program
//! again leaves the live heap of the process where it was. This is a test binary
//! of its own, because it counts every allocation of the process. The soak test
//! of a whole compilation is ARC-005's.

use std::rc::Rc;

use ts_goport::frontend::compiler::ProgramInput;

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
        ts_goport::program::load_input(input).expect("the program")
    };
    let live = || dhat::HeapStats::get().curr_bytes;
    // The first loads fill what the process keeps: the interner.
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
    let _ = std::fs::remove_dir_all(&dir);
}
