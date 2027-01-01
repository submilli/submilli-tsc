// result: 0
// Statements TypeScript ends at line breaks: before `else`, inside a block
// comment, after `let` and `const`, before a declarator list's `,`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
function pick(c: boolean): number {
  if (c) return 1
  else return 2
}
function commented(): number {
  let a = 1 /*
  */ let b = 2
  return a + b
}
function split(): number {
  let
  x = 3
  const
  y = 4
  , z = 5
  return x + y + z
}
function main(): number {
  check(pick(true) === 1, 1)
  check(pick(false) === 2, 2)
  check(commented() === 3, 3)
  check(split() === 12, 4)
  return failed
}
