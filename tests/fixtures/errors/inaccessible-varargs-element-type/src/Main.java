import java.util.List;

class Bar {
    private class Foo {}

    <Z> List<Z> m(Object... o) {
        return null;
    }

    <Z> List<Z> m(Foo... o) {
        return null;
    }

    Foo getFoo() {
        return null;
    }
}

public class Main {
    interface I {
        <T> void m(T... t);
    }

    void m(I i) {
        i.m(other.Other.getPrivate());
    }

    public static void meth() {
        Bar b = new Bar();
        b.m(b.getFoo());
    }
}
