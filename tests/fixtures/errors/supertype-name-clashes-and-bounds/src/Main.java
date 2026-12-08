import java.util.List;
import java.util.Set;

public class Main {
    interface A {
        void f(List<String> ls);
    }

    interface B {
        void f(List<Integer> ls);
    }

    interface C extends A, B {}

    interface D<X> {
        void f(List<X> ls);
    }

    interface Same extends A, D<String> {}

    interface Other extends A, D<Number> {}

    interface W {
        void m(Set<?> s);
    }

    interface V {
        void m(Set<Integer> s);
    }

    abstract static class Both implements W, V {}

    interface I1 {
        Number n();
    }

    interface I2 {
        String n();
    }

    <T extends I1 & I2> T bounded() {
        return null;
    }

    static class Holder<U extends I1 & I2> {}

    interface I3 {
        Integer n();
    }

    <T extends I1 & I3> T covariant() {
        return null;
    }
}
