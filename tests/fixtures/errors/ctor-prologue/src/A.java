abstract class Base {
    int bf;

    Base(int x) {
    }

    abstract void abs();

    int conc() {
        return 1;
    }
}

public class A extends Base {
    int f;
    static int s;

    A() {
        super(f);
    }

    A(int x) {
        this(m());
    }

    A(long y) {
        super(this.f + s);
    }

    A(String z) {
        super(bf);
    }

    A(boolean b) {
        super(super.conc());
    }

    A(char c) {
        super(sm());
    }

    int m() {
        return 1;
    }

    static int sm() {
        return 2;
    }

    void abs() {
        super.abs();
    }
}
