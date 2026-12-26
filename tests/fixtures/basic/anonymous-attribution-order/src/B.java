import java.util.function.Supplier;

class B extends C {
    static boolean b;

    B() {
        super(id(new Object() { }), new G<Object>(b ? new X() { } : null) { });
    }

    B(int i) {
        super(new G<>(new X() { }) { }, new C(() -> new Object() { }, new X() { }) { });
    }

    static <T> T id(T t) {
        return t;
    }

    static Object pair(Supplier<?> s, Object o) {
        return o;
    }

    Object call() {
        return pair(() -> new Object() { }, new X() { });
    }

    Object receiver() {
        return new C(new X() { }, null) { }.same(id(new Object() { })).equals(new X() { });
    }

    Object inner() {
        return new Outer(new X() { }).new Inner(id(new Object() { }), new X() { }) { };
    }

    Object block() {
        return new C(() -> {
            class L {
            }
            return new L() { };
        }, (new X() { })) { };
    }

    enum E {
        P(() -> new Object() { }) { },
        Q(() -> new X() { }),
        R(new X() { }, id(new Object() { })) { };

        E(Supplier<Object> s) {
        }

        E(Object a, Object b) {
        }
    }
}

class X {
}

class G<T> {
    G(T t) {
    }
}

class C {
    C(Object a, Object b) {
    }

    C(Supplier<?> a, Object b) {
    }

    Object same(Object o) {
        return o;
    }
}

class Outer {
    Outer(Object o) {
    }

    class Inner {
        Inner(Object a, Object b) {
        }
    }
}
