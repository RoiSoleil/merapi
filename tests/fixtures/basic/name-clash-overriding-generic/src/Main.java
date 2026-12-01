import java.util.List;

public class Main {
    static class A<T> {
        String m(T t) {
            return "A";
        }
    }

    static class B<E> extends A<E> {
        @Override
        String m(E e) {
            return "B";
        }
    }

    static class C extends B<String> {
        @Override
        String m(String s) {
            return "C";
        }
    }

    static class D extends C {}

    static class E2<X> extends D {
        String m(Integer i) {
            return "E";
        }

        String n(List<X> xs) {
            return "n";
        }
    }

    interface Sink<T> {
        String accept(T t);
    }

    static class StringSink implements Sink<String> {
        public String accept(String s) {
            return "sink " + s;
        }
    }

    static class Raw extends A {
        @Override
        String m(Object o) {
            return "raw";
        }
    }

    public static void main(String[] args) {
        A<String> a = new D();
        System.out.println(a.m("x"));
        System.out.println(new E2<Long>().m(1));
        System.out.println(new StringSink().accept("y"));
        System.out.println(new Raw().m(2));
    }
}
