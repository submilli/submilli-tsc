// result: 0
// A `true` a dictionary or an array may not hold, and a missing object
// negated more than once, as operands with nothing stale: the operator is
// JavaScript's, and nothing throws (PRF-034, round 3's fix check).
type Item = { name: string };
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
const SKIP: Record<string, true> = { b: true };
function word(on: boolean, s: string, key: string): string | true {
  return SKIP[key] || (on ? "maybe" : s);
}
function lookups(on: boolean, s: string, n: number, key: string): void {
  check(SKIP[key] || s, "s", 1);
  check((SKIP[key] && s) ?? "none", "none", 2);
  check(SKIP["b"] && s, "s", 3);
  check(SKIP[key] ?? s, "s", 4);
  check(SKIP[key] || n, 3, 5);
  check(SKIP[key] || (on ? "maybe" : SKIP["b"]), "maybe", 6);
  check(SKIP[key] || (on ? SKIP[key] : "no") || n > 2, true, 7);
  check(SKIP[key] || SKIP[key + "a"] || on, true, 8);
  check((on && SKIP[key]) || key.length > 3, false, 9);
  check((on ? SKIP[key] : s) ?? "none", "none", 10);
  check((on ? SKIP[key] : s) || n, 3, 11);
  check(["a", "b", "q"].filter((k) => (on && SKIP[k]) || k === "q").length, 2, 12);
  const kept = SKIP[key] || s;
  check(kept, "s", 13);
  check(word(true, s, key), "maybe", 14);
  check(word(true, s, "b"), true, 15);
  if (SKIP[key] || (on && SKIP[key])) {
    check(1, 2, 16);
  }
}
function elements(all: true[], c: boolean, n: number): void {
  check((all[0] && n) ?? "none", "none", 20);
  check(all[0] || n, 3, 21);
  check((c && all[0]) || "none", "none", 22);
  check((all[0] ?? null) || n, 3, 23);
  const first = all[0] ?? null;
  check((first && n) ?? "none", "none", 24);
}
function repeated(byId: Record<string, Item>, xs: Item[], strict: boolean): void {
  const hit = byId["a"];
  let said = "found";
  if (!hit && !(hit && strict)) {
    said = "missing";
  }
  check(said, "missing", 30);
  const a = xs[0];
  if (!a && !a) {
    said = "twice";
  }
  check(said, "twice", 31);
  check(!a && !a ? 1 : 2, 1, 32);
  check(!(!a && !a), false, 33);
  check(!a && (!a || strict) ? 1 : 2, 1, 34);
  check(!a && !a, true, 35);
  while (!a && !a) {
    said = "loop";
    break;
  }
  check(said, "loop", 36);
}
function flagged(xs: Item[], n: number): void {
  let found = false;
  [1].forEach((x) => {
    found = x > 3;
  });
  const v = (xs[0] ?? null) && !found;
  check(v || 5, 5, 50);
  const text = `${n}`[5] || (check(n, 3, 52), found);
  check(text, false, 51);
}
function nested(u: { ok: true }, y: true, b: boolean, s: string, m: Record<string, string>, xs: Item[]): void {
  const shown = u.ok || b || (s && b && m["a"]);
  check(shown, true, 60);
  check(u.ok || b || (s && b && xs[0]), true, 61);
  check((y || b) || ((s && b) ?? xs[0]), true, 62);
  check(!(y || b) && ((s && b) && xs[0]), false, 63);
  const kept = y || (s || m["a"]);
  check(kept || "none", true, 64);
  check(kept ?? 5, true, 65);
  const flag = !y && (xs || m["a"]);
  check(flag || "none", "none", 66);
  check([y || b || (xs || m["a"])].length, 1, 67);
}
enum Level {
  Low = 1,
  High,
}
function leveled(level: Level, zero: 0 | 1): void {
  check((level ?? [zero][0]) || !zero, Level.Low, 89);
}
type Plugin = { run: () => string };
function held(y: true, c: boolean, p: Plugin, make: () => string, m: Record<string, string>, ps: Plugin[]): void {
  check(y || (p ?? m["x"]), true, 80);
  check(y || c || (make || m["x"]), true, 81);
  check(!y && (make ?? ps[0]), false, 82);
  const own = p || (c && ps[0]);
  check(y || own, true, 83);
  check(own ?? 5, p, 84);
  const word = m["x"] as string | undefined;
  check(y || word, true, 85);
  check(word ?? "none", m["x"] === undefined ? "none" : "w", 86);
  check(y || c || (m["x"] as string | undefined), true, 87);
  check(y || c || ((m["x"] ?? null) as string | undefined), true, 88);
}
type Job = { mode: "fast" | "slow" | null; item: Item | null; plug: Plugin | null; paused: boolean };
function picked(job: Job, names: string[]): void {
  if (job.mode === null || job.item === null || job.plug === null || job.paused) {
    return;
  }
  const last = names[0] === undefined ? 5 : "n";
  check(job.mode || !job.paused || names[0] || 5, "fast", 90);
  const mode = job.mode || !job.paused || names[0];
  check(mode || 5, "fast", 91);
  check(mode ?? 5, "fast", 92);
  const item = (job.item && !job.paused && names[0]) || 5;
  check(item, last, 93);
  const plug = (job.plug && !job.paused) ?? names[0];
  check(plug ?? 5, true, 94);
  const kept = { mode: (job.mode && !job.paused) ?? names[0] };
  check(kept.mode || 5, true, 95);
}
function hoisted(job: Job, k: "a" | "b", c: boolean, names: string[], plugin: Plugin): void {
  if (job.mode === null || job.paused) {
    return;
  }
  const early = (): string | number | true => mode || names[0] || 5;
  const mode = job.mode || !job.paused;
  const label = (k ?? names[0]) || (c && names[1]);
  const run = (plugin ?? names[0]) ?? c;
  const word = names[0] as string | undefined;
  check(early(), "fast", 100);
  picks();
  function picks(): void {
    const kept = mode || names[0] || 5;
    check(kept, "fast", 101);
    check(c || (c && label) || 7, true, 102);
    const other = c || (!c && run) || 7;
    check(other, true, 103);
    check(label || 5, "a", 104);
    check(word ?? "none", names[0] === undefined ? "none" : "n", 105);
  }
}
function asserted(job: Job, c: boolean, yes: true, rows: { n: string }[], items: Item[]): void {
  if (job.mode === null || job.item === null || job.paused) {
    return;
  }
  const seen = (): unknown => yes || (entry ?? rows[0]);
  const led = (): unknown => first ?? "none";
  const entry = c ? !job.paused : job.item;
  const first = (rows[0] as { n: string }) ?? 5;
  check(seen(), true, 110);
  check(led(), rows[0] ?? 5, 111);
  check(yes || (entry ?? rows[0]), true, 112);
  const other = (rows[0] as { n: string }) || !job.paused;
  check(other || "none", rows[0] ?? true, 113);
  const on = (items[0] as { name: string }) && !yes;
  check(on ? "on" : "off", "off", 114);
  const kept = (items[0] as { name: string }) && !job.paused;
  check(kept ? "on" : "off", items[0] ? "on" : "off", 115);
  check(!kept, !items[0], 116);
  const again = c && kept;
  if (again) {
    check(items.length, 1, 117);
  }
  const both = (!items[0] || !job.item) && (yes || (items[0] as { name: string }));
  check(both ? "none" : "some", items[0] ? "some" : "none", 118);
  const lone = (items[0] as { name: string }) && !items[1];
  check(lone ? "on" : "off", items[0] ? "on" : "off", 119);
  let word = "none";
  switch (lone) {
    case false:
      word = "off";
      break;
    default:
      word = lone ? "on" : "missing";
  }
  check(word, items[0] ? "on" : "missing", 120);
}
function labelled(k: "a" | "b", c: boolean, ns: number[]): void {
  const label = k || (c ? ns[0] : `u ${k}`);
  check(label, "a", 70);
}
class State {
  idle: boolean = false;
}
function mark(state: State, queue: Item[]): boolean {
  return (state.idle = queue[0] && !queue[1]);
}
function assigned(state: State, items: Item[], job: Job, ready: boolean): void {
  if (job.paused) {
    return;
  }
  let word = "off";
  let maybe: boolean | undefined = false;
  if ((maybe = items[0] && !items[1])) {
    word = "on";
  }
  check(word, items.length === 1 ? "on" : "off", 121);
  check(maybe ? "on" : "off", word, 122);
  const row = items[0] as Item | null;
  const both = !items[1] && (row && ready);
  check(both ? "last" : "more", items.length === 1 && ready ? "last" : "more", 123);
  const open = ready || (items[0] as { name: string });
  const only = !items[1] && open;
  check(only ? "last" : "more", items.length === 1 || (!items[1] && ready) ? "last" : "more", 124);
  if (!items[0]) {
    return;
  }
  let last = false;
  let other = false;
  word = "off";
  if ((last = items[0] && !items[1])) {
    word = "on";
  }
  check(word, items.length === 1 ? "on" : "off", 125);
  if ((other = last = items[0] && !job.paused)) {
    word = other && last ? "both" : "off";
  }
  check(word, "both", 126);
  check(mark(state, items), items.length === 1, 127);
  check(state.idle, items.length === 1, 128);
  const on = new State();
  on.idle = true;
  on.idle &&= items[0] && !job.paused;
  check(on.idle, true, 129);
  check((on.idle &&= items[0] && !items[1]), items.length === 1, 130);
  items.forEach((_, i) => (on.idle = items[i] && !job.paused));
  check(on.idle, true, 131);
}
function text(value: unknown): string {
  return typeof value + " " + String(value);
}
function rules(items: Item[], ready: boolean, spare: number): void {
  const row = items[0] as Item | null;
  const last = !items[1] && (row && ready);
  if (last) {
    check(String(last || "?"), "true", 132);
    check(text(last ?? spare), "boolean true", 133);
    check(text(last || spare), "boolean true", 134);
    check(text(last && spare), "number 7", 135);
    check(text(last && (last || spare)), "boolean true", 136);
    check(text(ready ? last : spare), "boolean true", 137);
    check(text((ready ? last : spare) || 9), "boolean true", 138);
    check(typeof last, "boolean", 139);
    check(typeof (last || spare), "boolean", 140);
    check(last || spare ? "on" : "off", "on", 141);
    const kept: unknown = last || spare;
    check(kept, true, 142);
    const read = last || spare;
    check(read ? "on" : "off", "on", 143);
    check(`${last || spare}`, "true", 144);
    check([last || spare].length, 1, 145);
    check((last || spare) === spare, false, 146);
    check(text((last || spare)!), "boolean true", 152);
    const sure: boolean = (last || ready)!;
    check(sure, true, 153);
    check("last: " + (ready ? last : row), "last: true", 154);
    check(`${ready ? last : spare}`, "true", 155);
    check(typeof (ready ? items[3] : last), "undefined", 156);
    const next = ready ? items[3] : last;
    check(next ? "some" : "none", "none", 157);
    check(text(last ? last : () => "r"), "boolean true", 158);
    let joined = "last: ";
    joined += ready ? last : row;
    check(joined, "last: true", 159);
  } else {
    check(items.length === 1 && ready, false, 147);
  }
}
function awaited(items: Item[], ready: boolean, spare: number): void {
  const row = items[0] as Item | null;
  const later = (): string => (open ? text(open || spare) : "shut");
  const open = !items[1] && (row && ready);
  check(later(), items.length === 1 && ready ? "boolean true" : "shut", 148);
}
class Log {
  kind: "log" = "log";
  write(line: string): string {
    return "log " + line;
  }
  flag(on: boolean): string {
    return "log " + String(on);
  }
}
class Net {
  kind: "net" = "net";
  write(line: string, retries?: number): string {
    return "net " + line + String(retries ?? 0);
  }
  flag(on: boolean, retries?: number): string {
    return "net " + String(on) + String(retries ?? 0);
  }
}
type Sink = { flag(on: unknown): string };
function sent(sink: Log | Net, lines: string[], items: Item[], item: Item): void {
  const isLog = sink.kind === "log";
  check(sink.write(lines[0]), isLog ? "log a" : "net a0", 149);
  check(sink.flag(!items[1] && !lines[2]), isLog ? "log true" : "net true0", 150);
  const any: Sink | Log = isLog ? new Log() : { flag: (on: unknown) => "any " + String(on) };
  check(any.flag(items[0] && !item), isLog ? "log false" : "any false", 151);
}
// (An assertion to a type no cast tests, with room for the missing value.)
type Runner = { run: () => string };
function unlisted(runners: Runner[], on: boolean): void {
  const found = runners[0] || (on && (runners[0] as Runner | undefined));
  check(found ? found.run() : "none", runners.length > 0 ? "r" : "none", 160);
  const first = runners[0];
  const again = first || (first as Runner | undefined);
  check(again === undefined, runners.length === 0, 161);
  // (With none too, where only its truth or its kind is used.)
  const assumed = runners[0] ?? (runners[0] as Runner);
  check(assumed ? "r" : "none", runners.length > 0 ? "r" : "none", 162);
  if (!first) {
    check(typeof (first as Runner | string), "undefined", 163);
    check((first as () => string) ? "r" : "none", "none", 164);
  }
  // (Of a local that may be a boolean too.)
  const either = on && runners[0];
  if (either !== false && !either) {
    const none = either as Runner | undefined;
    check(none ? "r" : "none", "none", 165);
  }
  const hidden = (runners[0] as { run: unknown }) && !runners[1];
  if (hidden !== false && !hidden) {
    const none = hidden as Runner | undefined;
    check(none ? "r" : "none", "none", 166);
  }
}
// (Read by a function hoisted above it, and by a closure before it.)
function aboveLocals(items: Item[], names: string[], ready: boolean): void {
  const only = items[0] && !items[1];
  const label = only ? only : names[3];
  const picked = ready && only;
  check(first(), items[1] ? "z" : "true", 167);
  check(second(), items[1] ? "k" : true, 168);
  check(third(), items[1] ? "k" : true, 169);
  function first(): string {
    return String(label ?? "k");
  }
  function second(): unknown {
    return only || "k";
  }
  function third(): unknown {
    return picked || "k";
  }
}
function beforeLocals(items: Item[], ready: boolean): void {
  let found = false;
  items.forEach(() => {
    found = true;
  });
  const show = () => String(value || 1);
  const value = ready ? !found : items[1];
  check(show(), "1", 170);
  const text = () => label || "k";
  const only = items[0] && !items[1];
  const label = ready ? only : null;
  check(text(), items[1] ? "k" : true, 171);
}
function main(): number {
  lookups(true, "s", 3, "a");
  elements([], true, 3);
  repeated({}, [], false);
  flagged([], 3);
  nested({ ok: true }, true, true, "s", {}, []);
  nested({ ok: true }, true, false, "", { a: "q" }, [{ name: "n" }]);
  leveled(Level.Low, 0);
  const plugin = { run: () => "r" };
  held(true, true, plugin, () => "f", {}, []);
  held(true, false, plugin, () => "f", { x: "w" }, [plugin]);
  picked({ mode: "fast", item: { name: "i" }, plug: plugin, paused: false }, []);
  picked({ mode: "fast", item: { name: "i" }, plug: plugin, paused: false }, ["n"]);
  hoisted({ mode: "fast", item: null, plug: null, paused: false }, "a", true, [], plugin);
  hoisted({ mode: "fast", item: null, plug: null, paused: false }, "a", true, ["n"], plugin);
  const job: Job = { mode: "fast", item: { name: "i" }, plug: null, paused: false };
  asserted(job, true, true, [], []);
  asserted(job, true, true, [{ n: "r" }], [{ name: "n" }]);
  assigned(new State(), [], job, true);
  assigned(new State(), [], job, false);
  assigned(new State(), [{ name: "n" }], job, true);
  assigned(new State(), [{ name: "n" }, { name: "m" }], job, false);
  rules([{ name: "n" }], true, 7);
  rules([{ name: "n" }], false, 7);
  rules([{ name: "n" }, { name: "m" }], true, 7);
  rules([], true, 7);
  awaited([{ name: "n" }], true, 7);
  awaited([{ name: "n" }], false, 7);
  sent(new Log(), ["a"], [{ name: "n" }], { name: "p" });
  sent(new Net(), ["a"], [{ name: "n" }], { name: "p" });
  labelled("a", true, []);
  labelled("a", true, [1]);
  unlisted([], true);
  aboveLocals([{ name: "n" }], [], true);
  aboveLocals([{ name: "n" }, { name: "m" }], ["w", "x", "y", "z"], true);
  beforeLocals([{ name: "n" }], true);
  beforeLocals([{ name: "n" }, { name: "m" }], true);
  unlisted([plugin], true);
  return failed;
}
