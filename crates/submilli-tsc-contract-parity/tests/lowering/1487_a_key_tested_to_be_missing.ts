// result: d|d|d|d|d|d|missing|true|d
// A record's key or a match's group that a test or an assertion found to be
// missing, then read into a `const`: the value is `undefined`, and the read
// throws nothing (upstream's SUB-2898, which trapped or threw at
// `94e43f41d`; PRF-411).
function assert(c: boolean): asserts c {
  if (!c) {
    throw new Error("assertion");
  }
}
function thrown(r: Record<string, string>, key: string): string {
  if (r[key] !== undefined) throw new Error("present");
  const v = r[key];
  return v ?? "d";
}
function asserted(r: Record<string, string>, key: string): string {
  assert(r[key] === undefined);
  const v = r[key];
  return v ?? "d";
}
function literal(r: Record<string, number>): string {
  assert(r["k"] === undefined);
  const v = r["k"];
  return v ?? "d";
}
function group(text: string): string {
  const m = /(a)?b/.exec(text);
  if (m === null) return "no match";
  assert(m[1] === undefined);
  const v = m[1];
  return v ?? "d";
}
function groupThrown(text: string): string {
  const m = text.match(/(a)?b/);
  if (!m) return "no match";
  if (m[1] !== undefined) throw new Error("present");
  const v = m[1];
  return v ?? "d";
}
function property(o: { m: Record<string, string> }, key: string): string {
  assert(o.m[key] === undefined);
  const v = o.m[key];
  return v ?? "d";
}
function tested(r: Record<string, string>, key: string): string {
  if (r[key] === undefined) {
    const v = r[key];
    return v === undefined ? "missing" : "present";
  }
  return r[key];
}
function compared(r: Record<string, string>): boolean {
  assert(r["k"] === undefined);
  const v = r["k"];
  return v === undefined;
}
function typed(r: Record<string, string>): string {
  assert(r["k"] === undefined);
  const v: string | undefined = r["k"];
  return v ?? "d";
}
function main(): string {
  return [
    thrown({ a: "x" }, "b"),
    asserted({ a: "x" }, "b"),
    literal({ a: 1 }),
    group("b"),
    groupThrown("b"),
    property({ m: {} }, "b"),
    tested({}, "b"),
    String(compared({})),
    typed({}),
  ].join("|");
}
