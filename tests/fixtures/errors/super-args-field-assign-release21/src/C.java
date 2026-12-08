class B {
    B(int i) {}
}

class C extends B {
    int x;

    C() {
        super(x = 1);
    }

    C(long l) {
        this((int) l, (this.x = 2) > 0);
    }

    C(int i, boolean b) {
        super(i);
    }
}
