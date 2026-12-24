class Db10 { @interface An { int v() default 0; } final int c = 1; static final int s = 2; enum E { @An(v = c) A; final int c = 1; } }
