class Db13 { @interface An { int v() default 0; } final int c = 1; static final int s = 2; record R(@An(v = c) int p) {} }
