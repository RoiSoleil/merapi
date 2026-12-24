class Dc05 { @interface An { int v() default 0; } final int c = 1; static class M { final int d = 2; @An(v = d) static class N {} void g() { @An(v = d) class Q {} @An(v = c) class Z {} } } }
