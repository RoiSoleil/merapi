import java.io.*;
public class Flow {
    static Runnable R = () -> { return; System.out.println(); };
    Runnable i = () -> { while (true) {} System.out.println(); };
    void m() {
        Runnable q = () -> {
            StringReader r = new StringReader("x");
            r = new StringReader("y");
            try (r) {
            } catch (IOException e) {
            }
        };
    }
}
