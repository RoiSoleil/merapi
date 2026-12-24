class Dd02 { @interface An { int v() default 0; } final int c = 1; static { @An(v = c) record P(int i) {} } }
