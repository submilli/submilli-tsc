//! `pin` mode keeps the pin's `noErrorTruncation` whatever a checker has
//! printed (D-827): `submilli` mode's budget of 1 MiB of types printed in
//! full does not apply. Three errors each name a type of more than
//! 1,000,000 characters (it doubles at each level); each message prints it
//! to the pin's cutoff, more than 1 MiB, the third as the first.

use crate::support::project_check::ProjectCheck;

const PROJECT: &str = "/home/src/workspaces/project";

#[test]
fn every_message_prints_its_type_to_the_pins_cutoff() {
    let mut text = String::from("export const a0 = { p: 1, q: \"s\" };\n");
    for i in 1..=20 {
        text.push_str(&format!(
            "export const a{i} = {{ x: a{}, y: a{} }};\n",
            i - 1,
            i - 1
        ));
    }
    for k in 0..3 {
        text.push_str(&format!("export const n{k}: number = a20;\n"));
    }
    let result = ProjectCheck::new(
        PROJECT,
        &[
            (&format!("{PROJECT}/a.ts"), &text),
            (
                &format!("{PROJECT}/tsconfig.json"),
                r#"{"compilerOptions":{"noEmit":true,"noErrorTruncation":true,"strict":true,"types":[]},"files":["a.ts"]}"#,
            ),
        ],
        &["-p", "tsconfig.json", "--pretty", "false"],
    )
    .run();
    assert_eq!(result.errors, 3);
    let lengths: Vec<usize> = result
        .output
        .lines()
        .filter(|line| line.contains("error TS2322"))
        .map(str::len)
        .collect();
    assert_eq!(lengths.len(), 3, "{lengths:?}");
    assert!(
        lengths.iter().all(|&length| length > 1 << 20),
        "{lengths:?}"
    );
}
