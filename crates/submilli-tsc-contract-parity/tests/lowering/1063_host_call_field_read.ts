// result: c|c
// A field read off a host function's result whose declaration types it by a
// bare reference to an alias of a union (row `alias-reference-field`,
// SUB-2634, I-582: the module the back end emitted did not load until
// `e319ffe7`, INT-150's re-pin). No person answers `ask` here, so it throws
// and the `catch` gives the value.
import { ask } from "submilli:human";
function answer(): string {
  try {
    return ask({ text: "q?", answer: "text" }).answer;
  } catch (e) {
    return "c";
  }
}
function answeredBy(): string {
  try {
    const by = ask({ text: "q?", answer: "text" }).answeredBy;
    return by;
  } catch (e) {
    return "c";
  }
}
function main(): string {
  return answer() + "|" + answeredBy();
}
