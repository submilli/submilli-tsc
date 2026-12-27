// result: 0
// `!found` of a `found` a closure or a call set, beside a value whose type holds
// a function, which no cast tests: the boolean it is, to each use of it (PRF-034,
// round 3's fix check; INT-161). Where ours throws a `TypeError` instead, as
// where the library takes a number, is `tests/ruled_out.rs`.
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
    default:
      return last || "none";
  }
}
function main(): number {
  const plugin: Plugin = { name: "p", run: () => "ran" };
  check(outcome(() => pick(["y"], plugin)), "ran", 1);
  check(outcome(() => pick(["z"], plugin)), "found", 2);
  const signal = { aborted: false };
  check(outcome(() => start(plugin, signal, () => {})), "ran p", 3);
  check(
    outcome(() => start(plugin, signal, () => { signal.aborted = true; })),
    "aborted",
    4,
  );
  check(outcome(() => branch(false, () => true)), "yes", 5);
  check(outcome(() => branch(true, () => true)), "no", 6);
  check(outcome(() => every([], new Map())), "none", 7);
  check(outcome(() => label(true, () => "f")), "function", 8);
  check(outcome(() => label(false, () => "f")), "string", 9);
  check(outcome(() => present(true, [plugin], () => "f")), "yes", 10);
  check(outcome(() => present(false, [], () => "f")), "yes", 11);
  check(outcome(() => present(true, [], () => "f")), "no", 12);
  check(outcome(() => hook({ q: plugin }, false)), "on", 13);
  check(outcome(() => sole([plugin], 0, 0)), "more", 18);
  check(outcome(() => sole([plugin], 0, 1)), "2", 19);
  check(outcome(() => sole([plugin], 1, 1)), "less", 20);
  check(outcome(() => sole([plugin], 3, 1)), "none", 22);
  check(outcome(() => sole([plugin], 4, 1)), "some", 23);
  check(outcome(() => sole([plugin], 5, 1)), "1", 24);
  check(outcome(() => sole([plugin], 6, 1)), "2", 25);
  check(outcome(() => sole([plugin], 11, 1)), true, 30);
  const rows = [{ id: "a", name: "b" }];
  const ready = ["yes", "false", "true", "true", "true", "5"];
  const waiting = ["[object Object]", "5", "[object Object]", "5", "[object Object]", "undefined"];
  for (let use = 0; use < 6; use += 1) {
    check(outcome(() => within(rows, use, true)), ready[use], 31 + use);
    check(outcome(() => within(rows, use, false)), waiting[use], 37 + use);
  }
  for (let use = 0; use < 3; use += 1) {
    check(outcome(() => asked(rows, use, true)), ["string", "true", "true"][use], 43 + use);
    check(outcome(() => asked(rows, use, false)), ["number", "5", "true"][use], 46 + use);
  }
  return failed;
}
