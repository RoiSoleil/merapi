import java.util.List;

interface S3<X> {
    <T extends X> List<T> m(Class<T> c);
}

class B3<X> implements S3<X> {
    public <T extends X> List m(Class<T> c) {
        return null;
    }
}

interface S4 {
    <T extends Number> List<T> n();
}

class B4<Q> implements S4 {
    public <T extends Number> List n() {
        return null;
    }
}

interface S5 {
    <A extends Comparable<A>> List<A> p(A a);
}

class C5 implements S5 {
    public <A extends Comparable<A>> List p(A a) {
        return null;
    }
}

interface I6 {
    Runnable r();

    List<String> l();
}

class W6 {
    Object o = new I6() {
        public Runnable r() {
            return null;
        }

        public List l() {
            return null;
        }
    };
}
