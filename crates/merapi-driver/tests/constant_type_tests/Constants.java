package constant;
public class Constants {
    static int k;
    static void a(Object p) { final String c = "abc"; if (c instanceof String s) k += s.length(); if (c instanceof String s && s.length() > 1) k++; if (!(c instanceof String t)) return; k += t.length(); }
    static void b() { final String c = "abc"; final String d = c + "d"; boolean r = d instanceof String s && k > 0; k += r ? 1 : 0; if (c instanceof CharSequence q) k += q.length(); if (c instanceof Object o) k++; }
    static void c() { final String c = "abc"; String n = "x"; if (n instanceof String s) k += s.length(); if ("lit" instanceof String s) k += s.length(); if ((c) instanceof String s) k++; }
    static void d() { final String c = "abc"; Runnable r = () -> { if (c instanceof String s) k += s.length(); final String e = "in"; if (e instanceof String s) k++; }; r.run(); new Object() { void m() { if (c instanceof String s) k += s.length(); } }.m(); }
    static final String F = "field";
    static void f() { if (F instanceof String s) k += s.length(); }
    public static String run() { a(1); b(); c(); d(); f(); return "" + k; }
}
