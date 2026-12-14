class H1 implements java.util.function.Supplier<H4> { int a = "a"; public H4 get() { return null; } }
class H2 { int b = "b"; H5.In f; }
class H3<T extends H6> { int c = "c"; }
class H4 { int d = "d"; }
class H5 { int e = "e"; static class In { int g = "g"; } }
class H6 { int h = "h"; }
record H7(H9 x) { static int i = "i"; }
class H8 { int j = "j"; }
class H9 extends H10.M { int k = "k"; }
class H10 { int l = "l"; static class M extends H11 { int m = "m"; } }
class H11 { int n = "n"; }
interface H12 extends H13 { int o = "o"; }
interface H13 { int p = "p"; }
class H14 { int q = "q"; void m(H16 x) throws H15 {} }
class H15 extends Exception { int r = "r"; }
class H16 { int s = "s"; }
