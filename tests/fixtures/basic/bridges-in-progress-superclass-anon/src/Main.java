class Base { Object get() { return ""; } }
class Main {
    static B first() { return new B() { String get() { return "first"; } }; }
    static class X {
        static B second() { return new B() {}; }
    }
    static class B extends Base {
        String get() { return "B"; }
        static class Push extends X {}
    }
    public static void main(String[] args) throws Exception {
        System.out.println(X.second().getClass().getDeclaredMethod("get").isBridge());
    }
}
