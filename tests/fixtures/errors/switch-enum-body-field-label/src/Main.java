public enum Main {
    A, B {
        static final Main A = Main.B;
        int read(Object o) { return switch (o) { case A -> 1; default -> 3; }; }
    };
    int read(Object o) { return 0; }
}
