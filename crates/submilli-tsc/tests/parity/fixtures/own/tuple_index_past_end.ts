// DIA-007 own fixture (P-0469): an element access past a tuple's end.
const pair: [number, string] = [1, "a"];
const third = pair[2];
