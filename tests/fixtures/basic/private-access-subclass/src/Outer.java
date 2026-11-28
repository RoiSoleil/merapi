public abstract class Outer {
    private static boolean eq(Object a, Object b) { return a == b; }
    private static String hi() { return "hi"; }
    abstract boolean test(String a, String b);
    private static final class Sub extends Outer {
        @Override boolean test(String a, String b) { return eq(a, b); }
    }
    static final class NotSub {
        String m() { return hi(); }
    }
    enum State {
        A { @Override String run() { return ws(); } };
        abstract String run();
        private static String ws() { return "enum ok"; }
    }
    static Outer anon() {
        return new Outer() { @Override boolean test(String a, String b) { return eq(a, b); } };
    }
    public static void main(String[] args) {
        System.out.println(new NotSub().m());
        try { System.out.println(State.A.run()); } catch (IllegalAccessError e) { System.out.println("enum constant body: " + e.getClass().getSimpleName()); }
        try { System.out.println(anon().test("a", "a")); } catch (IllegalAccessError e) { System.out.println("anonymous subclass: " + e.getClass().getSimpleName()); }
        try { System.out.println(new Sub().test("a", "a")); } catch (IllegalAccessError e) { System.out.println("nested subclass: " + e.getClass().getSimpleName()); }
    }
}
