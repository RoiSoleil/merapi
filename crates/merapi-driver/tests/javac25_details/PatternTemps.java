class PatternTemps { record R(Object t, int k) { } record Q(int k) { } record P(String s) { }
void a(Object o) { Runnable r = () -> { if (o instanceof R(var y, int k)) { } if (o instanceof String s) { } }; }
void b(Object o) { Runnable r = () -> { if (o instanceof Q(int k)) { } if (o instanceof Q(int k)) { } }; }
void c(Object o) { Runnable r = () -> { if (o instanceof P(String k)) { } if (o instanceof P(var k)) { } if (o instanceof P(String k)) { } }; }
void d(Object o) { Runnable r = () -> { if (o instanceof R(String y, int k)) { } if (o instanceof R(var y, var k)) { } }; }
void e(Object o) { if (o instanceof R(var y, int k)) { } if (o instanceof R(var y, int k)) { } }
void f(Object o) { Runnable r = () -> { if (o instanceof R(var y, int k)) { var n = y; } switch (o) { case R(var a, var b) -> { } default -> { } } }; }
void g(Object o) { Runnable r = () -> { switch (o) { case R(var a, var b) -> { } default -> { } } }; }
void h(Object o) { Runnable r = () -> { switch (o) { case R(String a, var b) -> { } case R(var a, int b) -> { } default -> { } } }; } }
