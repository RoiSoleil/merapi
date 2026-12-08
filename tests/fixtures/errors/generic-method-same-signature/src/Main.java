interface I1 {}

interface I2 {}

public class Main {
    static <T1 extends I1 & I2> Object m(T1 x) {
        return null;
    }

    static <T2 extends I2 & I1> Object m(T2 x) {
        return null;
    }

    <A extends Comparable<A>> void n(A a) {}

    <B extends Comparable<B>> void n(B b) {}
}
