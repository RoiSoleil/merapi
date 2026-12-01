package p;

import java.util.function.Supplier;

public class Leak {
    int x = compute();

    {
        init();
    }

    public Leak() {
        this.foo();
        helper(this);
        Runnable r = () -> bar();
        r.run();
        Object o = new Inner();
        System.out.println(this);
    }

    protected Leak(int a) {
        this();
    }

    public Leak(String s) {
        priv();
    }

    @SuppressWarnings("this-escape")
    public Leak(long l) {
        foo();
    }

    public Leak(char c) {
        Supplier<Object> s = this::bar2;
        s.get();
        throw new RuntimeException(String.valueOf(this));
    }

    private void priv() {
        foo();
    }

    public void foo() {
    }

    public void bar() {
    }

    public Object bar2() {
        return null;
    }

    public int compute() {
        return 1;
    }

    public void init() {
    }

    static void helper(Object o) {
    }

    class Inner {
        Inner() {
            foo();
        }
    }
}
