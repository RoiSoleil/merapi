class O<A> {
    class I<B> {
        class D { }
    }

    class J<B> extends I<B> { }
}

class OS<K> {
    class P<E> {
        class Q<T> { }
    }

    class PS<E> extends P<E> { }
}

public class Main {
    static Object up(O<String>.J<?>.D v) {
        return (O<String>.I<?>.D) v;
    }

    static Object down(O<String>.I<?>.D v) {
        return (O<String>.J<?>.D) v;
    }

    static boolean same(O<String>.I<?>.D v, O<String>.J<?>.D w) {
        return v == w;
    }

    static <T> boolean test(OS<? super T>.P<T>.Q<T> v) {
        return v instanceof OS<? super T>.PS<T>.Q<T>;
    }

    public static void main(String[] args) {
        O<String> o = new O<>();
        O<String>.J<Integer> j = o.new J<Integer>();
        O<String>.J<?>.D d = j.new D();
        System.out.println(up(d) == down(d));
        System.out.println(same(d, d));
        System.out.println(Main.<String>test(null));
    }
}
