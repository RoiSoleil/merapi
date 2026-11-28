import java.io.IOException;

class B extends A {
    Object o = thrower();

    B() throws IOException {
    }

    B(int x) throws Exception {
        super();
    }

    B(String s) {
        this();
    }

    static Object thrower() throws IOException {
        return null;
    }

    static {
        thrower();
    }

    {
        if (thrower() == null) {
            throw new Exception();
        }
    }
}
