import java.io.*;
class T {
 void m(Reader q) throws Exception { a: while (true) { try (Reader inc = new StringReader("x")) { for (int i = 0; i < 3; i++) { String k = "" + i; if (k.equals("z")) continue a; } } } }
 void n(Reader q) throws Exception { try (Reader inc = new StringReader("x")) { Runnable r = () -> { try (Reader i2 = q) { } catch (IOException e) { } }; } }
 void o(boolean b) throws Exception { for (;;) { if (b) { b = false; } else break; try (Reader inc = new StringReader("x")) { q(); } } }
 void q() { }
}
