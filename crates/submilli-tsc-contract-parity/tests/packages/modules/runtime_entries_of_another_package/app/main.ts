// result: a=1;b=2 true run x true
import { drained, finalizer, start } from "@t/base";
import { finalizer as again, run } from "@t/mid";

function main(): string {
  finalizer("a", 1);
  again("b", 2);
  return `${drained()} ${finalizer === again} ${run("x")} ${run === start}`;
}
