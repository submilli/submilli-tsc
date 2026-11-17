// result: 0
// Regular-expression literals (INT-020): the pattern and the flags as
// written, a new `RegExp` each time the literal runs.
function make(): RegExp { return /a/g; }
function main(): number {
  const r = /a+\/b/gi;
  if (!r.test("AA/b")) return 1;
  if (r.source !== "a+\\/b" || r.flags !== "gi") return 2;
  const m = "x12y".match(/(\d+)/);
  if (m === null || m[1] !== "12") return 3;
  if ("a-b-c".replace(/-/g, "+") !== "a+b+c") return 4;
  const p = make(); p.test("a"); const q = make();
  if (p.lastIndex !== 1 || q.lastIndex !== 0) return 5;
  if (!/^[\w.]+$/.test("a.b") || /[/]/.test("x")) return 6;
  return 0;
}
