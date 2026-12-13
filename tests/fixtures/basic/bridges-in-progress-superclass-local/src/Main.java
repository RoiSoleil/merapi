class Base {
    Object get() { return ""; }
}
class Main {
    static B first() { return new B() {}; }
    static class X {
        static B second() { class Local extends B {} return new Local(); }
    }
    static class B extends Base {
        String get() { return "B"; }
        static X third() { return new X() {}; }
    }
    public static void main(String[] args) {
        Base b = X.second();
        System.out.println(b.get());
        for (java.lang.reflect.Method m : b.getClass().getDeclaredMethods()) System.out.println(m + " " + m.isBridge());
    }
}
