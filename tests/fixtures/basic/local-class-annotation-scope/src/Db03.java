class Db03 { @interface An { int v() default 0; } final int c = 1; static final int s = 2; @An(v = c) int k; }
