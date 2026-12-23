package q;
public class M extends p.B { boolean c() { return true; }
 class N { void g() { z |= c(); z &= c(); z ^= c(); s |= c(); } }
 class O { void g() { M.super.z |= c(); M.super.z &= c(); M.super.z ^= c(); M.super.s |= c(); } }
 public static void main(String[] a) { M m = new M(); m.new N().g(); m.new O().g(); System.out.println(m.z); } }
