import java.io.IOException;

public class A {
    public void pub() {
    }

    protected void prot() {
    }

    void pkg() {
    }

    public static void stat() {
    }

    public void inst() {
    }

    public final void fin() {
    }

    public int ret() {
        return 0;
    }

    public Object cov() {
        return null;
    }

    public void thrower() throws IOException {
    }

    public static int sret() {
        return 0;
    }

    private void priv() {
    }
}

class B extends A {
    void pub() {
    }

    void prot() {
    }

    private void pkg() {
    }

    public void stat() {
    }

    public static void inst() {
    }

    public void fin() {
    }

    public long ret() {
        return 0;
    }

    public String cov() {
        return null;
    }

    public void thrower() throws Exception {
    }

    public static long sret() {
        return 0;
    }

    public int priv() {
        return 1;
    }

    @Override
    public void notThere() {
    }

    @Override
    public String toString() {
        return "";
    }

    @Override
    public static void staticOverride() {
    }
}

interface I {
    void run();

    default void dflt() {
    }
}

class C implements I {
    void run() {
    }
}

class D extends A implements I {
    @Override
    public void run() {
    }

    void dflt() {
    }
}

class E {
    E() {
        this(1);
    }

    E(int x) {
        this("s");
    }

    E(String s) {
        this();
    }

    E(long l) {
        this(2);
    }
}
