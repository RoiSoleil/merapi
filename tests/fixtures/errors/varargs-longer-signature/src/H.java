class H {
 static int f(int a, Object... b) { return 0; } static int f(double... p) { return 1; }
 static int g(int a, Integer... b) { return 0; } static int g(double... p) { return 1; }
 static int h(Integer a, int b, boolean... c) { return 0; } static int h(Object a, long... c) { return 1; }
 static int k(int a, int... b) { return 0; } static int k(double... p) { return 1; }
 static int l(int a, String... b) { return 0; } static int l(int... p) { return 1; }
 static int m(int a, int... b) { return 0; } static int m(long a, String... p) { return 1; }
 static int n(String a, int... b) { return 0; } static int n(Object a, Object... p) { return 1; }
 static int o(int a, int b, int... c) { return 0; } static int o(int a, long... p) { return 1; }
 void t() { f(1); g(1); g(Integer.valueOf(1)); h(null, 1); k(1); l(1); m(1); n(""); o(1, 2); f(1, 2); k(1, 2); o(1, 2, 3); }
}
