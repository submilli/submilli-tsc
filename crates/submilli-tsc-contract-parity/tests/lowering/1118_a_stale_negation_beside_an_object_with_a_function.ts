// result: 0
// `!found` of a `found` a closure or a call set, kept in place of a value
// whose type holds a function, which no cast tests: a `false` taken for one is
// no value of the type, so it is a `TypeError` where it is made, never an
// object that is always truthy (PRF-034, round 3's fix check). So is a default
// of another type beside an asserted element that is missing, a missing one
// beside an assertion of a stale value, and a boolean TypeScript rules out
// where a number, a string or an object is taken, or a value is thrown.
type Runner = { run: () => string };
type Plugin = { name: string; run: () => string };
type Predicate = boolean | (() => boolean);
let failed = 0;
let bad = false;
let kind: "a" | "b" | null = "a";
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
function spoil(): void {
  bad = true;
  kind = null;
}
function outcome(run: () => string): string {
  bad = false;
  kind = "a";
  try {
    return run();
  } catch (error) {
    return error instanceof TypeError ? "TypeError" : "other";
  }
}
function pick(names: string[], fallback: Plugin): string {
  let found = false;
  names.forEach((name) => {
    if (name === "z") {
      found = true;
    }
  });
  const use = !found && fallback;
  return use ? use.run() : "found";
}
function start(plugin: Plugin, signal: { aborted: boolean }, tick: () => void): string {
  if (signal.aborted) {
    return "aborted";
  }
  tick();
  const ready = !signal.aborted && plugin;
  if (!ready) {
    return "aborted";
  }
  return "ran " + ready.name;
}
function branch(c: boolean, test: () => boolean): string {
  if (bad) {
    return "-";
  }
  spoil();
  const on: Predicate = c ? !bad : test;
  return on ? "yes" : "no";
}
function every(tests: ((n: string) => boolean)[], byName: Map<string, () => string>): string {
  if (bad) {
    return "-";
  }
  spoil();
  const list = !bad && tests;
  const map = !bad && byName;
  return list && map ? "all" : "none";
}
function label(c: boolean, make: () => string): string {
  if (kind === null) {
    return "-";
  }
  spoil();
  const value = kind || (c ? make : `u ${kind}`);
  return typeof value;
}
function present(c: boolean, xs: Plugin[], make: () => string): string {
  const value = c ? !!xs[0] : make;
  return value ? "yes" : "no";
}
function hook(plugins: Record<string, Plugin>, strict: boolean): string {
  const found = (plugins["q"] as Runner) ?? strict;
  return found ? "on" : "off";
}
let current: Runner | null = { run: () => "r" };
function stop(): void {
  current = null;
}
function next(plugins: Plugin[], names: Record<string, string>): string {
  if (current === null) {
    return "-";
  }
  stop();
  try {
    const value = ((plugins[0] as { name: string }) && (current as { run: () => string })) ?? names["q"];
    return value ? "some" : "none";
  } finally {
    current = { run: () => "r" };
  }
}
// (An operator of the local and of an element, inside another operator.)
type Row = { id: string; name: string };
function within(rows: Row[], use: number, ready: boolean): string {
  const last = (rows[0] as { name: string }) && !rows[1];
  if (!last) {
    return "more";
  }
  switch (use) {
    case 0:
      return String((ready ? "yes" : (last && rows[0])) || 5);
    case 1:
      return String((ready ? false : (last && rows[0])) && 5);
    case 2:
      return String(ready || (last && rows[0]) || 5);
    case 3:
      return String((ready ? !rows[1] : (last && rows[1] && rows[0])) || 5);
    case 4:
      return String((!last && !ready) || (ready ? ready : (last && rows[0])) || 5);
    default:
      return String((ready ? !rows[1] : (last && rows[1] && rows[0])) && 5);
  }
}
// (Asked about by a closure before it.)
function asked(rows: Row[], use: number, ready: boolean): string {
  const last = (rows[0] as { name: string }) && !rows[1];
  if (!last) {
    return "more";
  }
  if (use === 0) {
    const show = () => typeof (value || 1);
    const value = (ready ? "yes" : (rows[1] && last)) || 5;
    return show();
  }
  if (use === 1) {
    const value = ready || (rows[1] && last) || 5;
    return show();
    function show(): string {
      return String(value || 1);
    }
  }
  const show = () => String(kept || 1);
  const value = (ready ? false : (rows[1] && last)) && 5;
  const kept = !rows[1] || value;
  return show();
}
function sole(plugins: Plugin[], use: number, spare: number): string {
  const row = plugins[0] as { name: string } | null;
  const last = !plugins[1] && (row && spare > 0);
  if (!last) {
    return "more";
  }
  switch (use) {
    case 0:
      return String((last || spare) * 2);
    case 1:
      return (last || spare) < 2 ? "less" : "not";
    case 2:
      return (last || "none") as string;
    case 3:
      return last && "none";
    case 4: {
      const hook = last ? last : plugins[0];
      return hook ? "some" : "none";
    }
    case 5: {
      let total = 0;
      total += last || spare;
      return String(total);
    }
    case 6: {
      const marks = [1];
      marks[last && spare] = 1;
      return String(marks.length);
    }
    case 7:
      return "abc".slice(last);
    case 8:
      return ["a", "b"].join(last);
    case 9:
      throw last;
    case 10:
      throw last && spare;
    default:
      return last || "none";
  }
}
function main(): number {
  const plugin: Plugin = { name: "p", run: () => "ran" };
  check(outcome(() => pick(["y"], plugin)), "ran", 1);
  check(outcome(() => pick(["z"], plugin)), "TypeError", 2);
  const signal = { aborted: false };
  check(outcome(() => start(plugin, signal, () => {})), "ran p", 3);
  check(
    outcome(() => start(plugin, signal, () => { signal.aborted = true; })),
    "TypeError",
    4,
  );
  check(outcome(() => branch(false, () => true)), "yes", 5);
  check(outcome(() => branch(true, () => true)), "TypeError", 6);
  check(outcome(() => every([], new Map())), "TypeError", 7);
  check(outcome(() => label(true, () => "f")), "function", 8);
  check(outcome(() => label(false, () => "f")), "TypeError", 9);
  check(outcome(() => present(true, [plugin], () => "f")), "yes", 10);
  check(outcome(() => present(false, [], () => "f")), "yes", 11);
  check(outcome(() => present(true, [], () => "f")), "TypeError", 12);
  check(outcome(() => hook({ q: plugin }, false)), "on", 13);
  check(outcome(() => hook({}, false)), "TypeError", 14);
  check(outcome(() => next([plugin], {})), "TypeError", 15);
  check(outcome(() => next([], { q: "" })), "TypeError", 16);
  check(outcome(() => next([], {})), "other", 17);
  check(outcome(() => sole([plugin], 0, 0)), "more", 18);
  check(outcome(() => sole([plugin], 0, 1)), "TypeError", 19);
  check(outcome(() => sole([plugin], 1, 1)), "TypeError", 20);
  check(outcome(() => sole([plugin], 2, 1)), "TypeError", 21);
  check(outcome(() => sole([plugin], 3, 1)), "none", 22);
  for (let use = 4; use < 12; use += 1) {
    check(outcome(() => sole([plugin], use, 1)), "TypeError", 19 + use);
  }
  const rows = [{ id: "a", name: "b" }];
  const ready = ["yes", "false", "true", "true", "true", "TypeError"];
  const waiting = ["[object Object]", "TypeError", "[object Object]", "other", "[object Object]", "other"];
  for (let use = 0; use < 6; use += 1) {
    check(outcome(() => within(rows, use, true)), ready[use], 31 + use);
    check(outcome(() => within(rows, use, false)), waiting[use], 37 + use);
  }
  for (let use = 0; use < 3; use += 1) {
    check(outcome(() => asked(rows, use, true)), ["string", "true", "TypeError"][use], 43 + use);
    check(outcome(() => asked(rows, use, false)), "other", 46 + use);
  }
  return failed;
}
