class Dd09 { @interface An { int v() default 0; } final int c = 1; static void f() { record P<@An(v = c) Q>(int i) {} } }
