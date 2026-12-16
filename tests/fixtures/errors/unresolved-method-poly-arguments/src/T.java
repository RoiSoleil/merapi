import java.util.function.*;

class T {
    static int k(int i) {
        return i;
    }

    void t(boolean b) {
        foo(() -> nope);
        foo(T::nope);
        foo(x -> x.length());
        foo((String s) -> s.nope());
        foo(() -> {
            int q = nope;
        });
        foo(T::k);
        foo(String::length);
        foo(Undef::m);
        foo(T::<String>nope2);
        foo(String::new, T::new);
        foo(b ? (Nope) null : null);
        foo(b ? nope : null);
        foo(b ? "a" : 1);
        foo(new Object() {
            int z = nope5;
        });
        foo(this::nope8, () -> nope9);
        foo(() -> nope11, this::nope12);
        foo(nope13, () -> nope14);
        this.foo(T::nope15);
        T.sfoo(() -> nope16);
    }

    <U> void u(Object o) {
        foo(o instanceof String s ? s.trim() : "");
        foo(!(o instanceof Integer i) ? "" : i.toString());
        foo(o instanceof String s ? () -> s : null);
        foo(o instanceof String s ? 1 : 2);
        s.length();
        foo(new Object() {
            int z = nope17;
        }::toString);
        Object x = new Object() {
            void f() {
                nope18();
            }
        };
        foo(Old::m);
        foo(U::<Nope>m);
        foo(T::<java.util.List<String>>nope19);
    }
}
