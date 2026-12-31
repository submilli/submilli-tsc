// result: 0
// The compiler's intrinsics read as values, the feature `intrinsic-values`
// (O-97, PRF-009): `JSON.parse`, `JSON.stringify` and `assert` held,
// passed, in an object, returned and compared, and called through what
// holds them.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
type Parse = (text: string) => unknown;
function apply<T, R>(f: (value: T) => R, value: T): R {
  return f(value);
}
function parser(): Parse {
  return JSON.parse;
}
function main(): number {
  const parse = JSON.parse;
  check(parse("1") === 1, 1);
  const stringify = JSON["stringify"];
  check(stringify([1, "a"]) === '[1,"a"]', 2);
  check(["1", "[2]"].map((text) => apply(JSON.parse, text)).length === 2, 3);
  // (`assert` asserts, so what it is called through has a written type,
  // TS2775: PRF-134.)
  const o: { read: Parse; test: (ok: boolean) => void } = { read: JSON.parse, test: assert };
  o.test(true);
  check(o.read("true") === true, 4);
  check(parser()("null") === null, 5);
  check(typeof JSON.parse === "function" && JSON.parse === parse, 6);
  let failure = "";
  const must: (ok: boolean, message?: string) => void = assert;
  try {
    must(false, "no");
  } catch (e) {
    failure = e.message;
  }
  check(failure.includes("no"), 7);
  return failed;
}
