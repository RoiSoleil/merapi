package enumdep;
enum V {
    /** @deprecated old */
    A(1),
    @Deprecated
    B(2),
    @SuppressWarnings("x")
    C(3) { },
    /** doc */ @Deprecated D(4);
    V(int x) {}
}
