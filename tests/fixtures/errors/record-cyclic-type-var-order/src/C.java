class C {
    record R<M extends M>(int x) {
        <N extends N> R(int x) { this.x = x; }

        <O extends O> R(long y) { this(1); }

        <P extends P> void r() {}
    }

    record S<A extends A>(int x) {
        <B extends B> void r() {}
    }
}
