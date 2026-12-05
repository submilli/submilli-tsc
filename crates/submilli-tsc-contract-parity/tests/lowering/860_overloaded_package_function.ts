// result: unanswerable|unanswerable
// A call of an overloaded function of a package (`human.ask`'s
// `ask(questions: Question[])`, SUB-2494, at `465e9495`, INT-091's re-pin):
// the global scope declares each overload, and the call is bound and typed
// by the one TypeScript resolved (`Answers`, whose `answers` it reads). The
// harness's host reaches no person, so each throws `NoAnswerError` of the
// reason `"unanswerable"`.
import { ask } from "submilli:human";
function main(): string {
  let many = "none";
  try {
    const answers = ask([{ text: "q?", answer: "text" }, { text: "r?", answer: "text" }]);
    many = String(answers.answers.length);
  } catch (e) {
    many = e instanceof NoAnswerError ? e.reason : "other";
  }
  let one = "none";
  try {
    const answer = ask({ text: "q?", answer: "text" });
    one = answer.answer;
  } catch (e) {
    one = e instanceof NoAnswerError ? e.reason : "other";
  }
  return many + "|" + one;
}
