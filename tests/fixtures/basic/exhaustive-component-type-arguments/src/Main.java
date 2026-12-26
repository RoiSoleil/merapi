public class Main {
    sealed interface A<T> {
    }

    enum E implements A<Object> {
        X
    }

    record I(int i) implements A<Integer> {
    }

    record F<T>(T t) implements A<T> {
    }

    record Box(A<String> a) {
    }

    record Pair<T>(A<T> a, A<T> b) {
    }

    static String box(Box box) {
        return switch (box) {
            case Box(F<String> f) -> f.t();
        };
    }

    static String pair(Pair<String> pair) {
        return switch (pair) {
            case Pair<String>(F<String> f, F<String>(var t)) -> f.t() + t;
        };
    }

    static void statement(Pair<String> pair) {
        switch (pair) {
            case Pair(F<String>(var a), F<String> b) -> System.out.println(a + b);
        }
    }

    public static void main(String[] args) {
        System.out.println(box(new Box(new F<>("a"))));
        System.out.println(pair(new Pair<>(new F<>("b"), new F<>("c"))));
        statement(new Pair<>(new F<>("d"), new F<>("e")));
    }
}
