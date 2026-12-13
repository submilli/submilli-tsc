// An optional method called as if it were always there.
interface Hooks { onExit?(): void }
declare const hooks: Hooks;
hooks.onExit();
