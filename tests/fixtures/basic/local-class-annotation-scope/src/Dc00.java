class Dc00 { @interface An { int v() default 0; } final int c = 1; class M { @An(v = c) static class N {} @An(v = c) record P(int i) {} } }
