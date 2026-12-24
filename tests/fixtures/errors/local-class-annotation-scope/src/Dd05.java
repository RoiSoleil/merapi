class Dd05 { @interface An { int v() default 0; } final int c = 1; static void f() { new Object() { @An(v = c) int k = 0; }; } }
