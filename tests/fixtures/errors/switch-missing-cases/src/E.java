class E {
    sealed interface S permits A, B, C {}
    record A() implements S {}
    record B() implements S {}
    record C() implements S {}
    record R(S s) {}
    int e(S s) { return switch (s) { case A a -> 1; }; }
    void f(S s) { switch (s) { case A a -> {} case B b -> {} } }
    void g(R r) { switch (r) { case R(A a) -> {} } }
}
