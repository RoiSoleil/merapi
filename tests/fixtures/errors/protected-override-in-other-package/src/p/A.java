package p;

public abstract class A {
    protected Object w(String a) {
        return null;
    }

    protected Object own() {
        return null;
    }

    protected <T> Object generic(T a) {
        return null;
    }

    protected Object many(String... a) {
        return null;
    }

    void shown(q.C c) {
        c.generic("");
        c.many("", "");
    }

    void calls(q.C c, q.D d) {
        c.w("");
        Runnable r = () -> c.w("");
        d.w("");
        c.own();
    }

    <T extends q.C> void variable(T t) {
        t.w("");
    }

    class Inner {
        Object call(q.C c) {
            return c.w("");
        }
    }
}
