package p;

public enum V {
    /** @deprecated old */
    A(1),
    @Deprecated
    B(2),
    /** @deprecated old */
    @SuppressWarnings("dep-ann")
    C(3),
    /** @deprecated x */ @SuppressWarnings("x") D(4) { },
    E(5);
    V(int x) {}
}
