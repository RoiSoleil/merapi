package p;

public class Base {
    protected int field;
    protected static int sfield;
    int pkgField;
    private int privField;

    protected Base() {
    }

    public Base(int x) {
    }

    protected void method() {
    }

    protected static void smethod() {
    }

    void pkgMethod() {
    }

    private void privMethod() {
    }
}

class Hidden {
    public static int X = 1;
}
