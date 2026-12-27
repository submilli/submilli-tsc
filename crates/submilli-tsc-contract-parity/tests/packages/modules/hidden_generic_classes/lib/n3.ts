import { Item } from "./item";
export class K<T> {
  value: T;
  next: Item<K<T>> | null = null;
  constructor(v: T) {
    this.value = v;
  }
}
