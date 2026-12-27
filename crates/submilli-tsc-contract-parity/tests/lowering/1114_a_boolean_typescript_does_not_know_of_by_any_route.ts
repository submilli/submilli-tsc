// result: 0
// The `!found` that TypeScript types `true` past the callback that sets
// `found`, brought to an operator by an assignment, a call, a member, an
// element, a pattern or a parameter: the operator is JavaScript's, and the
// back end's trap of a `true` that is `false` is never reached (PRF-034,
// round 3).
type Box = { v: number | null; on: boolean };
type Job = { done: boolean };
let failed = 0;
let ready = false;
let again = false;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
function same<T>(value: T): T {
  return value;
}
function init(): void {
  ready = true;
}
function fill(box: Box): void {
  box.v = 7;
  box.on = false;
}
class Held {
  static on: true = true;
  readonly on: true;
  constructor(on: true) {
    this.on = on;
  }
  get got(): true {
    return this.on;
  }
  give(): true {
    return this.on;
  }
}
function assigned(xs: number[], n: number, strict: boolean): void {
  let found = false;
  xs.forEach((x) => {
    if (x > 1) {
      found = true;
    }
  });
  let missing = false;
  missing = !found;
  check(missing && strict ? "missing" : "ok", "ok", 1);
  check(!missing || n > 5 ? 1 : 2, 1, 2);
  let late: boolean;
  check((late = !found) && n ? 1 : 2, 2, 3);
  late = late = !found;
  check(late && n ? 1 : 2, 2, 4);
  let both = true;
  both &&= !found;
  check(both && n ? 1 : 2, 2, 5);
  let either = false;
  either ||= !found;
  check(either && n ? 1 : 2, 2, 6);
  let branch = true;
  if (n > 0) {
    branch = !found;
  }
  check(branch && n ? 1 : 2, 2, 7);
  let picked = true;
  switch (n) {
    case 3:
      picked = !found;
      break;
    default:
      picked = true;
  }
  check(picked && n ? 1 : 2, 2, 8);
  let copy = found;
  copy = found;
  check(!copy && n ? 1 : 2, 2, 9);
  let ok = false;
  try {
    ok = !found;
    check(ok && n ? "ok" : "bad", "bad", 10);
  } catch {
    check(1, 2, 11);
  }
}
function loops(jobs: Job[], max: number): void {
  let n = 0;
  let more = true;
  while (more && n < max) {
    n++;
    for (const job of jobs) {
      if (!job.done) {
        jobs.forEach((one) => {
          one.done = true;
        });
        more = !job.done;
      }
    }
  }
  check(n, 1, 20);
  init();
  if (!ready) {
    return;
  }
  again = ready;
  check(again && max ? 1 : 2, 1, 21);
}
function globals(retry: boolean): void {
  if (ready) {
    return;
  }
  init();
  again = !ready;
  check(again && retry ? 1 : 2, 2, 22);
}
function paths(box: Box, n: number): void {
  if (box.v !== null || !box.on) {
    return;
  }
  fill(box);
  let value = null as number | null;
  value = box.v;
  check(!value && n ? 1 : 2, 2, 30);
  let on = false;
  on = box.on;
  check(on && n ? 1 : 2, 2, 31);
}
function routes(xs: number[], n: number): void {
  let found = false;
  xs.forEach(() => {
    found = true;
  });
  check(same(!found) && n ? 1 : 2, 2, 40);
  check(!same(found) && n ? 1 : 2, 2, 41);
  const field = { on: !found } as const;
  check(field.on && n ? 1 : 2, 2, 42);
  const { on } = { on: !found } as const;
  check(on && n ? 1 : 2, 2, 43);
  const [first] = [!found] as const;
  check(first && n ? 1 : 2, 2, 44);
  const all: true[] = [!found];
  check(all[0] && n ? 1 : 2, 2, 45);
  for (const one of [!found] as const) {
    check(one && n ? 1 : 2, 2, 46);
  }
  const given = (value: true): number => (value && n ? 1 : 2);
  check(given(!found), 2, 47);
  const held = new Held(!found);
  check(held.on && n ? 1 : 2, 2, 48);
  check(held.got && n ? 1 : 2, 2, 49);
  check(held.give() && n ? 1 : 2, 2, 50);
  Held.on = !found;
  check(Held.on && n ? 1 : 2, 2, 51);
  check((n > 1 ? all[0] : true) && n ? 1 : 2, 2, 52);
}
function missing(xs: boolean[], names: string[]): void {
  let found = false;
  xs.forEach(() => {
    found = true;
  });
  const both = (names[0] ?? null) && !found;
  check(both ? 1 : 2, 2, 60);
}
function main(): number {
  assigned([2], 3, true);
  globals(true);
  loops([{ done: false }], 5);
  paths({ v: null, on: true }, 3);
  routes([1], 3);
  missing([true], []);
  return failed;
}
