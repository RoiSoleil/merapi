import java.util.function.*;
class FoldedBranches {
    static final boolean DEBUG = false;
    static final boolean ON = true;
    static void p(Object o) { System.out.print(o + " "); }
    static boolean f() { p("f"); return true; }
    static void a(boolean x) { final boolean k = DEBUG ? x : false; p(k); p(!k); if (k) p("K"); Supplier<Boolean> s = () -> k; p(s.get()); }
    static void b(boolean x) { final boolean k = ON ? true : f(); final boolean l = !(DEBUG ? f() : true); p(k); p(l); p(k ? 1 : 2); }
    static void c(int x, boolean y) { final boolean k = ON ? (DEBUG ? y : false) : y; final boolean l = ON && (ON ? false : y); class L { boolean g() { return k | l; } } p(new L().g()); }
    static void d(boolean x) { final boolean k = (ON ? false : x) || DEBUG; final boolean m = (ON ? false : x) == DEBUG; p(k); p(m); while (k) { p("W"); break; } }
    void e(boolean x) { final boolean k = ON ? false : x; Runnable r = () -> { final boolean z = ON ? false : k; p(z); }; r.run(); p(k); }
    static void g(boolean x) { final boolean k = true ? false : true; final int i = ON ? 1 : 2; final String t = DEBUG ? "a" : "b"; p(k); p(i + t); switch (1) { case i: p("i"); } }
    public static void main(String[] v) { a(true); b(false); c(1, true); d(true); new FoldedBranches().e(true); g(true); }
}
