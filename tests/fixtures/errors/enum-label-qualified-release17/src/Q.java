class Q {
    enum E1 { A; }
    enum E2 { A; }
    static final E1 F = null;
    int m(E1 e) {
        switch (e) {
            case E1.A: return 1;
            case E2.A: return 2;
            case E1: return 3;
            case F: return 4;
        }
        return 0;
    }
}
