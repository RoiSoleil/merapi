class T {
    T(pc.K a) {}
    T(String a) {}
    T() {
        this(null);
    }
    T(int i) {
        this("x");
    }
}
