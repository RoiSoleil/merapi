class X {
    interface I<T> {}
    static class C implements I {}
    static class F<T> {}
    static class G<T> extends F<T> {}

    void pick(I<?> value) {}
    String pick(C value) { return ""; }
    <U> void accept(I<?>[] values) {}
    String accept(C[] values) { return ""; }
    String select(G value) { return ""; }
    <T extends F<X>> void select(T value) {}

    String test(G<X> value) {
        return pick(new C()) + accept(new C[0]) + select(value);
    }
}
