// result: 0
// Characters of a regular expression the runtime's engine takes for syntax
// of its own and JavaScript for themselves: `&&`, `--` and `~~` in a class,
// a range beside a class escape, `\<` and `\>` (row `regexp-class-operators`,
// SUB-2847, PRF-009; the gate of row `regex-features` rejects only what the
// engine does not run).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function main(): number {
  check(/^[a&&b]+$/.test("a&b"), 1);
  check(/^[+--]$/.test(","), 2);
  check(/^[!--]$/.test("%"), 3);
  check(/^[a~~b]+$/.test("a~b"), 4);
  check(/^\<a$/.test("<a") && /^a\>$/.test("a>"), 5);
  check(!/\<a/.test("a"), 6);
  check(!/a\>/.test("a"), 7);
  check(!/^[\d-a-z]+$/.test("y"), 8);
  check(/^[\w&-]+$/.test("a&-"), 9);
  return failed;
}
