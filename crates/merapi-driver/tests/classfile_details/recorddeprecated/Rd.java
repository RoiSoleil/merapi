package recorddeprecated;

record Rd(@Deprecated int a, @Deprecated(forRemoval = true) String b, int c) {
    int d() { return a; }
}
class Use {
    int m(Rd r) { return r.a() + r.b().length() + r.c() + new Rd(1, "", 2).a(); }
}
