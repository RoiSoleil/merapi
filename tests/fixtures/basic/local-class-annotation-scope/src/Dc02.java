class Dc02 { @interface An { int v() default 0; } final int c = 1; void f() { @An(v = c) record P(int i) {} } }
