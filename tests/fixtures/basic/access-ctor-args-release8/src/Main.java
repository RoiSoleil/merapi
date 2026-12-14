public class Main {
    private int secret = 1;
    private static int shared = 2;
    private Main() {}
    private Main(int x) { secret = x; }
    private Main self() { return this; }
    private int next() { return secret + 1; }

    class Inner {
        int v;
        private Inner(int z) { v = z; }
        Inner() {}
        Object plain(Main o) { return new Plain(new Object() { int q = shared; }, o.next()); }
        Object hidden(Main o) { return new Main(new Object() { int q = shared; }, o.next()); }
    }

    static class Plain {
        Plain(Object a, int b) {}
    }

    private Main(Object a, int b) { secret = b; }

    private int lazyValue = 9;
    private Main(long x) { secret = (int) x; }
    private Main(java.util.function.Supplier<Object> s) { secret = (Integer) s.get(); }
    private static Object use(Object o) { return o; }

    static class Wrap {
        Object wrap() { return Main.use(new Main(8L)); }
        Object lazy(Main o) { return new Main(() -> o.lazyValue); }
    }

    static class Sub extends Main {
        Sub(Main o) { super(o.secret); }
    }

    class Sub2 extends Inner {
        Sub2(Main o) { o.self().super(o.next()); }
    }

    static class Maker {
        Main make(Main o) { return new Main(o.secret + shared); }
        Inner inner(Main o) { return o.self().new Inner(o.next()); }
        Object anon(Main o) { return new Main(o.next()) { int q = shared; }; }
    }

    public static void main(String[] args) {
        Main o = new Main(4);
        Maker m = new Maker();
        System.out.println(((Main) new Sub(o)).secret + " " + o.new Sub2(o).v + " " + m.make(o).secret
                + " " + m.inner(o).v + " " + ((Main) m.anon(o)).secret);
        Inner i = o.new Inner();
        System.out.println((i.plain(o) != null) + " " + ((Main) i.hidden(o)).secret);
        System.out.println(((Main) new Wrap().wrap()).secret + " " + ((Main) new Wrap().lazy(o)).secret);
    }
}
