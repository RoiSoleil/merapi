class Main<T> {
    class Inner { }
    static Inner a;
    static Inner m(Inner p) throws RuntimeException { return null; }
    static Main<String>.Inner b;
    static Main.Inner c;
    static Inner[] d;
    static java.util.List<Inner> e;
    static java.util.function.Supplier<Inner> f() { return null; }
    interface I { Inner g(); Inner H = null; }
    enum E { X; Inner j; }
    record R(Inner k) { }
    static final Inner l = null, n = null;
    static @Deprecated Inner o;
}
