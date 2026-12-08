public class Main<X> {
    class Inner {}

    void test(Main<?> outer, Main<String> plain) {
        outer.new Inner() {};
        plain.new Inner() {};
        id(outer).new Inner() {};
    }

    static <Z> Z id(Z z) {
        return z;
    }
}
