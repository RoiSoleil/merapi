class A {
    sealed interface P permits P { }
    sealed interface Q permits R { }
    sealed interface R extends Q permits R { }
    sealed interface S permits T { }
    sealed interface T extends S permits S { }
    static final class X implements P { }
    int p(P p) { return switch (p) { case X x -> 1; }; }
    int q(Q q) { return switch (q) { case R r -> 1; }; }
    int s(S s) { return switch (s) { case T t -> 1; }; }
    boolean b(P p, S s) { return p instanceof Runnable || s instanceof Runnable; }
    Runnable r(R r, T t) { return r == t ? (Runnable) r : (Runnable) t; }
}
