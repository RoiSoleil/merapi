class Dc01 { @interface An { int v() default 0; } final int c = 1; static class M { @An(v = c) class N {} } }
