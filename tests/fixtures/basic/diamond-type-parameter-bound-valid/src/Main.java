class Sub {
    static class Inner<X> {}
}

class Outer<X> {
    class Inner<Y> {}
}

class QM<T extends Sub.Inner<T>> {
    T value(T t) {
        return t;
    }
}

class Host {
    <T> T pick(T t) {
        return t;
    }

    String test() {
        Sub.Inner<String> inner = new Sub.Inner<>();
        return this.<Sub.Inner<String>>pick(inner) == inner ? "ok" : "bad";
    }
}

public class Main {
    public static void main(String[] args) {
        Outer<String>.Inner<Integer> field = null;
        System.out.println(new Host().test());
        System.out.println(field == null ? "ok" : "bad");
    }

    static <T extends Outer<String>.Inner<T>> T bound(T t) {
        return t;
    }
}
