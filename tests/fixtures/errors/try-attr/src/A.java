import java.io.FileNotFoundException;
import java.io.IOException;

public class A {
    void m() {
        try (String s = "x") {
        }
        try {
        } catch (String e) {
        }
        try {
            throw new IOException();
        } catch (FileNotFoundException | IOException e) {
        }
        try {
            throw new IOException();
        } catch (IOException | RuntimeException | IllegalStateException e) {
        }
        try (AutoCloseable c = null) {
            c = null;
        } catch (Exception e) {
        }
        synchronized (1) {
        }
        assert 1;
        assert true : System.out.println();
        Object o = void.class;
        o = Missing.class;
    }
}
