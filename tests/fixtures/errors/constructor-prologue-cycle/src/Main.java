class Main {
    static void check(int value) {
    }

    Main(int value) {
        check(value);
        this("");
    }

    Main(String text) {
        check(1);
        check(2);
        this(1);
    }

    Main() {
        check(3);
        this(1);
    }

    Main(long value) {
        check(4);
        this(value);
    }
}
