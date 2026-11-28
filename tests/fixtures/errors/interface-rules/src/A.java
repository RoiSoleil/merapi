interface I {
    int K = 1;

    void run() {
    }

    static void util() {
    }

    default void d() {
    }

    private void p() {
    }
}

class Impl implements I {
    public void run() {
    }

    void test(I i) {
        i.util();
        Impl.util();
        util();
        I.util();
        K = 2;
        I.K = 3;
        i.d();
        i.p();
    }
}

public class A {
    default void bad() {
    }
}
