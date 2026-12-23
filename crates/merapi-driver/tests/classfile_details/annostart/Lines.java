package annostart;

import java.util.function.*;
@Deprecated
public
abstract
class Lines implements Comparable<Lines> {
    static int f;
    @Deprecated
    enum En implements Supplier<Object> {
        X {
            public String get() { return "x"; }
        },
        Y {
            public String get() { return "y"; }
        }
    }
    @Deprecated
    private
    record Rec(
        int a,
        String b) implements Supplier<String> {
        public String get() { return b; }
    }
    @SuppressWarnings("x")
    static
    class As implements java.io.Serializable {
        void m(int i, En e) {
            assert i > 0;
            Supplier<String> s = (Supplier<String> & java.io.Serializable) () -> "a" + i;
            switch (e) {
                case X:
                    f++;
            }
        }
    }
    @FunctionalInterface
    interface Fi extends Function<String, String> {
        String apply(String s);
        @Deprecated
        default
        Object x() { return new Comparable<String>() {
            public int compareTo(String o) { return 0; }
        }; }
    }
    @Deprecated
    interface Fj extends Fi {
        default String apply(String s) { return s; }
    }
}
