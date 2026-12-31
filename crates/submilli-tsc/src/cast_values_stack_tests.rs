//! The stack that casts of literals take, each in the literal of another
//! (PRF-368, D-1882): each is told by what it is of, which is told before it.

#![allow(clippy::unwrap_used)]

use crate::profile_hook_tests::submilli;

/// `count` casts, each in what the one around it is of, as `through` says (`#`
/// is the inner one).
fn casts(count: usize, through: &str) -> String {
    let mut value = r#"{ v: ["a"] }"#.to_string();
    for _ in 0..count {
        value = through.replace('#', &format!("({value} as C)"));
    }
    format!(
        r#"type C = {{ p?: C; m?: () => C; v: ("a" | "b")[] }};
type D = {{ p?: C; m?: () => C; v: string[] }};
function f(p: D): void {{}}
f({value} as C);
"#
    )
}

/// The diagnostics of `source`, checked on a small stack.
fn on_a_small_stack(source: String) -> Vec<String> {
    std::thread::Builder::new()
        .stack_size(4 << 20)
        .spawn(move || submilli(&source).diagnostics)
        .unwrap()
        .join()
        .unwrap()
}

#[test]
fn casts_in_each_other_are_told_on_a_small_stack() {
    for through in ["#", r#"{ p: #, v: ["a"] }"#] {
        let found = on_a_small_stack(casts(150, through));
        assert_eq!(found.first(), None, "{through}");
    }
}

/// (What a function under a cast returns is the pin's type: row
/// `writable-member-invariance` has the error, if any.)
#[test]
fn casts_in_functions_of_each_other_end_on_a_small_stack() {
    let found = on_a_small_stack(casts(150, r#"{ m: () => #, v: ["a"] }"#));
    assert_eq!(found.first(), None);
}

/// A cast that a method returns holds an instance of the next class, whose method
/// does: no cast is asked for within another's question.
#[test]
fn casts_in_methods_of_a_chain_of_classes_end_on_a_small_stack() {
    const CLASSES: usize = 3_000;
    let mut source = String::from(
        r#"type Q = { w: string[] };
type H = { g(): Q };
type M = { w: ("a" | "b")[]; n: H };
"#,
    );
    for class in 0..CLASSES {
        source += &format!(
            "class C{class} {{ g() {{ return ({{ w: [\"a\"], n: new C{}() }} as M); }} }}\n",
            class + 1
        );
    }
    source += &format!(
        r#"class C{CLASSES} {{ g() {{ return {{ w: ["a"] as ("a" | "b")[] }}; }} }}
function take(q: H): number {{ return q.g().w.push("c"); }}
take(new C{CLASSES}());
take(new C0());
"#
    );
    let found = on_a_small_stack(source);
    // (The last class's is told; each other's holds a method with a cast.)
    assert_eq!(found.len(), 1, "{found:?}");
}
