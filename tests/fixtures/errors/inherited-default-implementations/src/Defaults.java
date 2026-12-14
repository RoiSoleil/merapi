interface Defaults {
    interface I0 { default String m(String s) { return ""; } }
    interface I1 extends I0 { }
    interface I2 extends I1 { int m(String s); }
    abstract class A implements I2, I0 { }

    interface J0 { default <T> Object m(T t) { return null; } }
    interface J1 extends J0 { }
    class B implements J1 { public static <T> Object m(T t) { return null; } }

    interface K0 { default Object k(String s) { return null; } }
    interface K1 extends K0 { }
    class C implements K1 { public int k(String s) { return 0; } }
}
