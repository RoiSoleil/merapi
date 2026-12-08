import java.util.List;
import java.util.function.Function;

class L {
    static class B<T extends Number> { }
    interface F { String m(List l); }
    interface G { void m(B<String> b); }
    void use() {
        F f1 = l -> "a";
        F f2 = (List l) -> "a";
        F f3 = (var l) -> "a";
        Function<List[], String> f4 = (List[] ls) -> "a";
        G g = (B<String> b) -> { };
    }
}
