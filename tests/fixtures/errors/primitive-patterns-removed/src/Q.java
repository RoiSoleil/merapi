class Q {
    record R(int x) {}
    void a(Object o) { if (o instanceof int x) {} }
    void b(Object o) { boolean b = o instanceof int; }
    void c(int i) { if (i instanceof Integer x) {} }
    void d(int i) { if (i instanceof int x) {} }
    void e(long l) { switch (l) { case 1L -> {} default -> {} } }
    void f(boolean z) { switch (z) { case true -> {} case false -> {} } }
    void g(Object o) { switch (o) { case int i -> {} default -> {} } }
    void h(R r) { if (r instanceof R(long x)) {} }
    void i(R r) { if (r instanceof R(int x)) {} }
    void j(R r) { switch (r) { case R(Integer x) -> {} } }
    void k(double d) { switch (d) { case double x -> {} } }
    int l(float f) { return switch (f) { default -> 1; }; }
    void n(Long l) { switch (l) { case 1L -> {} default -> {} } }
    void m(R r) { if (r instanceof R(Object x)) {} }
}
