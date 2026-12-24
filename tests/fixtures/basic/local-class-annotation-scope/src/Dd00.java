class Dd00 { @interface An { int v() default 0; } final int c = 1; static void f() { @An(v = c) class P {} } }
