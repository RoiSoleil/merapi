package q;
public class M extends p.B {
  static boolean k; boolean c() { k = !k; return k; }
  class N0 { void g() { M.super.x += (c() ? 1 : 2); } }
  class N1 { void g() { M.super.z ^= !M.super.z; } }
  class N2 { void g() { M.super.z = c() ? true : false; } }
  class N3 { void g() { M.super.x = c() ? 1 : 2; } }
  class N4 { void g() { M.super.m(c() ? 1 : 2); } }
  class N5 { void g() { M.super.s += (c() ? "a" : "b"); } }
  class N6 { void g() { M.super.st += (c() ? 1 : 2); } }
  class N7 { void g() { M.super.w += (c() ? 1 : 2); } }
  class N8 { void g() { M.super.x += (c() ? 1 : 2) + M.super.x++; } }
  class N9 { void g() { M.super.z |= c() && c(); } }
  class N10 { void g() { M.super.z |= !c(); } }
  class N11 { void g() { M.super.x += M.super.x++; } }
  class N12 { void g() { M.super.s += (M.super.s += c() ? "k" : "l"); } }
  class N13 { void g() { x += (c() ? 1 : 2); } }
  class N14 { void g() { z ^= !z; } }
  class N15 { void g() { M.super.w += (c() ? 1 : M.super.w++); } }
  class N16 { void g() { M.super.x += (c() ? 1 : x++); } }
  static class S0 extends M { class I { void g() { S0.super.x += (c() ? 1 : 2); } } }
  static class S1 extends M { class I { void g() { S1.super.z ^= !S1.super.z; } } }
  static class S2 extends M { class I { void g() { S2.super.z = c() ? true : false; } } }
  static class S3 extends M { class I { void g() { S3.super.x = c() ? 1 : 2; } } }
  static class S4 extends M { class I { void g() { S4.super.m(c() ? 1 : 2); } } }
  static class S5 extends M { class I { void g() { S5.super.s += (c() ? "a" : "b"); } } }
  static class S6 extends M { class I { void g() { S6.super.st += (c() ? 1 : 2); } } }
  static class S7 extends M { class I { void g() { S7.super.w += (c() ? 1 : 2); } } }
  static class S8 extends M { class I { void g() { S8.super.x += (c() ? 1 : 2) + S8.super.x++; } } }
  static class S9 extends M { class I { void g() { S9.super.z |= c() && c(); } } }
  static class S10 extends M { class I { void g() { S10.super.z |= !c(); } } }
  static class S11 extends M { class I { void g() { S11.super.x += S11.super.x++; } } }
  static class S12 extends M { class I { void g() { S12.super.s += (S12.super.s += c() ? "k" : "l"); } } }
  static class S13 extends M { class I { void g() { x += (c() ? 1 : 2); } } }
  static class S14 extends M { class I { void g() { z ^= !z; } } }
  static class S15 extends M { class I { void g() { S15.super.w += (c() ? 1 : S15.super.w++); } } }
  static class S16 extends M { class I { void g() { S16.super.x += (c() ? 1 : x++); } } }
  static String v(M m) { return m.x + " " + m.z + " " + m.s + " " + st + " " + m.w; }
  public static void main(String[] a) {
    try { M m = new M(); st = 4; m.new N0().g(); System.out.println("0 M.super.x += (c() ? 1 : 2): " + v(m)); } catch (Throwable e) { System.out.println("0 " + e.toString().split("\n")[0]); }
    try { M m = new M(); st = 4; m.new N1().g(); System.out.println("1 M.super.z ^= !M.super.z: " + v(m)); } catch (Throwable e) { System.out.println("1 " + e.toString().split("\n")[0]); }
    try { M m = new M(); st = 4; m.new N2().g(); System.out.println("2 M.super.z = c() ? true : false: " + v(m)); } catch (Throwable e) { System.out.println("2 " + e.toString().split("\n")[0]); }
    try { M m = new M(); st = 4; m.new N3().g(); System.out.println("3 M.super.x = c() ? 1 : 2: " + v(m)); } catch (Throwable e) { System.out.println("3 " + e.toString().split("\n")[0]); }
    try { M m = new M(); st = 4; m.new N4().g(); System.out.println("4 M.super.m(c() ? 1 : 2): " + v(m)); } catch (Throwable e) { System.out.println("4 " + e.toString().split("\n")[0]); }
    try { M m = new M(); st = 4; m.new N5().g(); System.out.println("5 M.super.s += (c() ? 'a' : 'b'): " + v(m)); } catch (Throwable e) { System.out.println("5 " + e.toString().split("\n")[0]); }
    try { M m = new M(); st = 4; m.new N6().g(); System.out.println("6 M.super.st += (c() ? 1 : 2): " + v(m)); } catch (Throwable e) { System.out.println("6 " + e.toString().split("\n")[0]); }
    try { M m = new M(); st = 4; m.new N7().g(); System.out.println("7 M.super.w += (c() ? 1 : 2): " + v(m)); } catch (Throwable e) { System.out.println("7 " + e.toString().split("\n")[0]); }
    try { M m = new M(); st = 4; m.new N8().g(); System.out.println("8 M.super.x += (c() ? 1 : 2) + M.super.x++: " + v(m)); } catch (Throwable e) { System.out.println("8 " + e.toString().split("\n")[0]); }
    try { M m = new M(); st = 4; m.new N9().g(); System.out.println("9 M.super.z |= c() && c(): " + v(m)); } catch (Throwable e) { System.out.println("9 " + e.toString().split("\n")[0]); }
    try { M m = new M(); st = 4; m.new N10().g(); System.out.println("10 M.super.z |= !c(): " + v(m)); } catch (Throwable e) { System.out.println("10 " + e.toString().split("\n")[0]); }
    try { M m = new M(); st = 4; m.new N11().g(); System.out.println("11 M.super.x += M.super.x++: " + v(m)); } catch (Throwable e) { System.out.println("11 " + e.toString().split("\n")[0]); }
    try { M m = new M(); st = 4; m.new N12().g(); System.out.println("12 M.super.s += (M.super.s += c() ? 'k' : 'l'): " + v(m)); } catch (Throwable e) { System.out.println("12 " + e.toString().split("\n")[0]); }
    try { M m = new M(); st = 4; m.new N13().g(); System.out.println("13 x += (c() ? 1 : 2): " + v(m)); } catch (Throwable e) { System.out.println("13 " + e.toString().split("\n")[0]); }
    try { M m = new M(); st = 4; m.new N14().g(); System.out.println("14 z ^= !z: " + v(m)); } catch (Throwable e) { System.out.println("14 " + e.toString().split("\n")[0]); }
    try { M m = new M(); st = 4; m.new N15().g(); System.out.println("15 M.super.w += (c() ? 1 : M.super.w++): " + v(m)); } catch (Throwable e) { System.out.println("15 " + e.toString().split("\n")[0]); }
    try { M m = new M(); st = 4; m.new N16().g(); System.out.println("16 M.super.x += (c() ? 1 : x++): " + v(m)); } catch (Throwable e) { System.out.println("16 " + e.toString().split("\n")[0]); }
  }
}
