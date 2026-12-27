// result: 0
// `let found = false` that a closure sets: TypeScript types `!found` `true`
// past the call, and `!found && strict` by `strict` alone. The operator gives
// the `false` JavaScript's does (PRF-034), stored where its type says otherwise
// too (INT-161).
let failed = 0;
function check(got: unknown, expected: unknown, id: number): void {
  if (got !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
function thrown(use: () => unknown, id: number): void {
  try {
    check(use(), "a TypeError", id);
  } catch (error) {
    check(error instanceof TypeError, true, id);
  }
}
function yes(): boolean {
  return true;
}
function name(): string {
  return "nm";
}
function conditions(xs: number[], strict: boolean, n: number, s: string): void {
  let found = false;
  let late = false;
  xs.forEach(() => {
    found = true;
    late = true;
  });
  let got = "some";
  if (!found && strict) {
    got = "none";
  }
  check(got, "some", 1);
  check(!found && yes() ? "ok" : "bad", "bad", 2);
  check(!found && !late && yes() ? "x" : "y", "y", 3);
  check(!found || n ? 1 : 2, 1, 4);
  check(!found && n && s ? 1 : 2, 2, 5);
  check(!(!found && n), true, 6);
  const ok = !found && yes();
  check(ok, false, 7);
  check(!!found && yes(), true, 8);
}
function loops(): void {
  let done = false;
  let i = 0;
  const step = (): void => {
    i++;
    if (i === 3) {
      done = true;
    }
  };
  while (!done && i < 10) {
    step();
  }
  check(i, 3, 10);
  let empty = false;
  const items = [1, 2, 3, 4];
  while (!empty && items.length) {
    items.pop();
    [1].forEach(() => {
      empty = items.length === 1;
    });
  }
  check(items.length, 1, 11);
}
function values(xs: number[]): void {
  let bad = false;
  xs.forEach(() => {
    bad = true;
  });
  const stored = (): string => {
    let wrong = false;
    xs.forEach(() => {
      wrong = true;
    });
    const text: string = !wrong && name();
    return text;
  };
  check(stored(), false, 20);
  check((!bad && name()) ? 1 : 2, 2, 21);
}
function kept(xs: number[]): void {
  let bad = false;
  xs.forEach(() => {
    bad = true;
  });
  const text: string = !bad && name();
  check(text, "nm", 30);
}
function main(): number {
  conditions([1], true, 1, "s");
  loops();
  values([1]);
  kept([]);
  return failed;
}
