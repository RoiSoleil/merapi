public class A {
    final int a;
    final int b = 1;
    static final int S;
    static final int T = 2;

    static {
        S = 1;
        A.T = 3;
    }

    A() {
        a = 1;
        b = 2;
        this.b = 3;
        S = 4;
        new A(1).a = 5;
    }

    A(int x) {
        this.a = x;
    }

    void m(A other) {
        a = 1;
        this.a = 2;
        other.a = 3;
        S = 5;
        A.S = 6;
        T++;
        final int loc = 1;
        loc = 2;
        final int[] arr = {1};
        arr[0] = 2;
        String s = "x";
        s.length();
    }

    static void sm() {
        S = 7;
    }
}
