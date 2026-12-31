class A {
    enum E { A, B }
    final int test;
    A(E e) {
        switch (e) { case A: test = 1; break; case B: test = 2; break; }
    }
    boolean foo(E e) {
        boolean b;
        switch (e) { case A: b = true; break; case B: b = false; break; }
        return b;
    }
    int bar(E e) {
        switch (e) { case A: return 1; case B: return 2; }
    }
}
