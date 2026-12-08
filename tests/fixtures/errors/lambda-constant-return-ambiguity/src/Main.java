class Main {
    interface IInt {
        int m();
    }

    interface IChar {
        char m();
    }

    interface IByte {
        byte m();
    }

    void m(IByte b) {}

    void m(IChar b) {}

    void m(IInt b) {}

    void test() {
        m(() -> 1);
        m(() -> 256);
        m(() -> {
            int i = 1;
            return i;
        });
    }
}
