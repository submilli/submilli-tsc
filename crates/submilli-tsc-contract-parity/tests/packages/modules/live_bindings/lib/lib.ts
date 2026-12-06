import { counter, bump } from "./state";

export { counter, bump };

export function bumpTwice(): number {
  bump();
  bump();
  return counter;
}
