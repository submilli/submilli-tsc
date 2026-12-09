// result: 0
// Several typed catch clauses (row `typed-multi-catch`, O-96, PRF-012):
// each clause binds the errors of its class and its subclasses, tried in
// order; a subclass before its base; a catch-all last (an unannotated
// variable is an `Error`, row `catch-binding-error`); a pattern of a
// clause's class; `finally` after each clause; a clause that rethrows;
// jumps out of a later clause; nested `try`s; closures over a later
// clause's variable; at the top level.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class HttpError extends Error {
  status: number;
  constructor(status: number) {
    super("http " + status);
    this.status = status;
  }
}
class NotFound extends HttpError {
  constructor() {
    super(404);
  }
}
function raise(k: number): void {
  if (k === 0) throw new NotFound();
  if (k === 1) throw new HttpError(500);
  if (k === 2) throw new TypeError("t");
  if (k === 3) throw new RangeError("r");
}
function dispatch(k: number): string {
  let out = "";
  try {
    raise(k);
    out += "none";
  } catch (e: NotFound) {
    out += "notfound " + e.status;
  } catch (e: HttpError) {
    out += "http " + e.status;
  } catch ({ message }: TypeError) {
    out += "type " + message;
  } catch (e) {
    out += "other " + e.message;
  } finally {
    out += ";";
  }
  return out;
}
function rethrowing(k: number): string {
  let out = "";
  try {
    try {
      raise(k);
    } catch (e: HttpError) {
      out += "h";
      throw new TypeError("from " + e.status);
    } catch (e: TypeError) {
      out += "t";
    } finally {
      out += "f";
    }
  } catch (e) {
    out += "|" + e.message;
  }
  return out;
}
function jumps(ks: number[]): string {
  let out = "";
  for (const k of ks) {
    try {
      raise(k);
      out += "n";
    } catch (e: TypeError) {
      out += "c";
      continue;
    } catch (e: RangeError) {
      out += "b";
      break;
    } catch (e) {
      return out + "r";
    }
  }
  return out;
}
function closures(): string {
  const fs: (() => string)[] = [];
  for (let i = 0; i < 2; i++) {
    try {
      raise(2 + i);
    } catch (e: TypeError) {
      fs.push(() => "T" + e.message);
    } catch (e: RangeError) {
      fs.push(() => "R" + e.message);
      e = new RangeError("changed");
    }
  }
  return fs[0]() + "," + fs[1]();
}
let top = "";
try {
  raise(3);
} catch (e: TypeError) {
  top = "type";
} catch (e: RangeError) {
  top = "range " + e.message;
}
function main(): number {
  check(dispatch(0) === "notfound 404;", 1);
  check(dispatch(1) === "http 500;", 2);
  check(dispatch(2) === "type t;", 3);
  check(dispatch(3) === "other r;", 4);
  check(dispatch(4) === "none;", 5);
  check(rethrowing(1) === "hf|from 500", 6);
  check(rethrowing(2) === "tf", 7);
  check(rethrowing(3) === "f|r", 8);
  check(jumps([4, 2, 4, 3, 4]) === "ncnb", 9);
  check(jumps([4, 1]) === "nr", 10);
  check(closures() === "Tt,Rchanged", 11);
  check(top === "range r", 12);
  return failed;
}
