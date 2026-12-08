public class P {
    record R(int i) {}
    static final int Q = 1;
    int a(boolean b) { return switch (b) { case true -> 1; }; }
    int b(Boolean b) { final boolean yes = true; return switch (b) { case yes -> 1; case null -> 2; }; }
    int c(R r) { return switch (r) { case R(Long x) -> 1; }; }
    void d() { switch (1) { case Long _: } }
    int e(int i) { return switch (i) { case Integer ii -> 1; }; }
    int f(float f) { return switch (f) { case Float ff -> 42; case 43.0f -> -1; }; }
    void g(int i) { switch (i) { case int j -> {} case float f -> {} default -> {} } }
    boolean h() { return P.Q instanceof int; }
    void k(long l) { switch (l) { case 1L: break; case 2f: break; default: } }
    void m(Float f) { switch (f) { case 1L: break; case 2f: break; default: } }
}
