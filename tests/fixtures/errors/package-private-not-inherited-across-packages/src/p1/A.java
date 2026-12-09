package p1;

import p2.B;
import p2.Broken;

public class A {
    int f;

    void g() {
    }

    static void use(B b, Broken x) {
        int i = b.f;
        b.g();
        int j = x.f;
        x.g();
    }
}

interface Local {
}

class Impl extends A implements Local {
    static void use(Impl impl) {
        int k = impl.f;
        impl.g();
    }
}
