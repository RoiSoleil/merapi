sealed interface J { }

record Y() implements J { }

class A {
    sealed interface K { }
    record Z() implements K { }
    void m() { enum X implements J { P } }
    void n() { enum X implements K { P } }
    int f(K k) { return switch (k) { case Z z -> 1; }; }
}
