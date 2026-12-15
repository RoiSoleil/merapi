class S1 {
    static pd.E1 c;

    enum E {
        X(S1.c.m()),
        Y(S1.c.m());

        E(Object o) {}
    }
}
