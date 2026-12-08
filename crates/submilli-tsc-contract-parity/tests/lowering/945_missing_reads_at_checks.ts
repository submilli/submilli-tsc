// result: 0
// Row `missing-value` (INT-010), upstream's front-end test `checks.ts`
// (SUB-2148) as a script: each check decides a read that may find no
// value, for an array element, a record key (`r[k]` and `rec.foo`) and a
// match group, read directly or through a local it initializes; a present
// value passes through every check. (The checks through `?.` are
// INT-140's.)
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
function main(): number {
  const a: string[] = ["x"];
  const r: Record<string, string> = { k: "v" };
  const m = /(a)|(b)/.exec("b");
  if (m === null) throw new Error("no match");
  const i = 5;
  const key = "absent";

  // `??`
  check((a[i] ?? "d") === "d", "array ??");
  check((a[0] ?? "d") === "x", "present array ??");
  check((r[key] ?? "d") === "d", "record ??");
  check((r.absent ?? "d") === "d", "dotted record ??");
  check((r.k ?? "d") === "v", "present record ??");
  check((m[1] ?? "d") === "d", "group ??");
  check((m[2] ?? "d") === "b", "present group ??");

  // `===` and `!==`, with `undefined` or any other value
  check(a[i] === undefined, "array ===");
  check(!(r[key] !== undefined), "record !==");
  check(m[1] === undefined && m[2] !== undefined, "group === and !==");
  check(!(a[i] === "x") && r[key] !== "v", "=== and !== with a value");
  check(m[1] !== "a" && m[2] === "b", "group === and !== with a value");

  // `!`, `||`, and the tests of `if`, `while` and `?:`
  check(!a[i], "array !");
  check((r[key] || "or") === "or", "record ||");
  check((r.k || "or") === "v", "present record ||");
  let tested = "";
  if (m[1]) tested += "1";
  if (m[2]) tested += "2";
  check(tested === "2", "group if");
  let loops = 0;
  while (a[loops]) loops += 1;
  check(loops === 1, "array while");
  check((r[key] ? "yes" : "no") === "no", "record ?:");
  check((r[key] && r[key].length > 0 ? "yes" : "no") === "no", "&& in a test");

  // `typeof`
  check(typeof a[i] === "undefined", "array typeof");
  check(typeof r[key] === "undefined" && typeof r.k === "string", "record typeof");
  check(typeof m[1] === "undefined", "group typeof");

  // `switch` compares with `===`.
  let switched = "";
  switch (a[i]) {
    case "x":
      switched = "x";
      break;
    default:
      switched = "default";
  }
  check(switched === "default", "switch goes to default");
  // Without a `default`, nothing matches and the `switch` ends.
  let unmatched = "none";
  switch (a[i]) {
    case "x":
      unmatched = "x";
  }
  check(unmatched === "none", "switch without default");

  // The same checks through a local the read initializes.
  const v = r[key];
  check((v ?? "d") === "d", "local ??");
  check(v === undefined, "local ===");
  check(!v, "local !");
  check(typeof v === "undefined", "local typeof");
  const present = r.k;
  check((present ?? "d") === "v", "present local");
  const group = m[1];
  check((group || "or") === "or", "local group ||");
  return failures;
}
