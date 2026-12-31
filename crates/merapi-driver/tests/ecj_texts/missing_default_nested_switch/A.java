class A {
    enum E { A, B }
    final int test;
    A(E e) {
        int y = switch (e) {
            default -> { switch (e) { case A: break; case B: break; } yield 1; }
        };
        if (e == E.A) test = y;
    }
    int bar(E e) {
        int y = switch (e) {
            default -> { switch (e) { case A: break; case B: break; } yield 1; }
        };
        int z;
        if (e == E.A) z = y;
        return z;
    }
}
