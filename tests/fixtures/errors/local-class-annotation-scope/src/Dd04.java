class Dd04 { @interface An { int v() default 0; } final int c = 1; static void f() { @An(v = c) int k = 0; } }
