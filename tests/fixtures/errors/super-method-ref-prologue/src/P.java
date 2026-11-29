import java.util.function.Supplier;

public class P {
    interface I {
        default String m() {
            return "i";
        }
    }

    static class Base {
        Base(Supplier<String> s) {
        }
    }

    static class C extends Base implements I {
        C() {
            Supplier<String> s = super::toString;
            Supplier<String> t = I.super::m;
            Supplier<String> u = C.super::toString;
            super(null);
        }
    }
}
