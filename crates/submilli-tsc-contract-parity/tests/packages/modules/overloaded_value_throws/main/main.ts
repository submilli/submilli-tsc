// throws: RangeError: value is 2
import { check } from "@t/ov";

function main(): string {
  const run = check;
  let caught = "";
  try {
    run(1, "one");
  } catch (error) {
    caught = error instanceof RangeError ? error.message : "";
  }
  if (caught !== "one is 1" || run("a") !== "a") {
    return "no";
  }
  return [2].map((value) => run(value)).join();
}
