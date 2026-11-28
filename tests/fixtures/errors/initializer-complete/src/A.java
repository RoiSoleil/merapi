public class A {
    static {
        throw new RuntimeException();
    }
    {
        while (true) {
        }
    }
    static int field = 3;
    static {
        int ok = 1;
    }
    int inst;
}

class B {
    {
        if (true) throw new RuntimeException();
    }
    int f;
}
