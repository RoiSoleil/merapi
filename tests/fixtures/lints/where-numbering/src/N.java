import java.util.List;

class Outer<T> {
    class Inner<T> {
        void put(T t) {
        }
    }

    Inner raw;

    <T> T id(T t) {
        return (T) t;
    }
}

class Box<T extends Number> {
    class In<T extends CharSequence> {
    }
}

class Use {
    Outer.Inner r;

    void m(Outer<String>.Inner<Integer> i, Outer.Inner j) {
        j.put("x");
    }

    Box<Integer>.In<StringBuilder> ok;
}

class Pair<A, B> {
    <A> List<A> swap(A a, B b) {
        return (List<A>) null;
    }

    void call(Pair p) {
        p.swap("a", "b");
    }
}

class Old {
    @Deprecated
    <T> void m(T t) {
    }

    @Deprecated
    <T> Old(T t) {
    }

    Old() {
    }
}

class UsesOld {
    void u() {
        new Old().m(1);
        new Old(2);
    }
}
