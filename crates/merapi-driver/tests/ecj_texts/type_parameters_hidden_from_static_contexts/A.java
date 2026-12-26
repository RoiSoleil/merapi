class A<T> {
    static class S {
        <T> void m(T t) {
        }

        class In<T> {
        }
    }

    interface I {
        <T> void m(T t);
    }

    record R<T>(T t) {
    }

    enum E {
        X;

        <T> void m(T t) {
        }
    }

    class N {
        <T> void m(T t) {
        }
    }

    static <T> void s(T t) {
    }

    <T> void i(T t) {
    }

    <U> void local() {
        class L {
            <U> void q() {
            }

            <T> void r() {
            }
        }
        new L();
    }
}
