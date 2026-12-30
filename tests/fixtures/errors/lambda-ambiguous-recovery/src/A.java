class AmbiguousRecoveryBody {
    interface A {
        void m(String s);
    }

    interface B {
        void m(Integer s);
    }

    void g(A a) {
    }

    void g(B b) {
    }

    void test() {
        g(x -> { Integer i = x; });
        g(x -> { Character c = ""; });
    }
}

class AmbiguousRecoveryResult {
    static class C {
        int getInt() {
            return 0;
        }

        Integer getInteger() {
            return 0;
        }
    }

    interface IntResult {
    }

    interface ReferenceResult<X> {
    }

    interface PrimitiveFunction {
        int f(C c);
    }

    interface ReferenceFunction<X> {
        X f(C c);
    }

    interface Tester {
        IntResult apply(PrimitiveFunction p);

        <Z> ReferenceResult<Z> apply(ReferenceFunction<Z> p);
    }

    void test(Tester t) {
        ReferenceResult<Integer> rr = t.apply(c -> c.getInteger());
    }
}
