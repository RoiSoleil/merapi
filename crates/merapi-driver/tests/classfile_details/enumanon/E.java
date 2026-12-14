package enumanon;
enum E {
    A, B { }, C(5, "x") { }, D(6, "y");
    E() {}
    E(final int v, String... rest) {}
}
