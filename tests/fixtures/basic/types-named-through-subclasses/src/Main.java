import java.util.List;

public class Main {
    static class B<P> {
        P p;

        P get() {
            return p;
        }
    }

    static class O<A> {
        class I<X> {
            class D<C> {
                C c;
                X x;
                A a;
            }

            class N extends B<X> {
            }
        }

        class S extends I<String> {
        }
    }

    static class E extends O<Integer> {
        class M extends I<Long> {
        }
    }

    static class Plain {
        class G<X> {
            class H<Y> {
                X x;
                Y y;
            }

            class N extends B<List<X>> {
            }
        }

        class S extends G<String> {
        }

        static class B2<X> {
            class M2 {
                X f;
            }
        }

        static class S2 extends B2<List<String>> {
        }
    }

    static class Q<Z> extends Plain.S2 {
    }

    static class W extends Q {
    }

    static class K<Z> {
        class T extends Plain.S2 {
        }
    }

    static void raw(Q.M2 p, W.M2 w, K.T.M2 k, Q<String>.M2 q) {
        p.f = 1;
        w.f = 2;
        k.f = "k";
        Plain.B2<Integer>.M2 b = p;
        Plain.B2<Integer>.M2 c = w;
        Plain.B2<Integer>.M2 d = k;
        System.out.println(of(p.f) + " " + of(w.f) + " " + of(k.f) + " " + of(q.f));
    }

    static String of(String s) {
        return "String";
    }

    static String of(Integer s) {
        return "Integer";
    }

    static String of(Long s) {
        return "Long";
    }

    static String of(List<String> s) {
        return "List";
    }

    static String of(Object s) {
        return "Object";
    }

    static <T> void print(E.M.D<T> d, E.S.N n, Plain.S.H<Integer> h, Plain.S.N l, O<Long>.S.N m) {
        System.out.println(of(d.c) + " " + of(d.x) + " " + of(d.a));
        System.out.println(of(n.p) + " " + of(n.get()));
        System.out.println(of(h.x) + " " + of(h.y));
        System.out.println(of(l.p) + " " + of(m.get()));
    }

    public static void main(String[] args) {
        E e = new E();
        E.M.D<Object> d = e.new M().new D<Object>();
        E.S.N n = e.new S().new N();
        Plain.S s = new Plain().new S();
        Plain.S.H<Integer> h = s.new H<Integer>();
        print(d, n, h, s.new N(), new O<Long>().new S().new N());
        raw(new Q().new M2(), new W().new M2(), new K().new T().new M2(), new Q<String>().new M2());
        E.M.D<Object>[] array = null;
        System.out.println(array == null);
    }
}
