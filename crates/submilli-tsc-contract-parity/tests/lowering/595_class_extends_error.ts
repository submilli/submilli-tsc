// result: 0
// Subclasses of the global scope's `Error` (INT-063): with a constructor
// of their own that calls `super(message)` and sets `name`, and with the
// constructor they inherit; thrown and caught, their `message`, `name`
// and `instanceof` of each class; a subclass of a subclass; a method of
// their own; a subclass of `RangeError`.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class AppError extends Error {
  code: number;
  constructor(message: string, code: number) {
    super(message);
    this.name = "AppError";
    this.code = code;
  }
  describe(): string {
    return this.name + "#" + this.code + ": " + this.message;
  }
}
class NotFound extends AppError {
  constructor(what: string) {
    super(what + " not found", 404);
    this.name = "NotFound";
  }
}
class Plain extends Error {}
class Bounds extends RangeError {}
function fail(kind: number): void {
  if (kind === 0) {
    throw new NotFound("page");
  }
  if (kind === 1) {
    throw new Plain("plain");
  }
  throw new Bounds("out");
}
function main(): number {
  const e = new AppError("boom", 7);
  check(e.message === "boom" && e.code === 7 && e.name === "AppError", 1);
  check(e.describe() === "AppError#7: boom", 2);
  check(e instanceof Error && e instanceof AppError, 3);
  try {
    fail(0);
  } catch (caught) {
    check(caught instanceof NotFound && caught instanceof AppError && caught instanceof Error, 4);
    if (caught instanceof NotFound) {
      check(caught.describe() === "NotFound#404: page not found", 5);
      check(caught.code === 404, 6);
    }
  }
  try {
    fail(1);
  } catch (caught) {
    check(caught instanceof Plain && !(caught instanceof AppError), 7);
    if (caught instanceof Error) {
      check(caught.message === "plain" && caught.name === "Error", 8);
    }
  }
  try {
    fail(2);
  } catch (caught) {
    check(caught instanceof Bounds && caught instanceof RangeError && caught instanceof Error, 9);
  }
  const p = new Plain("p");
  check(p.message === "p", 10);
  return failed;
}
