import java.io.FileNotFoundException;
import java.io.IOException;

public class A {
    static Object init = make();
    Object inst = make();

    static Object make() throws IOException {
        return null;
    }

    A() throws IOException {
    }

    A(int x) {
        this();
    }

    void unreported() {
        throw new Exception("x");
    }

    void call() {
        make();
        new A();
    }

    void declared() throws Exception {
        make();
        throw new IOException();
    }

    void neverThrown() {
        try {
            System.out.println();
        } catch (IOException e) {
        }
        try {
            System.out.println();
        } catch (Exception e) {
        }
        try {
            System.out.println();
        } catch (Throwable e) {
        }
        try {
            System.out.println();
        } catch (RuntimeException e) {
        }
    }

    void alreadyCaught() throws Exception {
        try {
            make();
        } catch (IOException e) {
        } catch (FileNotFoundException e) {
        }
        try {
            make();
        } catch (Exception e) {
        } catch (IOException e) {
        }
    }

    void unreachableCatch() {
        try {
            throw new FileNotFoundException();
        } catch (FileNotFoundException e) {
        } catch (IOException e) {
        }
    }

    void preciseRethrow() throws IOException {
        try {
            make();
        } catch (Exception e) {
            throw e;
        }
    }

    void notPrecise() throws IOException {
        try {
            make();
        } catch (Exception e) {
            e = new Exception();
            throw e;
        }
    }

    void finallyDiscards() {
        try {
            throw new Exception();
        } finally {
            return;
        }
    }

    void finallyThrows() {
        try {
            System.out.println();
        } finally {
            make();
        }
    }

    void inCatch() {
        try {
            make();
        } catch (IOException e) {
            throw new Exception(e);
        }
    }

    void close() throws Exception {
        try (Res r = new Res()) {
            System.out.println();
        }
    }

    void closeUnreported() {
        try (Res r = new Res()) {
            System.out.println();
        }
    }
}

class Res implements AutoCloseable {
    public void close() throws Exception {
    }
}

class Sub extends A {
}

class Sub2 extends A {
    Sub2() {
    }
}
