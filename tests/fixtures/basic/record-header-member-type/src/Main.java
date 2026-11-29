import java.util.List;

public class Main {
    static class Kind {
    }

    record A(Kind kind, Inner inner, List<Inner> all, Inner... more) {
        enum Kind { X, Y }

        record Inner(int v) {
        }
    }

    record G<T>(T value, Box<T> box) {
        record Box<U>(U u) {
        }
    }

    public static void main(String[] args) {
        A a = new A(A.Kind.Y, new A.Inner(1), List.of(new A.Inner(2)), new A.Inner(3));
        System.out.println(a.inner() + " " + a.all() + " " + a.kind().ordinal() + " " + a.more().length);
        G<String> g = new G<>("s", new G.Box<>("b"));
        System.out.println(g.box().u() + g.value());
    }
}
