import java.util.List;

class L {
    interface F { void f(String s); }
    interface S { void f(List<Missing> l); }
    void g(S s) { }
    void n() {
        F a = (List<Missing> l) -> {};
        g((List<String> l) -> {});
    }
}
