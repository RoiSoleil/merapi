class B {
    B(int i) {}
}

class C extends B {
    int x;
    int y = 3;
    final int z = 4;

    C() {
        super(x = 1);
    }

    C(long l) {
        this((int) l, (this.x = 2) > 0);
    }

    C(int i, boolean b) {
        super(i);
    }

    C(int k) {
        super(switch (k) {
            case 1 -> {
                x = 1;
                yield 1;
            }
            default -> 0;
        });
    }

    C(short s) {
        super(y = s);
    }

    C(byte b) {
        super(z == b ? 1 : 0);
    }
}
