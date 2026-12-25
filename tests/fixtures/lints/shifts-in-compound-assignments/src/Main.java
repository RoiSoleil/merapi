class Main {
    byte b;

    int shift(int i) {
        return i << 33;
    }

    class Inner {
        void m() {
            b <<= 2L;
            b += 2L;
        }
    }
}
