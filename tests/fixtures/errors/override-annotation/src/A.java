public class A {
    static void s() {
    }

    int r() {
        return 0;
    }

    Object o() {
        return null;
    }
}

class B extends A {
    @Override
    void s() {
    }

    @Override
    long r() {
        return 0;
    }

    @Override
    String o() {
        return null;
    }
}
