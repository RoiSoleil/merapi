class Dd06 { @interface An { int v() default 0; } final int c = 1; static void f() { class Z { @An(v = c) class Y {} } } }
