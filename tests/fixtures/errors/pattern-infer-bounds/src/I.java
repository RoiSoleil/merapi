import java.util.List;

class I {
    interface A<T> {}
    record R<T extends Number>() implements A<T> {}
    record S<T extends CharSequence>(T t) implements A<T> {}
    void m(A<String> a, A<Integer> b, A<? extends String> c) {
        if (a instanceof R()) {}
        if (b instanceof R()) {}
        if (a instanceof S(var t)) { t.length(); }
        if (b instanceof S(var t)) {}
        if (c instanceof S(var t)) { t.length(); }
        switch (a) {
            case R() -> {}
            default -> {}
        }
    }
}
