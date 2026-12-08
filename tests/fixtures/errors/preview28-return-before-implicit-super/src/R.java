record R(int x) {
    R(int x) {
        this.x = x;
        if (x < 0) return;
    }
    R(String s) {
        this(1);
        return;
    }
}
value class V {
    int y;
    V(int y) {
        if (y < 0) return;
        this.y = y;
    }
    V() {
        y = 0;
        super();
        return;
    }
}
class C {
    C(int y) {
        if (y < 0) return;
    }
}
