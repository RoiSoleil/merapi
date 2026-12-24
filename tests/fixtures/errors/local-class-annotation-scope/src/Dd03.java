class Dd03 { @interface An { int v() default 0; } final int c = 1; static Runnable r = () -> { @An(v = c) record P(int i) {} }; }
