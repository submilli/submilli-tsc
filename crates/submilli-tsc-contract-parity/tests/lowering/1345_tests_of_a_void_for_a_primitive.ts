// result: BAD,ok,none,bad!,not ok,7,-1,2,1,false,none,9n,none,string,number,other,bad,bad,ok,undefined,seen bad,seen ok,3,kept
// A `typeof` of a literal type beside `void` finds any value of the primitive
// type (row `void-value-test`, O-661): what a callback returned in the place of
// `void` is read as the `string`, `number`, `boolean` or `bigint` it is, `===`
// tells the literal, and past the test the value is what it was. PRF-229.
function word(f: () => void): "ok" | void {
  return f();
}
function count(f: () => void): 0 | 1 | void {
  return f();
}
function flag(f: () => void): true | void {
  return f();
}
function big(f: () => void): 1n | void {
  return f();
}
function either(f: () => void): "ok" | 0 | void {
  return f();
}
function read(f: () => void): string {
  const o = word(f);
  if (typeof o === "string") return o === "ok" ? o : o.toUpperCase();
  return "none";
}
function told(f: () => void): string {
  const o = word(f);
  if (typeof o !== "string") return "none";
  if (o === "ok") {
    const k: "ok" = o;
    return k;
  }
  return o + "!";
}
function plain(f: () => void): string {
  return word(f) === "ok" ? "ok" : "not ok";
}
function counted(f: () => void): number {
  const o = count(f);
  return typeof o === "number" ? o : -1;
}
function flagged(f: () => void): string {
  const o = flag(f);
  return typeof o === "boolean" ? String(o) : "none";
}
function bigger(f: () => void): string {
  const o = big(f);
  return typeof o === "bigint" ? String(o) + "n" : "none";
}
function kind(f: () => void): string {
  const o = either(f);
  switch (typeof o) {
    case "string":
      return "string";
    case "number":
      return "number";
    default:
      return "other";
  }
}
function together(f: () => void): string {
  const o = either(f);
  switch (typeof o) {
    case "number":
    case "string": {
      const v: string | number = o;
      return String(v);
    }
  }
  return "undefined";
}
const seen: string[] = [];
function passed(f: () => void): "ok" | void {
  const o = word(f);
  if (typeof o === "string") seen.push("seen " + o);
  return o;
}
function turned(fs: (() => void)[]): number {
  let n = 0;
  for (const f of fs) {
    const o = either(f);
    if (typeof o !== "string") continue;
    n += o.length;
  }
  return n;
}
function assigned(f: () => void): "ok" | void {
  let o;
  o = word(f);
  if (typeof o === "string" || seen.length > 9) seen.push("kept");
  return o;
}
function main(): string {
  passed(() => "bad");
  passed(() => "ok");
  passed(() => 4);
  const out = [
    read(() => "bad"),
    read(() => "ok"),
    read(() => 5),
    told(() => "bad"),
    plain(() => "bad"),
    String(counted(() => 7)),
    String(counted(() => "x")),
    String(counted(() => 2)),
    String(counted(() => 1)),
    flagged(() => false),
    flagged(() => 0),
    bigger(() => 9n),
    bigger(() => 9),
    kind(() => "bad"),
    kind(() => 5),
    kind(() => {}),
    together(() => "bad"),
    String(passed(() => "bad")),
    String(passed(() => "ok")),
    together(() => {}),
    seen.slice(0, 2).join(","),
    String(turned([() => "bad", () => 5, () => {}])),
  ];
  assigned(() => "ok");
  return [...out, seen[seen.length - 1] ?? ""].join(",");
}
