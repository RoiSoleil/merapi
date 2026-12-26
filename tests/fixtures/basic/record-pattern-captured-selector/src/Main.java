import java.util.List;

public class Main {
    sealed interface A<T> {
    }

    record F<T>(T t) implements A<T> {
    }

    record Box<T>(A<T> a) implements A<T> {
    }

    static String same(List<? extends Box<String>> list) {
        return switch (list.get(0)) {
            case Box(F<String> f) -> f.t();
            case Box(Box<String> b) -> "box " + b;
        };
    }

    static String sub(List<? extends A<String>> list) {
        return switch (list.get(0)) {
            case Box(F<String>(var t)) -> t.trim();
            case Box(Box<String> b) -> "box " + b;
            case F(var t) -> t.trim();
        };
    }

    static <Z extends Box<String>> boolean instance(List<? extends Z> list) {
        return list.get(0) instanceof Box(F<String> f) && f.t().isEmpty();
    }

    public static void main(String[] args) {
        Box<String> box = new Box<>(new F<>(" a "));
        System.out.println(same(List.of(box)) + sub(List.of(box)) + sub(List.of(new F<>(" b "))));
        System.out.println(instance(List.of(box)));
    }
}
