import java.io.StringReader;

class Main {
    void a() { try { } catch (@String RuntimeException e) { } }
    void b() { @String int x = 1; }
    void c() { for (@String int i = 0; i < 1; i++) { } }
    void d() { for (@String int i : new int[0]) { } }
    void e() throws Exception { try (@String StringReader r = null) { } }
}
