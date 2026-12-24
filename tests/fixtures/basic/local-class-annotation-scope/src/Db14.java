class Db14 { @interface An { int v() default 0; } final int c = 1; static final int s = 2; record R(int p) { static final int z = 1; @An(v = z) R {} @An(v = z) static void g() {} } }
