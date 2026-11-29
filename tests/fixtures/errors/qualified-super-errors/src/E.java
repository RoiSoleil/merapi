import java.util.function.Supplier;

public class E {
    interface I {
        default String m() {
            return "i";
        }

        default String own() {
            return I.super.m();
        }

        default Supplier<String> anon() {
            return new Object() {
                Supplier<String> get() {
                    return I.super::m;
                }
            }.get();
        }
    }

    interface J extends I {
    }

    static class C implements I, J {
        Supplier<String> ref() {
            return I.super::m;
        }

        String call() {
            return I.super.m();
        }

        Supplier<String> unrelated() {
            return Runnable.super::toString;
        }
    }

    static class D implements I {
        static Supplier<String> fromStatic() {
            return I.super::m;
        }

        Supplier<String> ok() {
            return I.super::m;
        }
    }
}
