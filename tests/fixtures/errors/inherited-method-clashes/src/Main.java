import java.util.List;

public class Main {
    interface IA {
        default int m() {
            return 1;
        }
    }

    interface IB {
        default int m() {
            return 2;
        }
    }

    interface IC {
        int m();
    }

    static class Both implements IA, IB {}

    abstract static class Mixed implements IC, IA {}

    interface Narrower extends IA {
        default int m() {
            return 3;
        }
    }

    static class Resolved implements IA, Narrower {}

    static class Overriding implements IA, IB {
        public int m() {
            return 4;
        }
    }

    interface R1 {
        int f();
    }

    interface R2 {
        void f();
    }

    interface Returns extends R1, R2 {}

    interface G1 {
        Object g(List<String> l);
    }

    interface G2 {
        String g(List<String> l);
    }

    interface Covariant extends G1, G2 {}

    abstract static class Base {
        abstract long h();
    }

    abstract static class FromClass extends Base implements R3 {}

    interface R3 {
        int h();
    }
}
