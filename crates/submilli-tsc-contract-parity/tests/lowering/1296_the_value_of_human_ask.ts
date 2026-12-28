// result: 0
// `ask` of `submilli:human`, a package's function of two signatures, read as
// a value and passed on (CD-035); no question is asked.
import { ask, type Answer, type Question } from "submilli:human";
import * as human from "submilli:human";

let failed = 0;

function check(id: number, holds: boolean): void {
  if (!holds) {
    failed += 1;
    console.log(id);
  }
}

interface Session {
  ask: typeof ask;
}

function later(asks: typeof ask): () => Answer {
  return () => asks({ text: "name?", answer: "text" });
}

function main(): string {
  const run = ask;
  const session: Session = { ask };
  check(1, run === ask && session.ask === human.ask);
  check(2, typeof later(ask) === "function");
  const plain: (question: Question) => Answer = ask;
  check(3, plain === ask);
  return String(failed);
}
