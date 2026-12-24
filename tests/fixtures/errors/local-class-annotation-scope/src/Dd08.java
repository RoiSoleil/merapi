class Dd08 { @interface An { int v() default 0; } final int c = 1; static class M { static void g() { @An(v = c) class Y {} } } }
