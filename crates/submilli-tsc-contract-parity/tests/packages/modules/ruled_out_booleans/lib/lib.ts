export type User = { id: string };
const users: Record<string, User> = { a: { id: "a" } };
const spare: User = { id: "spare" };

export function isNew(id: string) {
  return id && !users[id];
}
export function isKnown(id: string) {
  return !!users[id];
}
export function find(id: string): User {
  return !!users[id] && spare;
}
export class Seen {
  has = (id: string) => id && !users[id];
  isNew(id: string) {
    return id && !users[id];
  }
}
export const missing: false = !users["z"];
const isLate = (id: string) => id && !users[id];
export { isLate };
