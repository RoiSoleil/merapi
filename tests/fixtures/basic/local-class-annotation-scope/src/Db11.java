class Db11 { @interface An { int v() default 0; } final int c = 1; static final int s = 2; interface I { int q = 1; @An(v = q) int z(); @An(v = q) int w = 2; } }
