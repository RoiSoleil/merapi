import java.util.List;
import java.util.function.Function;

class Diags {
    Diags(int x) {
    }

    void one(int x) {
    }

    void over(int x) {
    }

    void over(int x, int y) {
    }

    void many(int x) {
    }

    void many(String s) {
    }

    void fun(Function<String, Integer> f) {
    }

    <T extends Number> void bounded(T t) {
    }

    void vararg(int... xs) {
    }

    void use(List<String> list) {
        one("s");
        one(1L);
        over("a");
        many(1.5);
        new Diags("x");
        fun(s -> s);
        bounded("no");
        vararg("a", "b");
        one();
    }
}
