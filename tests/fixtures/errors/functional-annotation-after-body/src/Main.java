class Main { }
@FunctionalInterface interface Fa { void a(); void b(); void c() { } }
@FunctionalInterface interface Fb { default int d() { return nope; } default String toString() { return ""; } }
