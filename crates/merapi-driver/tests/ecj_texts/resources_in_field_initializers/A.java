class P implements AutoCloseable {
    public void close() { }

    String g() { return ""; }

    P t() { return this; }

    static P o() { return null; }
}

class A {
    @SuppressWarnings("resource") private final String quiet = new P().g();
    @SuppressWarnings("resource") String unneeded = "x";
    String leaking = new P().g();
    P kept = new P();
    Object unknown = P.o().g();
    int fluent = new P().t().hashCode();

    String s() { return quiet; }
}

enum B {
    X(new P()), Y(new P().g());

    B(Object o) { }
}
