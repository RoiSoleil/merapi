class Main {
    class Inner {}

    Main(Object o) {}

    Main() {
        this(new Inner());
    }

    static class Other {
        Other(Object o) {}
    }

    class Sub extends Other {
        Sub() {
            super(new Inner());
        }
    }
}
