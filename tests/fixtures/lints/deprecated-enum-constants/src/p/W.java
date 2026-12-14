package p;

class W {
    Object f() { return V.A; }
    Object g() { return V.B; }
    Object h() { return V.E; }
    int k(V v) {
        switch (v) {
            case B: return 1;
            default: return 0;
        }
    }
}
