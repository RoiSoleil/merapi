import java.util.function.Supplier;

public class C<T> {
    Object o;

    C(T v) {
        class L implements Supplier<T> {
            T t = v;

            public T get() {
                return t;
            }
        }
        Supplier<T> anon = new Supplier<T>() {
            public T get() {
                return v;
            }
        };
        o = new L().get() + " " + anon.get();
        super();
    }

    static class S<U> {
        final Supplier<U> s;

        S(U u) {
            super();
            s = null;
        }

        S(U u, int k) {
            this(new Supplier<U>() {
                public U get() {
                    return u;
                }
            }.get());
        }
    }

    public static void main(String[] args) {
        System.out.println(new C<>("x").o);
        System.out.println(new S<>("y", 1).s);
    }
}
