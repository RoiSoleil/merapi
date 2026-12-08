class X {
    sealed interface S permits A, B {}
    record A(S s, int i) implements S {}
    record B() implements S {}
    enum E { P, Q }
    int f(S s, E e, Boolean b, Object o) {
        int r = switch (s) { case A(B x, int i) -> 1; };
        int q = switch (e) { case P -> 1; };
        switch (b) { case null -> {} case Boolean bb when bb -> {} }
        switch (s) { case B x -> {} }
        return r + q;
    }
}
